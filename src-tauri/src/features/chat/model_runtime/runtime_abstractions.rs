#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

impl ProviderToolDefinition {
    fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        parameters: Value,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            parameters,
        }
    }
}

trait RuntimeToolMetadata {
    fn provider_tool_definition(&self) -> ProviderToolDefinition;
}

type RuntimeToolCallFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<ProviderToolResult, String>> + Send + 'a>,
>;
type RuntimeToolValueFuture<'a, E> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<Value, E>> + Send + 'a>,
>;

trait RuntimeToolDyn: Send + Sync {
    fn name(&self) -> String;
    fn timeout_override(&self, _args_json: &str) -> Option<std::time::Duration> {
        None
    }
    fn is_mcp_tool(&self) -> bool {
        false
    }
    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_>;
}

trait RuntimeValueTool: RuntimeToolMetadata + Send + Sync {
    const NAME: &'static str;
    type Args: for<'de> Deserialize<'de> + Send;
    type Error: std::fmt::Display + Send;

    fn timeout_override(_args_json: &str) -> Option<std::time::Duration> {
        None
    }

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error>;
}

// ==================== 工具执行计数（跨重试边界） ====================

// 一次模型调度里，工具到底执行过多少次。
//
// 重试与切换候选模型都拿同一个 prompt 快照重跑整条工具循环，只要这一 attempt 已经
// 执行过工具，再跑一遍就会把同一批副作用（写文件、跑 shell、发消息、起委托）重复执行一次。
// 工具循环与重试循环之间隔着 inference_gateway / router，拿不到执行结果，因此由调用方
// 用 scope 挂一份计数，工具执行收口处递增，收口后把计数带回来做重试决策。
tokio::task_local! {
    static RUNTIME_TOOL_EXECUTION_COUNT: std::sync::Arc<std::sync::atomic::AtomicUsize>;
}

/// 为一个 dispatch 建立工具执行计数作用域；返回值额外给出本次作用域内执行了几次工具。
///
/// 只给测试用：生产侧作用域在 `tool_loop` 里建，这里保留是为了能单独断言计数语义。
#[cfg(test)]
async fn scoped_runtime_tool_execution_count<F, T>(future: F) -> (T, usize)
where
    F: std::future::Future<Output = T>,
{
    let counter = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let handle = std::sync::Arc::clone(&counter);
    let output = RUNTIME_TOOL_EXECUTION_COUNT.scope(counter, future).await;
    (
        output,
        handle.load(std::sync::atomic::Ordering::Relaxed),
    )
}

/// 工具执行收口处调用：记录这一 attempt 已经产生过工具副作用。
///
/// 计数只对 scoped 作用域生效；不在作用域内的调用（单元测试、其它调用方）什么都不做。
fn note_runtime_tool_executed() {
    let _ = RUNTIME_TOOL_EXECUTION_COUNT
        .try_with(|counter| counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
}

fn tool_value_scalar_text(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        Value::Array(_) | Value::Object(_) => String::new(),
    }
}

fn push_tool_value_lines(value: &Value, indent: usize, lines: &mut Vec<String>) {
    let prefix = "  ".repeat(indent);
    match value {
        Value::Array(items) => {
            if items.is_empty() {
                lines.push(format!("{prefix}(empty)"));
                return;
            }
            for item in items {
                if matches!(item, Value::Array(_) | Value::Object(_)) {
                    lines.push(format!("{prefix}-"));
                    push_tool_value_lines(item, indent + 1, lines);
                } else {
                    lines.push(format!("{prefix}- {}", tool_value_scalar_text(item)));
                }
            }
        }
        Value::Object(map) => {
            if map.is_empty() {
                lines.push(format!("{prefix}(empty)"));
                return;
            }
            for (key, item) in map {
                if item.is_null() || item.as_str().is_some_and(|text| text.is_empty()) {
                    continue;
                }
                if matches!(item, Value::Array(_) | Value::Object(_)) {
                    lines.push(format!("{prefix}{key}:"));
                    push_tool_value_lines(item, indent + 1, lines);
                } else {
                    let text = tool_value_scalar_text(item);
                    if text.contains('\n') {
                        lines.push(format!("{prefix}{key}:"));
                        lines.extend(text.lines().map(|line| format!("{}{}", "  ".repeat(indent + 1), line)));
                    } else {
                        lines.push(format!("{prefix}{key}: {text}"));
                    }
                }
            }
        }
        _ => lines.push(format!("{prefix}{}", tool_value_scalar_text(value))),
    }
}

fn tool_value_readable_text(value: &Value) -> String {
    if let Value::String(text) = value {
        return text.clone();
    }
    let mut lines = Vec::new();
    push_tool_value_lines(value, 0, &mut lines);
    lines.join("\n")
}

// ==================== 工具回执的人话层 ====================
//
// 结果区是纯文本渲染，读不懂就是回执没写好——所以表型工具（名册、任务、后台、
// 看板、搜索、窗口、表情、会话）在这里就把数据排成一段能直接读的文本，
// 而不是把结构化字段丢给前端去拼。
//
// 只做排版，不补字段：需要的信息如果没在返回值里，那是上一步删过头了。

fn receipt_array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn receipt_count(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn receipt_bool(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// 回执里的内联文本（标题等）：压成单行，超长按字符截断，避免一行回执被整段标题撑爆。
fn receipt_inline_text(text: &str, limit: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let mut out: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

/// `1 teammate` / `3 teammates`
fn receipt_plural(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

/// 把毫秒时间戳说成「多久以前」：模型要判断的是新鲜度，不是绝对时刻。
fn receipt_ago_text(finished_at_ms: u64) -> String {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or(0);
    if finished_at_ms == 0 || finished_at_ms >= now_ms {
        return "just now".to_string();
    }
    let seconds = (now_ms - finished_at_ms) / 1000;
    match seconds {
        0..=59 => format!("{seconds}s ago"),
        60..=3599 => format!("{}m ago", seconds / 60),
        _ => format!("{}h ago", seconds / 3600),
    }
}

/// 设备档的中文说法：回执里说「手机 / 平板 / 电脑」，不吐序列化枚举名。
fn browser_device_label(device: &str) -> &str {
    match device {
        "phone" => "手机",
        "tablet" => "平板",
        "desktop" => "电脑",
        other => other,
    }
}

fn browser_color_scheme_label(scheme: &str) -> &str {
    match scheme {
        "light" => "浅色",
        "dark" => "深色",
        "noPreference" => "跟随系统",
        other => other,
    }
}

/// 页面标题与地址压成一行：标题取不到就只报地址，两边都空时明说「无」。
fn browser_page_head(url: &str, title: &str) -> String {
    match (title.trim().is_empty(), url.trim().is_empty()) {
        (false, false) => format!("{url}「{}」", receipt_inline_text(title, 60)),
        (false, true) => format!("「{}」", receipt_inline_text(title, 60)),
        (true, false) => url.to_string(),
        (true, true) => "无".to_string(),
    }
}

/// 矩形压成「宽×高 @ (x,y)」：只报几何事实，不吐字段名。
fn browser_rect_text(rect: &Value) -> String {
    let axis = |key: &str| rect.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    format!(
        "{:.0}×{:.0} @ ({:.0},{:.0})",
        axis("width"),
        axis("height"),
        axis("x"),
        axis("y")
    )
}

/// 样式 / 属性对象压成一行 `k=v；k=v`；空对象返回空串，由调用方决定怎么说「无」。
fn browser_map_entries(value: &Value) -> String {
    let Value::Object(map) = value else {
        return String::new();
    };
    map.iter()
        .filter_map(|(key, item)| {
            let text = tool_value_scalar_text(item);
            (!text.is_empty()).then(|| format!("{key}={}", receipt_inline_text(&text, 60)))
        })
        .collect::<Vec<_>>()
        .join("；")
}

/// 渲染 `browser_operate` 顶层 `profile` 字段：保留落盘元信息、top 10 热点（每行 ≤ 120 字符）
/// 与同分母伪函数说明，不经过 `step.summary` 的 160 字符截断。
fn append_browser_profile_receipt_lines(profile: &Value, lines: &mut Vec<String>) {
    let path = value_string(profile, "path").unwrap_or_default();
    let bytes = receipt_count(profile, "bytes");
    let sample_count = receipt_count(profile, "sampleCount");
    let duration_ms = receipt_count(profile, "durationMs");
    let function_count = receipt_count(profile, "functionCount") as usize;
    let source = value_string(profile, "source").unwrap_or_default();
    let hotspots = receipt_array(profile, "hotspots");
    let internal = receipt_array(profile, "internal");

    // 摊平失败不吞数据：文件在盘上，只报路径与原因，别让模型以为这次采样白跑了。
    // 走这条分支时统计项都是 0，所以不能复用下面那句带样本数的文案。
    if let Some(warning) = value_string(profile, "parseWarning").filter(|text| !text.is_empty()) {
        lines.push(format!(
            "CPU 采样已保存到 {path}（{bytes} 字节）；需要下钻就读这份文件。"
        ));        lines.push(format!(
            "注意：热点汇总失败，本次只拿到原始采样文件。原因：{}",
            receipt_inline_text(&warning, 200)
        ));
        return;
    }

    lines.push(format!(
        "CPU 采样已保存到 {path}（{bytes} 字节，{sample_count} 个样本，耗时 {duration_ms}ms）；需要下钻就读这份文件。"
    ));
    if source == "hitCount" {
        lines.push(
            "注意：本次退化为 hitCount 估算模式（未拿到 samples 时序数组），耗时与占比精度低于 samples 模式，勿当精确值使用。"
                .to_string(),
        );
    }

    let shown = &hotspots[..hotspots.len().min(10)];
    if shown.is_empty() {
        lines.push("无有效业务函数热点样本。".to_string());
    } else {
        for item in shown {
            let raw_name = value_string(item, "functionName")
                .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| "(anonymous)".to_string());
            let line_no = item.get("line").and_then(Value::as_i64).unwrap_or(0);
            let column_no = item.get("column").and_then(Value::as_i64).unwrap_or(0);
            let line_label = match (line_no > 0, column_no > 0) {
                (true, true) => format!("L{line_no}:{column_no}"),
                (true, false) => format!("L{line_no}"),
                (false, _) => "L?".to_string(),
            };
            let self_ms = item.get("selfMs").and_then(Value::as_f64).unwrap_or(0.0);
            let self_pct = item
                .get("selfPercent")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let suffix = format!(" · {line_label} · self {self_ms:.1}ms · {self_pct:.1}%");
            let max_name_chars = 120usize.saturating_sub(2 + suffix.chars().count());
            let name = if raw_name.chars().count() > max_name_chars {
                let keep = max_name_chars.saturating_sub(1);
                let mut trimmed: String = raw_name.chars().take(keep).collect();
                trimmed.push('…');
                trimmed
            } else {
                raw_name
            };
            lines.push(format!("- {name}{suffix}"));
        }
    }

    if function_count > shown.len() {
        lines.push(format!(
            "共 {function_count} 个业务函数，只列前 {} 个。",
            shown.len()
        ));
    }

    let internal_pct: f64 = internal
        .iter()
        .filter_map(|item| item.get("selfPercent").and_then(Value::as_f64))
        .sum();
    let internal_names: Vec<String> = internal
        .iter()
        .filter_map(|item| value_string(item, "functionName"))
        .take(3)
        .collect();
    if internal_pct > 0.0 && !internal_names.is_empty() {
        lines.push(format!(
            "上面每条为 self 占比，分母是全部样本；余下 {internal_pct:.1}% 落在 {} 等内部项，不属任何业务函数。",
            internal_names.join("/")
        ));
    }
}

fn tool_receipt_text(tool_name: &str, value: &Value) -> Option<String> {
    match tool_name {
        "recall" => {
            if value_string(value, "reason").as_deref() == Some("memory_recall_disabled") {
                return Some("memory recall disabled".to_string());
            }
            let memories = value_string(value, "memories").unwrap_or_default();
            if memories.trim().is_empty() {
                return Some("no memories".to_string());
            }
            Some(format!(
                "recalled {} of {} (offset {}, limit {})\n{}",
                receipt_count(value, "count"),
                receipt_count(value, "total"),
                receipt_count(value, "offset"),
                receipt_count(value, "limit"),
                memories
            ))
        }
        "remember" => {
            if !receipt_bool(value, "saved") {
                return Some("memory save failed".to_string());
            }
            let id = value_string(value, "id").unwrap_or_default();
            let deleted = receipt_array(value, "deletedSourceIds");
            let failed = receipt_array(value, "failedDeleteIds").len();
            let action = value_string(value, "action")
                .unwrap_or_default()
                .to_ascii_lowercase();
            // 结果口径：旧X回收、新Y生成，不讲内部怎么转的。
            let recycled = deleted
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => {
                        let trimmed = text.trim();
                        (!trimmed.is_empty()).then(|| trimmed.to_string())
                    }
                    Value::Number(number) => Some(number.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" & ");
            let mut text = match action.as_str() {
                "update" if !recycled.is_empty() => format!("{recycled} recycled, new {id}"),
                "update" => format!("{id} unchanged"),
                "merge" if !recycled.is_empty() => format!("{recycled} recycled, new {id}"),
                "merge" => format!("merge completed {id}"),
                "create" => format!("remembered {id}"),
                // 兼容缺少 action 的旧回执：有回收就按回收说，没有就是新建。
                _ if !recycled.is_empty() => format!("{recycled} recycled, new {id}"),
                _ => format!("remembered {id}"),
            };
            if failed > 0 {
                text.push_str(&format!(
                    "\n{}",
                    receipt_plural(
                        failed,
                        "memory failed to recycle",
                        "memories failed to recycle"
                    )
                ));
            }
            Some(text)
        }
        "plan" => {
            let action = value_string(value, "action").unwrap_or_default();
            let path = value_string(value, "path").unwrap_or_default();
            let state = match action.as_str() {
                "present" if receipt_bool(value, "auto_approved") => {
                    "plan presented, auto approved"
                }
                "present" => "plan presented, awaiting confirmation",
                "complete" => "plan completed",
                _ => "plan updated",
            };
            Some(format!("{state}\n{path}"))
        }
        "team_info" => {
            let members = receipt_array(value, "members");
            let empty_roster = members.is_empty();
            let has_departed = members.iter().any(|member| {
                value_string(member, "status")
                    .map(|status| status.trim() != "active")
                    .unwrap_or(false)
            });
            let mut lines = Vec::<String>::new();
            if empty_roster {
                lines.push("no teammates".to_string());
            } else {
                lines.push(receipt_plural(members.len(), "teammate", "teammates"));
            }
            // 队长自己的模型放开头一行：只摆队员的会让人以为队长用的就是队员那个。
            let leader_model_suffix = team_info_model_suffix(value.get("leaderModel"));
            if !leader_model_suffix.is_empty() {
                lines.push(format!("队长{leader_model_suffix}"));
            }
            for member in members {
                // 名册上认人靠 displayName（外部智能体带 `#N`）；`role` 是裸人格名，
                // 同 agent 多实例时会重名，只能在缺 displayName 的老回执里兜底。
                let role = value_string(member, "displayName")
                    .filter(|value| !value.trim().is_empty())
                    .or_else(|| value_string(member, "role"))
                    .unwrap_or_else(|| "unknown".to_string());
                let status = value_string(member, "status").unwrap_or_default();
                let state = value_string(member, "state").unwrap_or_default();
                let duty = value_string(member, "duty").unwrap_or_default();
                let branch = value_string(member, "workBranch").unwrap_or_default();
                let conversation = value_string(member, "conversationId").unwrap_or_default();
                let short_id = member.get("shortId").and_then(Value::as_u64);
                // 三格互斥：忙 / 闲 / 离。离队时不谈忙闲，也不再提示存活；error 不单列。
                let alive = status.trim() == "active";
                let mut line = format!("- {role}");
                if alive {
                    line.push_str(if state.trim().eq_ignore_ascii_case("busy") { " 忙" } else { " 闲" });
                } else {
                    line.push_str(" 离");
                }
                if !duty.is_empty() {
                    line.push(' ');
                    line.push_str(&duty);
                }
                if !branch.is_empty() {
                    line.push_str(&format!(" (branch {branch})"));
                }
                if let Some(short_id) = short_id {
                    line.push_str(&format!("  conv:#{short_id}"));
                } else if !conversation.is_empty() {
                    line.push_str(&format!("  conv:{conversation}"));
                }
                line.push_str(&team_info_model_suffix(member.get("model")));
                lines.push(line);
            }
            let closed = receipt_array(value, "closedMissingMembers").len();
            if closed > 0 {
                lines.push(format!(
                    "closed {} missing member(s) whose conversation is gone",
                    closed
                ));
            }
            if empty_roster {
                lines.push(team_info_empty_roster_note(value));
            } else if has_departed {
                lines.push(
                    "（名册含已请离成员，其原编号永久保留不复用，且不再参与执行。）".to_string(),
                );
            }
            Some(lines.join("\n"))
        }
        "team_candidates" => {
            let internal = receipt_array(value, "internal");
            let external = receipt_array(value, "external");
            let in_roster = receipt_array(value, "inRoster");
            let mut lines = vec![
                format!(
                    "可招募候选：智能体 {} 个 / 外部智能体 {} 个",
                    internal.len(),
                    external.len()
                ),
                String::new(),
                "【智能体】".to_string(),
            ];
            lines.extend(team_candidate_receipt_lines(internal));
            lines.push(String::new());
            lines.push("【外部智能体】".to_string());
            lines.extend(team_candidate_receipt_lines(external));
            lines.push(String::new());
            let roster = in_roster
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .collect::<Vec<_>>();
            lines.push(format!(
                "已在队：{}",
                if roster.is_empty() {
                    "无".to_string()
                } else {
                    roster.join("、")
                }
            ));
            Some(lines.join("\n"))
        }
        "team_read" => {
            let messages = receipt_array(value, "messages");
            if messages.is_empty() {
                return Some(
                    "no messages\n该队员当前暂无可展示的历史消息（未必出错，对用户无副作用）；请结合 team_info 查看其当前忙闲状态，必要时通过 team_send 补充指令或稍后再查。"
                        .to_string(),
                );
            }
            let mut header = receipt_plural(messages.len(), "message", "messages");
            if receipt_bool(value, "hasMore") {
                header.push_str(", more available");
            }
            let mut lines = vec![header];
            for message in messages {
                let title = value_string(message, "title").unwrap_or_default();
                let summary = value_string(message, "summary").unwrap_or_default();
                let text = if title.is_empty() {
                    summary
                } else if summary.is_empty() {
                    title
                } else {
                    format!("{title} — {summary}")
                };
                lines.push(format!("- {text}"));
            }
            for note in receipt_array(value, "notes") {
                if let Some(text) = note.as_str() {
                    lines.push(format!("({text})"));
                }
            }
            lines.push(
                "（仅读取历史摘要，未改变队员状态，无需把全部历史逐字搬运给用户；结合摘要判断进展，按需纠偏、继续分页或提炼结论回复用户。）".to_string(),
            );
            Some(lines.join("\n"))
        }
        "timer" => {
            // 删除动作只回一个 id：没有定时器实体可陈列。
            if let Some(deleted) = value_string(value, "deleted") {
                return Some(format!("deleted timer: {deleted}"));
            }
            let items: Vec<Value> = match value {
                Value::Array(items) => items.clone(),
                Value::Object(_) => vec![value.clone()],
                _ => Vec::new(),
            };
            if items.is_empty() {
                return Some("no timers".to_string());
            }
            let mut lines = vec![receipt_plural(items.len(), "timer", "timers")];
            for item in &items {
                let id = value_string(item, "id")
                    .or_else(|| value_string(item, "timerId"))
                    .unwrap_or_else(|| "?".to_string());
                let message = value_string(item, "message").unwrap_or_default();
                let mode = value_string(item, "dispatchMode").unwrap_or_default();
                let cron = value_string(item, "cron").unwrap_or_default();
                let next = value_string(item, "nextRunAt").unwrap_or_default();
                let enabled = item
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut line = format!(
                    "- {id} [{}]",
                    if enabled { "on" } else { "paused" }
                );
                if !message.is_empty() {
                    line.push(' ');
                    line.push_str(&message);
                }
                if !mode.is_empty() {
                    line.push_str(&format!("  {mode}"));
                }
                if !cron.is_empty() {
                    line.push_str(&format!("  cron:{cron}"));
                }
                if !next.is_empty() {
                    line.push_str(&format!("  next:{next}"));
                }
                lines.push(line);
            }
            Some(lines.join("\n"))
        }
        "background" => {
            let items = receipt_array(value, "items");
            if !items.is_empty() {
                let running = items
                    .iter()
                    .filter(|item| {
                        value_string(item, "status")
                            .map(|status| status.eq_ignore_ascii_case("running"))
                            .unwrap_or(false)
                    })
                    .count();
                let mut lines = vec![if running > 0 {
                    format!(
                        "{running} of {} background tasks running",
                        items.len()
                    )
                } else {
                    receipt_plural(items.len(), "background task", "background tasks")
                }];
                for item in items {
                    let id = value_string(item, "id").unwrap_or_else(|| "?".to_string());
                    let kind = value_string(item, "kind").unwrap_or_default();
                    let status = value_string(item, "status").unwrap_or_default();
                    let title = value_string(item, "title").unwrap_or_default();
                    let started = value_string(item, "startedAt").unwrap_or_default();
                    let mut line = format!("- {id} {kind} [{status}]");
                    if !title.is_empty() {
                        line.push(' ');
                        line.push_str(&title);
                    }
                    if !started.is_empty() {
                        line.push_str(&format!("  since {started}"));
                    }
                    lines.push(line);
                }
                return Some(lines.join("\n"));
            }
            let id = value_string(value, "id").unwrap_or_default();
            let status = value_string(value, "status").unwrap_or_default();
            let detail = value_string(value, "detail")
                .or_else(|| value_string(value, "log"))
                .unwrap_or_default();
            if id.is_empty() && status.is_empty() {
                return None;
            }
            let mut text = format!("{id} {status}").trim().to_string();
            // shell kill 没杀成时 JSON 里带 alreadyEnded：正文必须说清是早就结束了，
            // 否则模型只看到编号加状态，分不清这次到底杀掉了没有。
            if receipt_bool(value, "alreadyEnded") {
                text.push_str(" (already ended)");
            }
            if !detail.is_empty() {
                text.push('\n');
                text.push_str(&detail);
            }
            Some(text)
        }
        "windows" => {
            let mut lines = Vec::<String>::new();
            let mut total = 0usize;
            // 同标题的两条只能靠进程区分，自身窗口还得标出来（截图截不到）。
            // window list 的 JSON 自带 processId，有就直接用；个别只回编号的场景才回查一次枚举。
            let self_pid = std::process::id();
            let mut pid_by_window: Option<std::collections::HashMap<usize, u32>> = None;
            for step in receipt_array(value, "steps") {
                for window in receipt_array(step, "windows") {
                    let id = window.get("windowId").and_then(Value::as_i64).unwrap_or(0);
                    let title = value_string(window, "title").unwrap_or_default();
                    let marker = if receipt_bool(window, "focused") {
                        " (focused)"
                    } else {
                        ""
                    };
                    let pid = window
                        .get("processId")
                        .or_else(|| window.get("process_id"))
                        .and_then(Value::as_u64)
                        .map(|pid| pid as u32)
                        .or_else(|| {
                            usize::try_from(id).ok().and_then(|window_id| {
                                pid_by_window
                                    .get_or_insert_with(|| {
                                        crate::platform::list_all_windows()
                                            .into_iter()
                                            .map(|info| (info.window_id, info.process_id))
                                            .collect()
                                    })
                                    .get(&window_id)
                                    .copied()
                            })
                        });
                    let pid_note = match pid {
                        Some(pid) if pid == self_pid => format!(" (pid {pid}, self)"),
                        Some(pid) => format!(" (pid {pid})"),
                        None => String::new(),
                    };
                    lines.push(format!("- {id} {title}{marker}{pid_note}"));
                    total += 1;
                }
                if step
                    .get("kind")
                    .and_then(Value::as_str)
                    .map(|kind| kind.eq_ignore_ascii_case("activateWindow"))
                    .unwrap_or(false)
                {
                    let id = receipt_count(step, "windowId");
                    if receipt_bool(step, "ok") {
                        lines.push(format!("- activated window {id}"));
                    } else {
                        lines.push(format!("- failed to activate window {id}"));
                    }
                }
            }
            if lines.is_empty() {
                return Some("no windows".to_string());
            }
            let mut out = vec![receipt_plural(total, "window", "windows")];
            out.extend(lines);
            Some(out.join("\n"))
        }
        "websearch" => {
            let results = receipt_array(value, "results");
            if results.is_empty() {
                return Some("no results".to_string());
            }
            // 结果来自哪个搜索引擎要写在最前面，不然模型分不清是随机调度的哪一个源给的。
            let engine_name = value
                .pointer("/engine/name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty());
            let mut lines = vec![match engine_name {
                Some(name) => format!("{} via {name}", receipt_plural(results.len(), "result", "results")),
                None => receipt_plural(results.len(), "result", "results"),
            }];
            for result in results {
                let title = value_string(result, "title")
                    .or_else(|| value_string(result, "name"))
                    .unwrap_or_default();
                let url = value_string(result, "url").unwrap_or_default();
                let snippet = value_string(result, "snippet")
                    .or_else(|| value_string(result, "text"))
                    .unwrap_or_default();
                let head = if title.is_empty() {
                    url.clone()
                } else if url.is_empty() {
                    title.clone()
                } else {
                    format!("{title} — {url}")
                };
                lines.push(format!("- {head}"));
                if !snippet.is_empty() {
                    lines.push(format!("  {snippet}"));
                }
            }
            Some(lines.join("\n"))
        }
        "meme" => {
            let memes = receipt_array(value, "memes");
            if memes.is_empty() {
                return Some("no memes".to_string());
            }
            let mut lines = vec![receipt_plural(memes.len(), "meme", "memes")];
            for meme in memes {
                let emotion = value_string(meme, "emotion").unwrap_or_default();
                let path = value_string(meme, "path")
                    .or_else(|| value_string(meme, "relativePath"))
                    .unwrap_or_default();
                lines.push(format!("- {emotion}: {path}"));
            }
            Some(lines.join("\n"))
        }
        "get_session" => {
            let Value::Array(items) = value else {
                return None;
            };
            if items.is_empty() {
                return Some("no sessions".to_string());
            }
            let mut lines = vec![receipt_plural(items.len(), "session", "sessions")];
            for item in items {
                let title = value_string(item, "title").unwrap_or_default();
                let kind = value_string(item, "kind").unwrap_or_default();
                let id = value_string(item, "session_id")
                    .or_else(|| value_string(item, "sessionId"))
                    .unwrap_or_default();
                let short_id = item
                    .get("shortId")
                    .and_then(Value::as_u64)
                    .or_else(|| item.get("short_id").and_then(Value::as_u64));
                if let Some(short_id) = short_id {
                    lines.push(format!("- #{short_id} {title} [{kind}]"));
                } else {
                    lines.push(format!("- {title} [{kind}] {id}"));
                }
            }
            Some(lines.join("\n"))
        }
        "inform_session" => {
            let id = value_string(value, "session_id")
                .or_else(|| value_string(value, "sessionId"))
                .unwrap_or_default();
            let pushed = receipt_bool(value, "pushed_to_remote");
            Some(if pushed {
                format!("sent to {id} (delivered to remote)")
            } else {
                format!("sent to {id}")
            })
        }
        "automation" => {
            // get 的回执就是那份 guide，令牌必须原样跟到模型眼前：
            // 只给一行摘要等于把「脚本怎么说话」这件事从回执里删掉。
            let guide = value_string(value, "guide").unwrap_or_default();
            if guide.is_empty() {
                // reload 的回执只有 ok / tasks / errors。摘要必须把三样都摆出来，
                // 否则模型看到的只是一句「成功 / 失败」，错在哪、改了哪条全靠猜。
                let ok = value.get("ok").and_then(Value::as_bool);
                let tasks = value
                    .get("tasks")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let errors = value
                    .get("errors")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                // ok 缺失不能当成失败：那会写出「failed 但没有 error」这种自相矛盾的行，
                // 模型只能靠猜，而它猜的方向通常是错的。
                let head = match (ok, errors.is_empty()) {
                    (Some(true), _) => format!("automation reloaded — {} task(s)", tasks.len()),
                    (Some(false), false) => {
                        format!("automation reload failed — {} error(s)", errors.len())
                    }
                    (Some(false), true) => {
                        "automation reload failed — receipt carries no error detail".to_string()
                    }
                    (None, true) => format!("automation reloaded — {} task(s)", tasks.len()),
                    (None, false) => {
                        format!("automation reload failed — {} error(s)", errors.len())
                    }
                };
                let mut lines = vec![head];
                for task in &tasks {
                    let id = value_string(task, "id").unwrap_or_default();
                    let command = value_string(task, "command").unwrap_or_default();
                    let state = value_string(task, "state").unwrap_or_default();
                    let cadence = match task.get("intervalSeconds").and_then(Value::as_u64) {
                        Some(seconds) if seconds > 0 => format!("every {seconds}s"),
                        _ => "resident".to_string(),
                    };
                    lines.push(format!("- {id}: {command} ({cadence}, {state})"));
                }
                for error in &errors {
                    if let Some(text) = error.as_str() {
                        lines.push(format!("- error: {text}"));
                    }
                }
                Some(lines.join("\n"))
            } else {
                let token = value_string(value, "token").unwrap_or_default();
                // 清单必须跟到模型眼前，并且带上最近一次执行结果：
                // 「脚本跑没跑、成没成」应该从回执直接读到，不该去翻日志或猜状态文件。
                let mut lines = vec![guide];
                let tasks = value
                    .get("tasks")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if tasks.is_empty() {
                    lines.push("manifest: no tasks registered".to_string());
                } else {
                    lines.push(format!("manifest: {} task(s)", tasks.len()));
                    for task in &tasks {
                        let id = value_string(task, "id").unwrap_or_default();
                        let command = value_string(task, "command").unwrap_or_default();
                        let cadence = match task.get("intervalSeconds").and_then(Value::as_u64) {
                            Some(seconds) if seconds > 0 => format!("every {seconds}s"),
                            _ => "resident".to_string(),
                        };
                        let running =
                            task.get("running").and_then(Value::as_bool).unwrap_or(false);
                        let mut status =
                            if running { "running".to_string() } else { "not running".to_string() };
                        if let Some(last) = task.get("lastRun").filter(|last| !last.is_null()) {
                            let code = last
                                .get("exitCode")
                                .and_then(Value::as_i64)
                                .map(|code| code.to_string())
                                .unwrap_or_else(|| "unknown".to_string());
                            let duration =
                                last.get("durationMs").and_then(Value::as_u64).unwrap_or(0);
                            let at =
                                last.get("finishedAtMs").and_then(Value::as_u64).unwrap_or(0);
                            status.push_str(&format!(
                                "; last run {} exit {code} in {duration}ms",
                                receipt_ago_text(at)
                            ));
                        } else if running {
                            status.push_str("; no run finished yet");
                        }
                        lines.push(format!("- {id}: {command} ({cadence}) — {status}"));
                    }
                }
                lines.push(format!("token: {token}"));
                // 最近日志跟到模型眼前：问一次 get 就能看到脚本刚打印了什么、上一轮怎么退出的，
                // 不必去猜日志路径、也不必拿脚本自己的状态文件当证据。
                let recent = value
                    .get("recentLog")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if recent.is_empty() {
                    lines.push("recent log: nothing for this conversation yet".to_string());
                } else {
                    lines.push(format!("recent log (last {}):", recent.len()));
                    for line in &recent {
                        if let Some(text) = line.as_str() {
                            lines.push(format!("  {text}"));
                        }
                    }
                }
                Some(lines.join("\n"))
            }
        }
        "team_recruit" => {
            let role = value_string(value, "role").unwrap_or_default();
            let display = value_string(value, "displayName")
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| role.clone());
            let head = if role.is_empty() || role == display {
                format!("recruited {display} — not activated yet, use team_send")
            } else {
                format!("recruited {role} ({display}) — not activated yet, use team_send")
            };
            Some(format!(
                "{head}\n已新建独立队员会话并分配永久编号 {display}（不复用），但队员尚未激活、尚未开始执行，且入队留痕不会自动唤醒你替用户答复；请立即调用 team_send 发送首条任务指令，若暂不派活则继续当前主线。"
            ))
        }
        "team_dismiss_member" => {
            let role = value_string(value, "displayName").unwrap_or_default();
            let head = if role.is_empty() {
                "dismissed member".to_string()
            } else {
                format!("dismissed {role}")
            };
            let note = value_string(value, "note")
                .filter(|note| !note.trim().is_empty())
                .map(|note| format!("\n{note}"))
                .unwrap_or_default();
            Some(format!(
                "{head}\n该队员已从在队名册请离并停止后续派活，其历史编号永久保留不复用，用户侧历史记录仍可查阅；请继续当前任务或调用 team_info 核对剩余在队队员，如需替补可重新调用 team_recruit。{note}"
            ))
        }
        "team_send" => {
            // 回执里点名用显示名（外部智能体带 `#N`）；`role` 是裸人格名，多实例时分不清。
            let role = value_string(value, "displayName")
                .filter(|value| !value.trim().is_empty())
                .or_else(|| value_string(value, "role"))
                .unwrap_or_default();
            let issue = value
                .get("issueNumber")
                .and_then(Value::as_u64)
                .or_else(|| value.get("issue").and_then(Value::as_u64))
                .unwrap_or(0);
            let fresh = value_string(value, "context")
                .map(|text| text.eq_ignore_ascii_case("fresh"))
                .unwrap_or(false);
            let plan_path = value_string(value, "planPath");
            let issue_title = value_string(value, "issueTitle")
                .map(|title| receipt_inline_text(&title, 40))
                .filter(|title| !title.is_empty());
            let issue_status = value_string(value, "issueStatus")
                .map(|status| receipt_inline_text(&status, 16))
                .filter(|status| !status.is_empty());
            // 传信会把队员的议题推到进行中，推成了哪一格单独说一句，别让模型自己猜。
            let issue_status_text = value_string(value, "issueStatusText")
                .map(|text| receipt_inline_text(&text, 60))
                .filter(|text| !text.is_empty());
            let issue_segment = if issue == 0 {
                String::new()
            } else {
                match (&issue_title, &issue_status) {
                    (Some(title), Some(status)) => {
                        format!(" (issue #{issue}: {title} — status: {status})")
                    }
                    (Some(title), None) => format!(" (issue #{issue}: {title})"),
                    (None, Some(status)) => format!(" (issue #{issue} — status: {status})"),
                    _ => format!(" (issue #{issue})"),
                }
            };
            let issue_reminder = if issue_status_text.is_some()
                || issue == 0
                || (issue_title.is_none() && issue_status.is_none())
            {
                ""
            } else {
                "记得核对该队员绑定的议题与其状态是否准确。"
            };
            let status_note = issue_status_text
                .map(|text| format!("{text}。"))
                .unwrap_or_default();
            let head = if fresh {
                let suffix = if plan_path.is_some() { " with plan" } else { "" };
                if role.is_empty() {
                    format!("sent (fresh{suffix}){issue_segment}")
                } else {
                    format!("sent (fresh{suffix}) to {role}{issue_segment}")
                }
            } else if role.is_empty() {
                "sent".to_string()
            } else if issue == 0 {
                format!("sent to {role}")
            } else {
                format!("sent to {role}{issue_segment}")
            };
            // 两支共用的中间行保留：派完没有别的活时提醒模型结束本轮等唤醒，避免轮询或 sleep。
            let detail = if fresh {
                let start = match plan_path.as_deref() {
                    Some(path) => format!("按计划文件 {path} 开始执行，未读正文"),
                    None => "仅以本信为起点".to_string(),
                };
                // 对端清理结果必须让模型看见：不支持清理时它不能以为已经断了对端历史。
                let peer_note = value_string(value, "contextNote")
                    .filter(|note| !note.trim().is_empty())
                    .map(|note| format!("{note}"))
                    .unwrap_or_default();
                format!(
                    "{status_note}已插入全新上下文分界并投递，目标会话将清空此前对话、todo 与已加载 MCP 工具名单（{start}），同批后续引导将顺延至下一轮；{peer_note}有别的独立任务继续推进，没有就结束本轮等系统唤醒。{issue_reminder}"
                )
            } else {
                let note = match value_string(value, "note") {
                    Some(note) => format!("（{note}）"),
                    None => String::new(),
                };
                format!(
                    "{status_note}消息已投递，目标将在当前工具步骤后读取并接续原有上下文{note}；有别的独立任务继续推进，没有就结束本轮等系统唤醒。{issue_reminder}"
                )
            };
            let pending_todo = value_string(value, "pendingTodoText")
                .map(|text| receipt_inline_text(&text, 400))
                .filter(|text| !text.is_empty());
            let pending_segment = pending_todo
                .map(|text| format!("\n{text}"))
                .unwrap_or_default();
            Some(format!(
                "{head}\ndone/fail auto-notifies and wakes you; end this turn if nothing else is ready\n{detail}{pending_segment}"
            ))
        }
        "submit_discussion" => {
            let issue_numbers = value
                .get("issueNumbers")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_u64)
                        .filter(|number| *number > 0)
                        .map(|number| format!("#{number}"))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let issue_segment = if issue_numbers.is_empty() {
                "并唤醒主会话处理".to_string()
            } else {
                format!(
                    "涉及议题 {}，主会话将被唤醒处理",
                    issue_numbers.join("、")
                )
            };
            Some(format!(
                "讨论结论已提交到主会话，{issue_segment}。下一步停在这里，不要重复提交同一份结论，也不要把结论当成已执行结果。"
            ))
        }
        "team_report" => {
            // intent 只在内部 JSON 里路由分支，不外显成字段名，落在句意里：
            // 提问是把问题抛上来等定夺，不能让队员当成已完成去收尾总结。
            // 老回执没有 intent 字段时按汇报处理（缺省即 report）。
            if value_string(value, "intent").as_deref() == Some("question") {
                // 提问同样会把自己的在办议题退回待议，回执里说清这一格的变化。
                let status_text = value_string(value, "issueStatusText").unwrap_or_default();
                let status_segment = if status_text.is_empty() {
                    String::new()
                } else {
                    format!("{status_text}，")
                };
                Some(format!(
                    "提问已落到队长当前轮次，{status_segment}正在等队长回应。不要自行收尾，不要重复提问，也不要接着往下推，停在这里等他的定夺。"
                ))
            } else {
                let issue = value.get("issueNumber").and_then(Value::as_u64);
                let issue_title = value_string(value, "issueTitle").unwrap_or_default();
                let issue_segment = match issue {
                    Some(number) if !issue_title.is_empty() => {
                        format!("并挂在议题 #{number}「{issue_title}」上")
                    }
                    Some(number) => format!("并挂在议题 #{number} 上"),
                    None => "未挂具体议题".to_string(),
                };
                let status_text = value_string(value, "issueStatusText").unwrap_or_default();
                let status_segment = if status_text.is_empty() {
                    String::new()
                } else {
                    format!("{status_text}。")
                };
                Some(format!(
                    "汇报已落到队长当前轮次，{issue_segment}。{status_segment}本轮汇报已完成，请向用户输出清晰、简洁的阶段进展或结论总结，不要重复提交同一份汇报。"
                ))
            }
        }
        "team_model" => {
            // list 有 window，share 有 ok：两套返回值的判据就在这一个字段上。
            if value.get("window").is_some() {
                let window = value_string(value, "window").unwrap_or_default();
                let window_label = match window.as_str() {
                    "24h" => "近 24 小时",
                    "7d" => "近 7 天",
                    "empty" => "最近无记录",
                    _ => "近期",
                };
                let models = receipt_array(value, "models");
                let others = receipt_array(value, "others");
                let mut lines = Vec::new();
                if models.is_empty() && others.is_empty() {
                    lines.push(format!("当前没有可用模型记录（{window_label}）。"));
                    lines.push(
                        "列表只反映近期请求记录，不代表可推范围；配置里已有的模型可直接按 provider（供应商名或 #短ID）+ model 推送，不必先产生请求记录。"
                            .to_string(),
                    );
                } else {
                    if models.is_empty() {
                        lines.push(format!(
                            "近期没有请求记录，以下是全部未停用的已配置模型 {} 个（已停用的供应商与模型不列出）：",
                            others.len()
                        ));
                    } else {
                        lines.push(format!(
                            "近期有请求记录的模型 {} 个（{window_label}）：",
                            models.len()
                        ));
                    }
                    for model in models {
                        let provider_mark = model
                            .get("providerShortId")
                            .and_then(Value::as_u64)
                            .map(|number| format!("#{number}"))
                            .unwrap_or_else(|| "无供应商短 ID".to_string());
                        let provider_name =
                            value_string(model, "providerName").unwrap_or_default();
                        let name = value_string(model, "modelName").unwrap_or_default();
                        let model_mark = model
                            .get("modelShortId")
                            .and_then(Value::as_u64)
                            .map(|number| format!("（模型短 ID #{number}）"))
                            .unwrap_or_default();
                        let rate = model
                            .get("successRate")
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0);
                        let requests = model.get("requests").and_then(Value::as_u64).unwrap_or(0);
                        let pushable = model
                            .get("pushable")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let verdict = if pushable {
                            "可推".to_string()
                        } else {
                            value_string(model, "unpushableReason")
                                .filter(|text| !text.trim().is_empty())
                                .map(|reason| format!("不可推（{reason}）"))
                                .unwrap_or_else(|| "不可推".to_string())
                        };
                        lines.push(format!(
                            "- {provider_mark} {provider_name} / {name}{model_mark} 成功率 {:.1}%（{requests} 次请求）{verdict}{effort_note}",
                            rate * 100.0,
                            effort_note = team_model_receipt_effort_note(model)
                        ));
                    }
                    let excluded = receipt_array(value, "excluded");
                    if !excluded.is_empty() {
                        lines.push("未计入成功率的失败：".to_string());
                        for item in excluded {
                            let provider_mark = item
                                .get("providerShortId")
                                .and_then(Value::as_u64)
                                .map(|number| format!("#{number}"))
                                .unwrap_or_else(|| "无供应商短 ID".to_string());
                            let provider_name =
                                value_string(item, "providerName").unwrap_or_default();
                            let name = value_string(item, "modelName").unwrap_or_default();
                            let auth = item
                                .get("authFailures")
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let param = item
                                .get("paramFailures")
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let overflow = item
                                .get("contextOverflowFailures")
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            lines.push(format!(
                                "- {provider_mark} {provider_name} / {name}：鉴权 {auth}，参数 {param}，超长 {overflow}"
                            ));
                        }
                    }
                    if !others.is_empty() {
                        if !models.is_empty() {
                            lines.push(format!(
                                "其他已配置模型 {} 个（近期无请求记录）：",
                                others.len()
                            ));
                        }
                        for other in others {
                            let provider_mark = other
                                .get("providerShortId")
                                .and_then(Value::as_u64)
                                .map(|number| format!("#{number}"))
                                .unwrap_or_else(|| "无供应商短 ID".to_string());
                            let provider_name =
                                value_string(other, "providerName").unwrap_or_default();
                            let name = value_string(other, "modelName").unwrap_or_default();
                            let model_mark = other
                                .get("modelShortId")
                                .and_then(Value::as_u64)
                                .map(|number| format!("（模型短 ID #{number}）"))
                                .unwrap_or_default();
                            let pushable = other
                                .get("pushable")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let verdict = if pushable {
                                "可推".to_string()
                            } else {
                                value_string(other, "unpushableReason")
                                    .filter(|text| !text.trim().is_empty())
                                    .map(|reason| format!("不可推（{reason}）"))
                                    .unwrap_or_else(|| "不可推".to_string())
                            };
                            lines.push(format!(
                                "- {provider_mark} {provider_name} / {name}{model_mark} 无记录{verdict}{effort_note}",
                                effort_note = team_model_receipt_effort_note(other)
                            ));
                        }
                    }
                    lines.push(
                        "未出现在列表里的已配置模型仍可按名字推送。下一步用 team_model(action=share, provider=\"供应商名\"，或 provider=\"#短ID\", model=\"模型名\") 推送，也可传 model_short_id；思考等级用 reasoning_effort 指定（取值看上面各条模型的思考等级，不传落 medium）；都不传模型才推队长当前生效的模型（此时不传 reasoning_effort 保持队长当前档位）。不要传 #- ，不要猜内部配置 id。"
                            .to_string(),
                    );
                }
                Some(lines.join("\n"))
            } else {
                let display = value_string(value, "displayName")
                    .or_else(|| value_string(value, "role"))
                    .unwrap_or_else(|| "目标队员".to_string());
                let model = value_string(value, "modelName")
                    .filter(|text| !text.trim().is_empty())
                    .unwrap_or_else(|| "新模型".to_string());
                let timing = match value_string(value, "effectiveTiming").as_deref() {
                    Some("after_current_round") => "当前这一轮结束后生效",
                    Some("next_dispatch") => "下一次调度生效",
                    _ => "后续轮次生效",
                };
                let effort_note = value_string(value, "reasoningEffort")
                    .filter(|text| !text.trim().is_empty())
                    .map(|effort| format!("（思考等级 {effort}）"))
                    .unwrap_or_default();
                Some(format!(
                    "已把 {display} 的模型切到 {model}{effort_note}，{timing}；继续当前编排即可，这一轮不用等它生效。"
                ))
            }
        }
        "image_generate" | "image_edit" | "image_to_video" => {
            value_string(value, "message").map(|message| message)
        }
        // 浏览器工具面：回执只报「页面变成了什么 / 拿到什么 / 下一步怎么做」，
        // 流式会话号、世代、图片 mime 与像素尺寸都是传输细节，一个字都不进正文。
        "browser_operate" => {
            let executed = receipt_count(value, "executedCount");
            let steps = receipt_array(value, "steps");
            let page = value.get("page").cloned().unwrap_or(Value::Null);
            let url = value_string(&page, "url").unwrap_or_default();
            let title = value_string(&page, "title").unwrap_or_default();
            let device = value_string(&page, "device").unwrap_or_default();
            let mut lines = vec![format!("浏览器脚本已执行 {executed} 行，全部成功。")];
            lines.push(format!(
                "当前页面：{}（{}档）",
                browser_page_head(&url, &title),
                browser_device_label(&device)
            ));
            for step in steps {
                let line = step.get("line").and_then(Value::as_u64).unwrap_or(0);
                let kind = value_string(step, "kind").unwrap_or_default();
                let summary = value_string(step, "summary").unwrap_or_default();
                lines.push(format!(
                    "- 第 {line} 行 {kind}：{}",
                    receipt_inline_text(&summary, 160)
                ));
            }
            if let Some(in_script) = value_string(&page, "deviceInScript") {
                lines.push(format!(
                    "脚本内把设备档切成了{}：页面已重排，此前拿到的所有 uid 全部作废。",
                    browser_device_label(&in_script)
                ));
            }
            let screenshot_width = value.get("width").and_then(Value::as_u64);
            let screenshot_height = value.get("height").and_then(Value::as_u64);
            let screenshot_path =
                value_string(value, "screenshotPath").filter(|path| !path.trim().is_empty());
            if screenshot_path.is_some() || screenshot_width.is_some() {
                let size = match (screenshot_width, screenshot_height) {
                    (Some(width), Some(height)) => format!("（{width}×{height}）"),
                    _ => String::new(),
                };
                let path_note = screenshot_path
                    .map(|path| format!("，已存到 {path}"))
                    .unwrap_or_default();
                lines.push(format!(
                    "最后一张截图已作为图片随回执发给你{size}{path_note}；脚本内更早的截图只留了存盘路径、没有发图，需要看中间状态就单独再截一张。"
                ));
            }
            if let Some(profile) = value.get("profile").filter(|item| item.is_object()) {
                append_browser_profile_receipt_lines(profile, &mut lines);
            }
            lines.push(
                "下一步：要接着操作就先 browser_snapshot 重新拿 uid；页面或设备档一变，旧 uid 全部作废。"
                    .to_string(),
            );
            Some(lines.join("\n"))
        }
        "browser_snapshot" => {
            let url = value_string(value, "url").unwrap_or_default();
            let title = value_string(value, "title").unwrap_or_default();
            let node_count = receipt_count(value, "nodeCount");
            let snapshot = value.get("snapshot").and_then(Value::as_str).unwrap_or_default();
            let truncated = receipt_bool(value, "snapshotTruncated");
            let mut lines = vec![format!("页面：{}", browser_page_head(&url, &title))];
            if snapshot.trim().is_empty() {
                lines.push("快照为空：没有一个可读节点，页面可能还没加载完或是空白页。".to_string());
                lines.push(
                    "下一步：先用 browser_operate 打开目标地址或等页面加载完成后再抓；不要把空快照当成页面没有内容。"
                        .to_string(),
                );
                return Some(lines.join("\n"));
            }
            lines.push(if truncated {
                format!("快照已截断：共 {node_count} 个节点，只保留了前 16000 字符。")
            } else {
                format!("快照完整：{node_count} 个节点。")
            });
            lines.push(snapshot.to_string());
            lines.push(if truncated {
                "下一步：不要整页重抓；改用 selector 或 uid 只抓目标子树。".to_string()
            } else {
                "下一步：从上面挑 uid 交给 browser_operate 或 browser_inspect；页面或设备档一变，uid 全部作废。"
                    .to_string()
            });
            Some(lines.join("\n"))
        }
        "browser_inspect" => {
            let tag = value_string(value, "tag").unwrap_or_default();
            let uid = value_string(value, "uid");
            let role = value_string(value, "role");
            let label = value_string(value, "label");
            let mut head = format!("元素：{tag}");
            match (uid.as_deref(), role.as_deref()) {
                (Some(uid), Some(role)) => head.push_str(&format!("（uid {uid}，role {role}）")),
                (Some(uid), None) => head.push_str(&format!("（uid {uid}）")),
                (None, Some(role)) => head.push_str(&format!("（role {role}）")),
                (None, None) => {}
            }
            if let Some(label) = label.as_deref() {
                head.push_str(&format!("「{}」", receipt_inline_text(label, 60)));
            }
            let text = value_string(value, "text").unwrap_or_else(|| "（空）".to_string());
            let html = value_string(value, "outerHtml").unwrap_or_default();
            let html_text = if html.is_empty() {
                "（空）".to_string()
            } else if receipt_bool(value, "htmlTruncated") {
                format!(
                    "{}（已截断到前 500 字符）",
                    receipt_inline_text(&html, 500)
                )
            } else {
                receipt_inline_text(&html, 500)
            };
            let styles = browser_map_entries(
                value.get("styles").unwrap_or(&Value::Null),
            );
            let attributes = browser_map_entries(
                value.get("attributes").unwrap_or(&Value::Null),
            );
            let lines = vec![
                head,
                format!("文本：{}", receipt_inline_text(&text, 300)),
                format!(
                    "位置：CSS 像素 {}；截图帧像素 {}",
                    browser_rect_text(value.get("rect").unwrap_or(&Value::Null)),
                    browser_rect_text(value.get("frameRect").unwrap_or(&Value::Null))
                ),
                format!("HTML：{html_text}"),
                format!(
                    "样式：{}",
                    if styles.is_empty() { "无".to_string() } else { styles }
                ),
                format!(
                    "属性：{}",
                    if attributes.is_empty() {
                        "无".to_string()
                    } else {
                        attributes
                    }
                ),
                "下一步：用 uid 或 selector 直接操作；页面或设备档一变，uid 作废。".to_string(),
            ];
            Some(lines.join("\n"))
        }
        "browser_console_logs" => {
            let entries = receipt_array(value, "entries");
            if entries.is_empty() {
                return Some(
                    "控制台没有日志：当前会话缓冲里没有匹配条目。\n下一步：先触发页面动作或等加载完成后再查；空控制台不代表页面没问题。"
                        .to_string(),
                );
            }
            let mut lines = vec![format!("控制台日志 {} 条（按时间顺序）：", entries.len())];
            for entry in entries {
                let level = value_string(entry, "level").unwrap_or_else(|| "log".to_string());
                let text = value_string(entry, "text").unwrap_or_default();
                let mut line = format!("- [{level}] {}", receipt_inline_text(&text, 240));
                if let Some(source) = value_string(entry, "source") {
                    line.push_str(&format!("（{source}）"));
                }
                lines.push(line);
            }
            lines.push(
                "下一步：先处理 error 与 warn；要追单条报错用 browser_network 看它对应的请求。"
                    .to_string(),
            );
            Some(lines.join("\n"))
        }
        "browser_network" => {
            // 取响应体与列请求是两套形状，靠 body 键区分。
            if value.get("body").is_some() {
                let body = value.get("body").and_then(Value::as_str).unwrap_or_default();
                let truncated = receipt_bool(value, "responseTruncated");
                let base64 = receipt_bool(value, "base64Encoded");
                if base64 {
                    return Some(
                        "响应体是二进制内容（base64 编码），正文无法直接阅读。\n下一步：不要尝试解码猜内容；改看状态码、响应头或换文本类请求。"
                            .to_string(),
                    );
                }
                let mut lines = Vec::new();
                if body.trim().is_empty() {
                    lines.push("响应体为空：这条请求没有内容可读。".to_string());
                } else {
                    lines.push("响应体：".to_string());
                    lines.push(body.to_string());
                }
                if truncated {
                    lines.push("响应体已截断到前 8000 字符，后面还有内容。".to_string());
                }
                lines.push(
                    "下一步：需要全文就换更小的请求或分段取；不要拿截断内容下结论。".to_string(),
                );
                return Some(lines.join("\n"));
            }
            let entries = receipt_array(value, "entries");
            let total = receipt_count(value, "total").max(entries.len() as u64);
            let returned = receipt_count(value, "returned").max(entries.len() as u64);
            if entries.is_empty() {
                return Some(
                    "没有匹配的网络请求：当前会话缓冲为空。\n下一步：先触发页面加载或操作后再查；空列表不代表请求没发出去。"
                        .to_string(),
                );
            }
            let mut lines = vec![if total > returned {
                format!("网络请求共 {total} 条，只列出最近 {returned} 条：")
            } else {
                format!("网络请求 {returned} 条：")
            }];
            for entry in entries {
                let method = value_string(entry, "method").unwrap_or_default();
                let url = value_string(entry, "url").unwrap_or_default();
                let status = entry.get("status").and_then(Value::as_u64);
                let network_failed = receipt_bool(entry, "networkFailed");
                let http_failed = receipt_bool(entry, "httpFailed");
                let mut line = format!("- {method} ");
                if let Some(id) = value_string(entry, "requestId") {
                    line.push_str(&format!("requestId={id} "));
                }
                if network_failed {
                    line.push_str("网络失败 ");
                } else if let Some(status) = status {
                    line.push_str(&format!("{status} "));
                } else {
                    line.push_str("无状态码 ");
                }
                line.push_str(&receipt_inline_text(&url, 160));
                if http_failed && !network_failed {
                    line.push_str("（HTTP 失败）");
                }
                if let Some(error) = value_string(entry, "errorText") {
                    line.push_str(&format!("：{}", receipt_inline_text(&error, 120)));
                }
                lines.push(line);
            }
            lines.push(if total > returned {
                "更早的请求已滚出缓冲；要定位单条就把它的 requestId 传给 browser_network 取响应体。"
                    .to_string()
            } else {
                "下一步：要看某条响应体就把它的 requestId 传给 browser_network；只看列表判断不了内容。"
                    .to_string()
            });
            Some(lines.join("\n"))
        }
        "browser_set_device" => {
            let device = value_string(value, "device").unwrap_or_default();
            let width = value.get("width").and_then(Value::as_u64).unwrap_or(0);
            let height = value.get("height").and_then(Value::as_u64).unwrap_or(0);
            let scheme = value_string(value, "colorScheme").unwrap_or_default();
            Some(format!(
                "设备档已切到{}（{width}×{height}），配色{}。\n页面已按新档重排：此前拿到的所有 uid 全部作废，导航与点击前必须重新 browser_snapshot。",
                browser_device_label(&device),
                browser_color_scheme_label(&scheme)
            ))
        }
        "browser_pick_element" => {
            if !receipt_bool(value, "picked") {
                return Some(
                    value_string(value, "note").unwrap_or_else(|| {
                        "该坐标上没有元素。\n下一步：先 browser_snapshot 定位元素，或换坐标重试。"
                            .to_string()
                    }),
                );
            }
            let uid = value_string(value, "uid");
            let html = value_string(value, "outerHtml").unwrap_or_default();
            let mut lines = vec![match uid.as_deref() {
                Some(uid) => format!("已选中元素，uid {uid}（可直接传给 browser_operate 或 browser_inspect）。"),
                None => "已选中元素，但这个节点没有 uid，不能按 uid 寻址。".to_string(),
            }];
            lines.push(format!(
                "位置：截图帧像素 {}",
                browser_rect_text(value.get("frameRect").unwrap_or(&Value::Null))
            ));
            lines.push(format!(
                "HTML：{}",
                if html.is_empty() {
                    "（空）".to_string()
                } else if receipt_bool(value, "htmlTruncated") {
                    format!(
                        "{}（已截断到前 500 字符）",
                        receipt_inline_text(&html, 500)
                    )
                } else {
                    receipt_inline_text(&html, 500)
                }
            ));
            if let Some(details) = value.get("details") {
                let tag = value_string(details, "tag").unwrap_or_default();
                let id = value_string(details, "id").unwrap_or_default();
                let classes = receipt_array(details, "classes")
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|item| !item.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(".");
                let mut head = tag;
                if !id.is_empty() {
                    head.push_str(&format!("#{id}"));
                }
                if !classes.is_empty() {
                    head.push_str(&format!(".{classes}"));
                }
                if !head.is_empty() {
                    lines.push(format!("结构：{head}"));
                }
                if let Some(path) = value_string(details, "path") {
                    lines.push(format!("路径：{path}"));
                }
            }
            lines.push(match uid {
                Some(_) => "下一步：直接用这个 uid 操作；页面或设备档一变，uid 作废。".to_string(),
                None => {
                    "下一步：这个节点没有 uid，改用 CSS 选择器操作；或先 browser_snapshot 找带 uid 的可点节点。"
                        .to_string()
                }
            });
            Some(lines.join("\n"))
        }
        _ => None,
    }
}

/// 空名册时的回执正文：把可用智能体按「能拿它做什么」分组摆出来，并说清先招募才能派活。
///
/// 只列智能体与外部智能体两组：内置子智能体（worker / reviewer / explore）名字固定、
/// 本来就能直接委托，铺进名单只会让模型以为它们要先招募。
/// 候选回执行：一人一行，职责描述为空时只写名字，不留孤立分隔符。
fn team_candidate_receipt_lines(items: &[Value]) -> Vec<String> {
    if items.is_empty() {
        return vec!["（无）".to_string()];
    }
    items
        .iter()
        .map(|item| {
            let name = value_string(item, "name").unwrap_or_default();
            let duty = value_string(item, "duty").unwrap_or_default();
            if duty.is_empty() {
                format!("- {name}")
            } else {
                format!("- {name} — {duty}")
            }
        })
        .collect()
}

/// team_info 里一个会话的模型尾巴：` 模型：供应商名 / 模型名`，继承来的在尾巴上标
/// 「（继承）」——显式推过的与跟队长用同一个在这里要分得清。
/// 供应商与模型名都拿不到时返回空串：回执不打半截的「模型： / 」。
fn team_info_model_suffix(model: Option<&Value>) -> String {
    let Some(model) = model else {
        return String::new();
    };
    let label = match (
        value_string(model, "providerName"),
        value_string(model, "modelName"),
    ) {
        (Some(provider), Some(model_name)) => format!("{provider} / {model_name}"),
        (Some(provider), None) => provider,
        (None, Some(model_name)) => model_name,
        (None, None) => return String::new(),
    };
    let mut suffix = format!(" 模型：{label}");
    if receipt_bool(model, "inherited") {
        suffix.push_str("（继承）");
    }
    suffix
}

fn team_info_empty_roster_note(value: &Value) -> String {
    let names_of = |key: &str| -> Vec<String> {
        receipt_array(value, key)
            .iter()
            .filter_map(|item| {
                item.as_str()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(ToOwned::to_owned)
            })
            .collect()
    };
    let mut parts = Vec::<String>::new();
    let agents = names_of("availableTeammates");
    if !agents.is_empty() {
        parts.push(format!("智能体（可招募为队员）：{}", agents.join("、")));
    }
    let external = names_of("availableExternalTeammates");
    if !external.is_empty() {
        parts.push(format!("外部智能体（只能招募为队员，不能作为委托目标）：{}", external.join("、")));
    }
    let available = if parts.is_empty() {
        "当前没有可用智能体，请先用 config 工具新建一个再招募".to_string()
    } else {
        parts.join("；")
    };
    format!(
        "当前队伍暂无在队队员，用户侧尚无队员接手任务（{available}）。如需分工协作，先调用 team_recruit 招募；无需组队则直接在当前会话处理并回复用户。"
    )
}

fn value_string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).map(ToOwned::to_owned)
}

/// team_model 条目里的思考等级片段：`reasoningEfforts` 缺失或为空时不输出（兼容旧回执）。
fn team_model_receipt_effort_note(item: &Value) -> String {
    let labels: Vec<&str> = receipt_array(item, "reasoningEfforts")
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();
    if labels.is_empty() {
        return String::new();
    }
    let default_effort = value_string(item, "defaultReasoningEffort")
        .unwrap_or_else(|| "medium".to_string());
    format!("；思考等级：{}（默认 {default_effort}）", labels.join(" / "))
}

fn provider_tool_metadata_from_value(tool_name: &str, value: &Value) -> ProviderToolMetadata {
    let mut metadata = ProviderToolMetadata {
        backup_record_id: value_string(value, "backupRecordId"),
        ..ProviderToolMetadata::default()
    };
    match tool_name {
        "exec" => {
            metadata.exit_code = value.get("exitCode").and_then(Value::as_i64);
            metadata.wall_time_ms = value.get("durationMs").and_then(Value::as_u64);
            metadata.timed_out = value.get("timedOut").and_then(Value::as_bool).unwrap_or(false);
            metadata.truncated = value.get("truncated").and_then(Value::as_bool).unwrap_or(false);
            metadata.output_paths.extend(
                ["stdoutOutputPath", "stderrOutputPath"]
                    .into_iter()
                    .filter_map(|key| value_string(value, key)),
            );
        }
        "contact_send_files" => {
            let status = value_string(value, "status").unwrap_or_default();
            let stop = status.eq_ignore_ascii_case("done")
                || value.get("stop_tool_loop").and_then(Value::as_bool)
                    .or_else(|| value.get("done").and_then(Value::as_bool))
                    .unwrap_or(false);
            metadata.control = ProviderToolControl::Contact { stop };
        }
        "plan" => {
            metadata.control = ProviderToolControl::Plan {
                action: value_string(value, "action").unwrap_or_default(),
                path: value_string(value, "path").unwrap_or_default(),
                stop: value.get("should_stop_tool_loop").and_then(Value::as_bool)
                    .or_else(|| value.get("stop_tool_loop").and_then(Value::as_bool))
                    .unwrap_or(false),
            };
        }
        _ => {}
    }
    metadata
}

fn provider_tool_output_from_value(tool_name: &str, value: &Value) -> String {
    if let Some(text) = tool_receipt_text(tool_name, value) {
        return text;
    }
    match tool_name {
        "exec" | "server" => {
            if value.get("background").and_then(Value::as_bool) == Some(true) {
                // 后台态是一份结构，正文只给拍平后的可读行，不再整体序列化成 JSON。
                return tool_value_readable_text(value);
            }
            if let Some(aggregated_output) = value
                .get("aggregatedOutput")
                .and_then(Value::as_str)
            {
                return aggregated_output.to_string();
            }
            let stdout = value.get("stdout").and_then(Value::as_str).unwrap_or_default();
            let stderr = value.get("stderr").and_then(Value::as_str).unwrap_or_default();
            match (stdout.is_empty(), stderr.is_empty()) {
                (false, true) => stdout.to_string(),
                (true, false) => stderr.to_string(),
                (false, false) => format!("{stdout}\n{stderr}"),
                (true, true) => {
                    let mut text = value
                        .get("message")
                        .and_then(Value::as_str)
                        .or_else(|| value.get("blockedReason").and_then(Value::as_str))
                        .unwrap_or("(no output)")
                        .to_string();
                    if let Some(hint) = value.get("commitmentHint").and_then(Value::as_str) {
                        text.push_str("\n\ncommitment 填入：\n「");
                        text.push_str(hint);
                        text.push('」');
                    }
                    text
                }
            }
        }
        "fetch" => value.get("content").and_then(Value::as_str).filter(|text| !text.is_empty())
            .or_else(|| value.get("message").and_then(Value::as_str))
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| tool_value_readable_text(value)),
        "config" => value.get("result")
            .map(tool_value_readable_text)
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| tool_value_readable_text(value)),
        "read" | "read_media" => value.get("content").and_then(Value::as_str)
            .or_else(|| value.get("text").and_then(Value::as_str))
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| tool_value_readable_text(value)),
        "image_generate" | "image_edit" | "image_to_video" => value.get("message").and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| tool_value_readable_text(value)),
        _ => tool_value_readable_text(value),
    }
}

fn provider_tool_result_from_value(tool_name: &str, mut value: Value) -> ProviderToolResult {
    let metadata = provider_tool_metadata_from_value(tool_name, &value);
    let images = match tool_name {
        "operate" | "read_media" => {
            let payload = value.get("data").unwrap_or(&value);
            extract_forward_images_from_value(payload)
        }
        // read 的 PDF 图片模式（readerKind=pdf_image_direct）把每页 base64 放在顶层 parts 数组，
        // 必须提取成 Image part 走图片通道，否则会被当作文本预算截断。
        // 文本/Office 模式的结果没有 parts，extract 返回空，行为不变。
        "read" => extract_forward_images_from_value(&value),
        // browser_operate 的回包把脚本最后一张截图放在顶层
        // {imageBase64, imageMime, width, height}，走同一套提取把图变成 Image part；
        // 中间截图不进回执（executor 只保留最后一张），不会成倍消耗视觉 token。
        "browser_operate" => extract_forward_images_from_value(&value),
        _ => Vec::new(),
    };
    if !images.is_empty() {
        remove_inline_media_from_tool_value(&mut value);
    }
    remove_top_level_internal_tool_fields(&mut value);
    let output = provider_tool_output_from_value(tool_name, &value);
    let mut parts = vec![ProviderToolResultPart::Text { text: output.clone() }];
    parts.extend(images.into_iter().map(|image| ProviderToolResultPart::Image {
        mime: image.mime,
        data_base64: image.base64,
        width: image.width,
        height: image.height,
    }));
    ProviderToolResult {
        output,
        metadata,
        parts,
        is_error: false,
    }
}

fn remove_top_level_internal_tool_fields(value: &mut Value) {
    let Value::Object(map) = value else {
        return;
    };
    // 这里列出的是会被从工具返回值顶层剥离的内部字段名。
    // 新增工具的返回值若用到这些词（尤其 "done"，太容易与业务语义撞上），
    // 改成 JSON 返回前必须先从本名单移除对应项，否则会被静默剥掉。
    const INTERNAL_FIELDS: &[&str] = &[
        "ok",
        "approved",
        "durationMs",
        "elapsed_ms",
        "timedOut",
        "truncated",
        "stdoutTruncated",
        "stderrTruncated",
        "stdoutOutputPath",
        "stderrOutputPath",
        "backupRecordId",
        "stop_tool_loop",
        "should_stop_tool_loop",
        "done",
    ];
    for key in INTERNAL_FIELDS {
        map.remove(*key);
    }
}

fn parse_runtime_tool_args<T>(args_json: &str) -> Result<T, String>
where
    T: for<'de> Deserialize<'de>,
{
    if args_json.trim().is_empty() {
        serde_json::from_str::<T>("{}")
    } else {
        serde_json::from_str::<T>(args_json)
    }
    .map_err(|err| format!("Parse tool args failed: {err}"))
}

impl<T> RuntimeToolDyn for T
where
    T: RuntimeValueTool,
{
    fn name(&self) -> String {
        T::NAME.to_string()
    }

    fn timeout_override(&self, args_json: &str) -> Option<std::time::Duration> {
        T::timeout_override(args_json)
    }

    fn is_mcp_tool(&self) -> bool {
        false
    }

    fn call_json(&self, args_json: String) -> RuntimeToolCallFuture<'_> {
        Box::pin(async move {
            let args = parse_runtime_tool_args::<T::Args>(&args_json)?;
            let output_value = self.call_typed(args).await.map_err(|err| err.to_string())?;
            Ok(provider_tool_result_from_value(T::NAME, output_value))
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
enum ProviderToolResultPart {
    Text {
        text: String,
    },
    Image {
        mime: String,
        data_base64: String,
        width: u32,
        height: u32,
    },
    Resource {
        mime: Option<String>,
        uri: Option<String>,
        text: String,
    },
    Audio {
        mime: String,
        data_base64: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ProviderToolResult {
    output: String,
    metadata: ProviderToolMetadata,
    parts: Vec<ProviderToolResultPart>,
    is_error: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
struct ProviderToolMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    exit_code: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wall_time_ms: Option<u64>,
    #[serde(skip_serializing_if = "bool_is_false")]
    timed_out: bool,
    #[serde(skip_serializing_if = "bool_is_false")]
    truncated: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    output_paths: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_output_lines: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    backup_record_id: Option<String>,
    #[serde(skip_serializing_if = "provider_tool_control_is_none")]
    control: ProviderToolControl,
}

fn bool_is_false(value: &bool) -> bool {
    !*value
}

fn provider_tool_control_is_none(control: &ProviderToolControl) -> bool {
    matches!(control, ProviderToolControl::None)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
enum ProviderToolControl {
    #[default]
    None,
    Contact { stop: bool },
    Plan { action: String, path: String, stop: bool },
}

impl ProviderToolResult {
    fn text(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            output: text.clone(),
            metadata: ProviderToolMetadata::default(),
            parts: vec![ProviderToolResultPart::Text { text }],
            is_error: false,
        }
    }

    fn error(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            output: text.clone(),
            metadata: ProviderToolMetadata::default(),
            parts: vec![ProviderToolResultPart::Text { text }],
            is_error: true,
        }
    }
}

#[cfg(test)]
mod runtime_tool_result_tests {
    use super::*;

    #[test]
    fn team_info_receipt_should_name_members_by_display_name() {
        // 名册上认人靠 displayName：同 agent 多实例只有它带 `#N`。
        // 回执同时带 role（裸人格名）与 displayName，压缩视图必须取后者。
        let text = tool_receipt_text(
            "team_info",
            &serde_json::json!({
                "ok": true,
                "scope": "active",
                "activeMemberCount": 2,
                "members": [
                    {
                        "role": "worker",
                        "displayName": "worker #1",
                        "number": 1,
                        "duty": "查资料",
                        "status": "active",
                        "state": "idle",
                        "conversationId": "c1",
                        "shortId": 763
                    },
                    {
                        "role": "worker",
                        "displayName": "worker #2",
                        "number": 2,
                        "duty": "写文档",
                        "status": "active",
                        "state": "idle",
                        "conversationId": "c2",
                        "shortId": 764
                    }
                ],
                "hasActiveMember": true
            }),
        )
        .expect("team_info receipt");

        assert!(text.contains("worker #1"), "名册要带实例编号：{text}");
        assert!(text.contains("worker #2"), "名册要带实例编号：{text}");
        assert_eq!(text.matches("worker #").count(), 2, "两个实例各出现一次：{text}");
    }

    #[test]
    fn team_info_receipt_should_fall_back_to_role_without_display_name() {
        // 老回执（或别的调用方）只给 role 时，名册不能变成 unknown。
        let text = tool_receipt_text(
            "team_info",
            &serde_json::json!({
                "ok": true,
                "members": [{
                    "role": "李工",
                    "duty": "查资料",
                    "status": "active",
                    "state": "idle",
                    "conversationId": "c1"
                }]
            }),
        )
        .expect("team_info receipt");

        assert!(text.contains("李工"), "{text}");
    }

    #[test]
    fn team_info_receipt_should_show_leader_and_member_models() {
        // 队长行放最前并带模型；队员行末尾带自己的模型，继承的标「（继承）」，
        // 显式推过的只带模型串、不带继承标记——两件事在回执里要分得清。
        let text = tool_receipt_text(
            "team_info",
            &serde_json::json!({
                "ok": true,
                "leaderModel": {
                    "apiConfigId": "provider-a::model-a",
                    "providerName": "某某供应商",
                    "modelName": "model-a",
                    "inherited": true
                },
                "members": [
                    {
                        "role": "worker",
                        "displayName": "worker #1",
                        "duty": "查资料",
                        "status": "active",
                        "state": "idle",
                        "conversationId": "c1",
                        "shortId": 763,
                        "model": {
                            "apiConfigId": "provider-a::model-b",
                            "providerName": "某某供应商",
                            "modelName": "model-b",
                            "inherited": false
                        }
                    },
                    {
                        "role": "worker",
                        "displayName": "worker #2",
                        "duty": "写文档",
                        "status": "active",
                        "state": "idle",
                        "conversationId": "c2",
                        "shortId": 764,
                        "model": {
                            "apiConfigId": "provider-a::model-a",
                            "providerName": "某某供应商",
                            "modelName": "model-a",
                            "inherited": true
                        }
                    }
                ]
            }),
        )
        .expect("team_info receipt");

        assert!(
            text.contains("队长 模型：某某供应商 / model-a（继承）"),
            "队长行要带模型且标明继承：{text}"
        );
        let explicit_line = text
            .lines()
            .find(|line| line.contains("worker #1"))
            .expect("worker #1 line");
        assert!(
            explicit_line.ends_with("模型：某某供应商 / model-b"),
            "显式推过的队员行末尾是自己的模型、不带继承标记：{explicit_line}"
        );
        let inherited_line = text
            .lines()
            .find(|line| line.contains("worker #2"))
            .expect("worker #2 line");
        assert!(
            inherited_line.ends_with("模型：某某供应商 / model-a（继承）"),
            "继承的队员行末尾带队长模型与继承标记：{inherited_line}"
        );
        assert_eq!(
            text.matches("（继承）").count(),
            2,
            "继承标记只出现在队长与继承队员两处：{text}"
        );
    }

    #[test]
    fn submit_discussion_receipt_should_report_state_without_echoing_ids() {
        let text = tool_receipt_text(
            "submit_discussion",
            &serde_json::json!({
                "parentConversationId": "parent-conv-1",
                "messageId": "msg-1",
                "issueNumbers": [5, 7]
            }),
        )
        .expect("submit_discussion receipt");

        assert!(text.contains("已提交到主会话"), "{text}");
        assert!(
            text.contains("#5") && text.contains("#7"),
            "涉及议题要带编号：{text}"
        );
        assert!(
            text.contains("不要重复提交同一份结论"),
            "下一步要说清别重提：{text}"
        );
        assert!(
            !text.contains("parent-conv-1") && !text.contains("msg-1"),
            "回执不回显会话与消息 id：{text}"
        );
    }

    #[test]
    fn structured_tool_result_is_readable_text_not_json() {
        // TimerRecord 按驼峰序列化，夹具照真实形状来。
        let result = provider_tool_result_from_value(
            "timer",
            serde_json::json!({
                "id": "42",
                "message": "每天早上九点提醒开会",
                "dispatchMode": "direct",
                "cron": "0 9 * * *",
                "nextRunAt": "2026-03-02T09:00:00+08:00",
                "enabled": true,
            }),
        );
        assert!(result.output.contains("42"));
        assert!(result.output.contains("每天早上九点提醒开会"));
        assert!(result.output.contains("next:2026-03-02T09:00:00+08:00"));
        assert!(!result.output.contains("{\""));
        assert!(!result.output.contains("dispatchMode:"));
    }

    #[test]
    fn browser_operate_result_forwards_last_screenshot_as_image_part() {
        // 真实回包：页面信息在嵌套 page 里、没有顶层 ok；截图字段只描述最后一张。
        let result = provider_tool_result_from_value(
            "browser_operate",
            serde_json::json!({
                "executedCount": 3,
                "elapsedMs": 1200,
                "steps": [
                    {"line": 1, "kind": "navigate", "ok": true, "summary": "打开 https://example.com/"},
                    {"line": 2, "kind": "click", "ok": true, "summary": "点击 link n3"},
                    {"line": 3, "kind": "screenshot", "ok": true, "summary": "截图 1280x800，存盘 /tmp/a.png"}
                ],
                "page": {"url": "https://example.com/", "title": "Example Domain", "device": "desktop"},
                "imageBase64": "data:image/png;base64,iVBORw0KGgo=",
                "imageMime": "image/png",
                "width": 1280,
                "height": 800,
                "screenshotPath": "/tmp/a.png",
            }),
        );

        assert!(
            !result.output.contains("iVBORw0KGgo="),
            "截图 base64 不许留在正文：{}",
            result.output
        );
        assert!(
            result.output.contains("已执行 3 行"),
            "要报实际执行行数：{}",
            result.output
        );
        assert!(
            result.output.contains("Example Domain")
                && result.output.contains("https://example.com/"),
            "正文要带页面地址与标题：{}",
            result.output
        );
        assert!(
            result.output.contains("最后一张截图已作为图片随回执发给你（1280×800）"),
            "要说明最后一张截图已发图并带尺寸：{}",
            result.output
        );
        assert!(
            result.output.contains("/tmp/a.png"),
            "已落盘的截图要带路径：{}",
            result.output
        );
        assert!(
            result.output.contains("更早的截图只留了存盘路径"),
            "要提醒中间截图没有发图：{}",
            result.output
        );
        for internal in [
            "imageMime",
            "imageBase64",
            "pageUrl",
            "pageTitle",
            "sessionId",
            "epoch",
        ] {
            assert!(
                !result.output.contains(internal),
                "回执泄露内部字段 {internal}：{}",
                result.output
            );
        }
        assert_eq!(result.parts.len(), 2);
        match &result.parts[1] {
            ProviderToolResultPart::Image {
                mime,
                data_base64,
                width,
                height,
            } => {
                assert_eq!(mime, "image/png");
                assert_eq!(data_base64, "iVBORw0KGgo=");
                assert_eq!((*width, *height), (1280, 800), "图片 part 要带真实像素尺寸");
            }
            other => panic!("expected image part, got {other:?}"),
        }
    }

    #[test]
    fn browser_network_receipt_keeps_request_id_on_each_request() {
        let text = tool_receipt_text(
            "browser_network",
            &serde_json::json!({"entries": [
                {"requestId":"1234.5", "method":"GET", "url":"/first", "status":200},
                {"requestId":"1234.6", "method":"GET", "url":"/second", "networkFailed":true}
            ]}),
        )
        .expect("网络清单应生成可读回执");
        for (id, url) in [("1234.5", "/first"), ("1234.6", "/second")] {
            let key = format!("requestId={id}");
            assert!(
                text.lines().any(|line| line.contains(&key) && line.contains(url)),
                "缺少与请求对应的响应体查询参数：{text}"
            );
        }
    }

    #[test]
    fn browser_set_device_receipt_should_warn_uid_invalidation_and_hide_stream_fields() {
        let text = tool_receipt_text(
            "browser_set_device",
            &serde_json::json!({
                "width": 390,
                "height": 844,
                "device": "phone",
                "colorScheme": "dark",
                "url": "",
                "title": "",
                "sessionId": "stream-1",
                "epoch": 7,
            }),
        )
        .expect("browser_set_device receipt");

        assert!(text.contains("手机（390×844）"), "要报新档与像素尺寸：{text}");
        assert!(text.contains("深色"), "要报配色：{text}");
        assert!(
            text.contains("uid 全部作废") && text.contains("重新 browser_snapshot"),
            "换档必须提醒旧 uid 作废：{text}"
        );
        for internal in ["sessionId", "stream-1", "epoch"] {
            assert!(!text.contains(internal), "回执泄露流式内部字段 {internal}：{text}");
        }
    }

    #[test]
    fn browser_snapshot_receipt_should_spell_out_empty_and_truncated() {
        let empty = tool_receipt_text(
            "browser_snapshot",
            &serde_json::json!({
                "url": "https://example.com/",
                "title": "",
                "nodeCount": 0,
                "snapshotTruncated": false,
                "snapshot": "",
            }),
        )
        .expect("empty snapshot receipt");
        assert!(empty.contains("快照为空"), "空快照必须明说：{empty}");
        assert!(
            empty.contains("把空快照当成页面没有内容"),
            "空快照要给下一步判断：{empty}"
        );

        let truncated = tool_receipt_text(
            "browser_snapshot",
            &serde_json::json!({
                "url": "https://example.com/",
                "title": "Example Domain",
                "nodeCount": 420,
                "snapshotTruncated": true,
                "snapshot": "n1 link \"Learn more\"",
            }),
        )
        .expect("truncated snapshot receipt");
        assert!(truncated.contains("n1 link"), "快照正文要保留：{truncated}");
        assert!(truncated.contains("420 个节点"), "要报总节点数：{truncated}");
        assert!(truncated.contains("快照已截断"), "截断必须明说：{truncated}");
        assert!(
            truncated.contains("selector 或 uid"),
            "截断要给子树定位的纠偏：{truncated}"
        );
    }

    #[test]
    fn browser_network_receipt_should_explain_empty_truncation_and_binary_body() {
        let empty = tool_receipt_text(
            "browser_network",
            &serde_json::json!({"total": 0, "returned": 0, "entries": []}),
        )
        .expect("empty network receipt");
        assert!(
            empty.contains("没有匹配的网络请求"),
            "空网络列表必须明说：{empty}"
        );
        assert!(
            empty.contains("空列表不代表请求没发出去"),
            "空列表不能当成请求没发出：{empty}"
        );

        let truncated = tool_receipt_text(
            "browser_network",
            &serde_json::json!({
                "total": 120,
                "returned": 100,
                "entries": [{
                    "requestId": "r1",
                    "method": "GET",
                    "url": "https://example.com/",
                    "status": 500,
                    "statusText": "Internal Server Error",
                    "type": "document",
                    "mimeType": "text/html",
                    "networkFailed": false,
                    "httpFailed": true,
                }],
            }),
        )
        .expect("truncated network receipt");
        assert!(
            truncated.contains("共 120 条") && truncated.contains("最近 100 条"),
            "总量大于返回量必须说明只列了尾部：{truncated}"
        );
        assert!(
            truncated.contains("500") && truncated.contains("HTTP 失败"),
            "HTTP 失败要标出来：{truncated}"
        );

        let binary = tool_receipt_text(
            "browser_network",
            &serde_json::json!({
                "body": "AAAA",
                "responseTruncated": false,
                "base64Encoded": true,
            }),
        )
        .expect("binary body receipt");
        assert!(
            binary.contains("二进制内容") && binary.contains("base64"),
            "二进制响应体必须明说：{binary}"
        );
        assert!(
            !binary.contains("AAAA"),
            "二进制 base64 不许倒进正文：{binary}"
        );
    }

    #[test]
    fn browser_console_receipt_should_spell_out_empty_buffer() {
        let text = tool_receipt_text(
            "browser_console_logs",
            &serde_json::json!({"count": 0, "entries": []}),
        )
        .expect("empty console receipt");
        assert!(text.contains("控制台没有日志"), "空控制台必须明说：{text}");
        assert!(
            text.contains("不代表页面没问题"),
            "空控制台不能当成页面没问题：{text}"
        );
    }

    #[test]
    fn browser_operate_profile_receipt_should_render_hotspots_internal_and_degraded_source() {
        let long_name = "fn_".to_string() + &"a".repeat(160);
        let mut hotspots = vec![
            serde_json::json!({
                "functionName": long_name,
                "url": "http://localhost:5173/MainLayout.vue",
                "line": 142,
                "selfMs": 318.4,
                "selfPercent": 25.8
            }),
            serde_json::json!({
                "functionName": "(anonymous)",
                "url": "",
                "line": 0,
                "selfMs": 12.0,
                "selfPercent": 1.0
            }),
        ];
        for idx in 2..12 {
            hotspots.push(serde_json::json!({
                "functionName": format!("helper_{idx}"),
                "url": "http://localhost:5173/app.ts",
                "line": idx + 10,
                "selfMs": 5.0,
                "selfPercent": 0.5
            }));
        }

        let text = tool_receipt_text(
            "browser_operate",
            &serde_json::json!({
                "executedCount": 4,
                "elapsedMs": 1300,
                "steps": [
                    {"line": 1, "kind": "profile_start", "ok": true, "summary": "已启动 CPU 采样"},
                    {"line": 2, "kind": "click", "ok": true, "summary": "点击 button"},
                    {"line": 3, "kind": "profile_stop", "ok": true, "summary": "采样 1234ms、482 个样本、热点见 profile 字段"}
                ],
                "page": {"url": "http://localhost:5173/", "title": "Story", "device": "desktop"},
                "profile": {
                    "path": "E:/data/downloads/browser-profiles/profile-051234.cpuprofile",
                    "bytes": 184320,
                    "sampleCount": 482,
                    "durationMs": 1234,
                    "sampleIntervalMs": 2.56,
                    "functionCount": 25,
                    "source": "samples",
                    "hotspots": hotspots,
                    "internal": [
                        {"functionName": "(idle)", "url": "", "line": 0, "selfMs": 700.0, "selfPercent": 56.7},
                        {"functionName": "(program)", "url": "", "line": 0, "selfMs": 100.0, "selfPercent": 8.1}
                    ]
                }
            }),
        )
        .expect("browser_operate profile receipt");

        assert!(text.contains("profile-051234.cpuprofile"), "{text}");
        assert!(text.contains("184320 字节") && text.contains("482 个样本") && text.contains("1234ms"), "{text}");
        assert!(text.contains("需要下钻就读这份文件"), "{text}");
        assert!(text.contains("共 25 个业务函数，只列前 10 个"), "{text}");
        assert!(text.contains("分母是全部样本；余下 64.8% 落在 (idle)/(program) 等内部项"), "{text}");
        assert!(!text.contains("helper_10") && !text.contains("helper_11"), "超出 top 10 不许出现：{text}");
        assert!(!text.contains("hitCount"), "samples 模式不应出现降级告警：{text}");
        for line in text.lines().filter(|l| l.starts_with("- fn_") || l.starts_with("- (anonymous)") || l.starts_with("- helper_")) {
            assert!(
                line.chars().count() <= 120,
                "热点行超过 120 字符（{}）：{line}",
                line.chars().count()
            );
        }
        assert!(text.contains("L142 · self 318.4ms · 25.8%"), "{text}");
        assert!(text.contains("L? · self 12.0ms · 1.0%"), "{text}");

        let degraded = tool_receipt_text(
            "browser_operate",
            &serde_json::json!({
                "executedCount": 2,
                "elapsedMs": 200,
                "steps": [],
                "page": {"url": "http://localhost:5173/", "title": "Story", "device": "desktop"},
                "profile": {
                    "path": "E:/data/downloads/browser-profiles/profile-051235.cpuprofile",
                    "bytes": 1024,
                    "sampleCount": 10,
                    "durationMs": 50,
                    "sampleIntervalMs": 5.0,
                    "functionCount": 1,
                    "source": "hitCount",
                    "hotspots": [
                        {"functionName": "onClick", "url": "http://localhost:5173/a.js", "line": 9, "selfMs": 50.0, "selfPercent": 100.0}
                    ],
                    "internal": []
                }
            }),
        )
        .expect("hitCount receipt");
        assert!(degraded.contains("hitCount"), "hitCount 退化模式必须标明：{degraded}");
        assert!(!degraded.contains("只列前"), "未截断时不出现截断提示：{degraded}");
    }

    #[test]
    fn read_media_direct_image_result_forwards_image_part_not_base64_text() {
        let result = provider_tool_result_from_value(
            "read_media",
            serde_json::json!({
                "ok": true,
                "mediaType": "image",
                "path": "C:/tmp/a.png",
                "text": "已直接返回原图（未生成文字描述），请查看图片内容。",
                "imageMime": "image/png",
                "imageBase64": "AAAABBBB",
                "directImage": true
            }),
        );

        assert_eq!(result.output, "已直接返回原图（未生成文字描述），请查看图片内容。");
        assert!(!result.output.contains("AAAABBBB"));
        assert_eq!(result.parts.len(), 2);
        match &result.parts[1] {
            ProviderToolResultPart::Image { mime, data_base64, .. } => {
                assert_eq!(mime, "image/png");
                assert_eq!(data_base64, "AAAABBBB");
            }
            other => panic!("expected image part, got {other:?}"),
        }
    }

    #[test]
    fn operate_result_forwards_every_screenshot_part_not_base64_text() {
        let result = provider_tool_result_from_value(
            "operate",
            serde_json::json!({
                "ok": true,
                "executedCount": 3,
                "latestScreenshot": { "mode": "region", "width": 60, "height": 40, "bounds": { "x": 10, "y": 20, "width": 60, "height": 40 } },
                "screenshots": [
                    {
                        "type": "image",
                        "mimeType": "image/webp",
                        "data": "FIRST",
                        "width": 100,
                        "height": 80,
                        "line": 1,
                        "mode": "desktop",
                        "bounds": { "x": 0, "y": 0, "width": 100, "height": 80 }
                    },
                    {
                        "type": "image",
                        "mimeType": "image/webp",
                        "data": "SECOND",
                        "width": 60,
                        "height": 40,
                        "line": 3,
                        "mode": "region",
                        "bounds": { "x": 10, "y": 20, "width": 60, "height": 40 }
                    }
                ]
            }),
        );

        assert!(!result.output.contains("FIRST"));
        assert!(!result.output.contains("SECOND"));
        let images = result
            .parts
            .iter()
            .filter_map(|part| match part {
                ProviderToolResultPart::Image { data_base64, width, height, .. } => {
                    Some((data_base64.clone(), *width, *height))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            images,
            vec![
                ("FIRST".to_string(), 100, 80),
                ("SECOND".to_string(), 60, 40),
            ],
            "一次调用内的每张截图都应按执行顺序进入图片通道"
        );
    }

    #[test]
    fn read_media_described_result_keeps_no_image_part() {
        let result = provider_tool_result_from_value(
            "read_media",
            serde_json::json!({
                "ok": true,
                "mediaType": "audio",
                "text": "音频转写：你好",
                "cached": false
            }),
        );

        assert_eq!(result.output, "音频转写：你好");
        assert_eq!(result.parts.len(), 1);
    }

    #[test]
    fn read_pdf_image_mode_forwards_image_parts_not_base64_text() {
        let result = provider_tool_result_from_value(
            "read",
            serde_json::json!({
                "ok": true,
                "path": "C:/tmp/doc.pdf",
                "detectedType": "pdf",
                "readerKind": "pdf_image_direct",
                "truncated": false,
                "parts": [
                    {"type": "image", "mimeType": "image/webp", "data": "AAAABBBB", "pageIndex": 0, "pageNumber": 1, "width": 100, "height": 80},
                    {"type": "image", "mimeType": "image/webp", "data": "CCCCDDDD", "pageIndex": 1, "pageNumber": 2, "width": 120, "height": 90}
                ],
                "response": {"ok": true, "returnedPageCount": 2, "totalPages": 5}
            }),
        );

        // Text + 2 Image part
        assert_eq!(result.parts.len(), 3);
        // base64 不再出现在文本投影里
        assert!(!result.output.contains("AAAABBBB"));
        assert!(!result.output.contains("CCCCDDDD"));
        match &result.parts[1] {
            ProviderToolResultPart::Image { mime, data_base64, width, height } => {
                assert_eq!(mime, "image/webp");
                assert_eq!(data_base64, "AAAABBBB");
                assert_eq!(*width, 100);
                assert_eq!(*height, 80);
            }
            other => panic!("expected image part, got {other:?}"),
        }
        match &result.parts[2] {
            ProviderToolResultPart::Image { mime, data_base64, width, height } => {
                assert_eq!(mime, "image/webp");
                assert_eq!(data_base64, "CCCCDDDD");
                assert_eq!(*width, 120);
                assert_eq!(*height, 90);
            }
            other => panic!("expected image part, got {other:?}"),
        }
    }

    #[test]
    fn read_text_result_keeps_no_image_part() {
        let result = provider_tool_result_from_value(
            "read",
            serde_json::json!({
                "ok": true,
                "path": "C:/tmp/a.rs",
                "detectedType": "text",
                "content": "fn main() {}"
            }),
        );

        assert_eq!(result.output, "fn main() {}");
        assert_eq!(result.parts.len(), 1);
    }

    #[test]
    fn exec_background_result_should_flatten_fields_instead_of_dumping_json() {
        let value = serde_json::json!({
            "ok": true,
            "background": true,
            "backgroundId": "bg-shell-1",
            "id": "bg-shell-1",
            "status": "running",
            "command": "sleep 10",
            "description": "等待",
            "cwd": "C:/workspace",
            "mode": "background",
            "logPath": "C:/workspace/logs/bg-shell-1.log"
        });
        let result = provider_tool_result_from_value("exec", value);

        assert!(result.output.contains("backgroundId: bg-shell-1"));
        assert!(result.output.contains("logPath: C:/workspace/logs/bg-shell-1.log"));
        assert!(result.output.contains("status: running"));
        assert!(
            !result.output.contains("{\"ok\":true"),
            "后台态正文不得是返回值的 JSON 序列化体：{}",
            result.output
        );
    }

    #[test]
    fn exec_result_keeps_raw_output_and_external_metadata() {
        let result = provider_tool_result_from_value(
            "exec",
            serde_json::json!({
                "ok": true,
                "exitCode": 0,
                "stdout": "first\nsecond \"quoted\"",
                "stderr": "stderr",
                "aggregatedOutput": "first\nsecond \"quoted\"stderr",
                "durationMs": 420,
                "timedOut": false
            }),
        );
        assert_eq!(result.output, "first\nsecond \"quoted\"stderr");
        assert_eq!(result.metadata.exit_code, Some(0));
        assert_eq!(result.metadata.wall_time_ms, Some(420));
        assert!(!result.metadata.timed_out);
    }

    #[test]
    fn exec_blocked_result_includes_commitment_hint_for_ai() {
        let result = provider_tool_result_from_value(
            "exec",
            serde_json::json!({
                "ok": false,
                "approved": false,
                "blockedReason": "local_rule_blocked",
                "message": "命令包含 git reset，本地规则已直接拦截。它会改动仓库历史或工作区状态，不进入 AI 评估。 你正在执行高度危险的指令。请向用户确认是否真的要执行，并向用户说明危险性；得到用户明确许可后，重新调用 exec 并在 commitment 参数中填入承诺文案。",
                "commitmentHint": "用户已经充分理解本命令的危险性并且批准本次执行",
                "toolReview": { "kind": "local_rule", "allow": false },
                "command": "git reset --hard HEAD~1"
            }),
        );
        assert!(result.output.contains("本地规则已直接拦截"));
        assert!(result.output.contains("commitment"));
        assert!(
            result
                .output
                .contains("「用户已经充分理解本命令的危险性并且批准本次执行」"),
            "承诺文案必须带直角引号标出来，AI 才看得出这是要填进参数的原句：{}",
            result.output
        );
        assert!(
            !result.output.contains("追加"),
            "承诺文案按去掉标点后比对，回执不能暗示可以追加内容：{}",
            result.output
        );
        assert!(!result.output.contains("{\""));
    }

    #[test]
    fn remember_receipt_distinguishes_update_merge_create() {
        // 红豆定稿：只说结果，不讲内部。update 说旧X回收、新Y生成。
        let update = provider_tool_result_from_value(
            "remember",
            serde_json::json!({
                "action": "update",
                "saved": true,
                "id": "7097",
                "totalMemories": 10,
                "deletedSourceIds": ["7096"]
            }),
        );
        assert_eq!(update.output, "7096 recycled, new 7097");

        // update 原地保留（判断句没变，未删除）：id 不变，直说 unchanged。
        let update_retained = provider_tool_result_from_value(
            "remember",
            serde_json::json!({
                "action": "update",
                "saved": true,
                "id": "7098",
                "totalMemories": 10
            }),
        );
        assert_eq!(update_retained.output, "7098 unchanged");

        // merge 列出被合并的旧 id，顺序即传入顺序。
        let merge = provider_tool_result_from_value(
            "remember",
            serde_json::json!({
                "action": "merge",
                "saved": true,
                "id": "7098",
                "totalMemories": 10,
                "deletedSourceIds": ["2", "1"]
            }),
        );
        assert_eq!(merge.output, "2 & 1 recycled, new 7098");

        let create = provider_tool_result_from_value(
            "remember",
            serde_json::json!({
                "action": "create",
                "saved": true,
                "id": "7099",
                "totalMemories": 10
            }),
        );
        assert_eq!(create.output, "remembered 7099");
    }

    /// reload 回执：errors 为空就是成功，ok 缺失也不能当失败。
    /// 曾经写成「ok 取不到就 false」，于是出现「failed 但一条 error 都没有」的自相矛盾输出，
    /// 模型连着两轮据此判断脚本没跑。
    #[test]
    fn automation_reload_receipt_should_not_invent_failure() {
        let with_ok = |ok: Option<bool>, errors: Vec<&str>| {
            let mut map = serde_json::Map::new();
            if let Some(ok) = ok {
                map.insert("ok".to_string(), serde_json::Value::Bool(ok));
            }
            map.insert(
                "tasks".to_string(),
                serde_json::json!([{
                    "id": "scan", "command": "python scan.py",
                    "intervalSeconds": 1800, "state": "running"
                }]),
            );
            map.insert("errors".to_string(), serde_json::json!(errors));
            serde_json::Value::Object(map)
        };

        let ok_true = provider_tool_output_from_value("automation", &with_ok(Some(true), vec![]));
        assert!(ok_true.contains("reloaded"), "errors 为空就是成功：{ok_true}");
        assert!(ok_true.contains("scan"), "要列出任务：{ok_true}");

        let ok_missing = provider_tool_output_from_value("automation", &with_ok(None, vec![]));
        assert!(
            ok_missing.contains("reloaded"),
            "ok 缺失且 errors 为空，不能判失败：{ok_missing}"
        );

        let failed_without_detail =
            provider_tool_output_from_value("automation", &with_ok(Some(false), vec![]));
        assert!(
            failed_without_detail.contains("no error detail"),
            "要说明回执里没有错误详情，而不是只丢一句 failed：{failed_without_detail}"
        );

        let failed_with_detail = provider_tool_output_from_value(
            "automation",
            &with_ok(Some(false), vec!["第 3 行第 5 列：expected value"]),
        );
        assert!(
            failed_with_detail.contains("1 error(s)"),
            "失败要带错误条数：{failed_with_detail}"
        );
        assert!(
            failed_with_detail.contains("第 3 行"),
            "要把错误原文摆出来：{failed_with_detail}"
        );
    }

    /// get 回执要带出每条任务的最近一次执行：跑没跑、成没成，不该让模型去翻日志或猜状态文件。
    #[test]
    fn automation_get_receipt_should_carry_last_run() {
        let receipt = serde_json::json!({
            "automationDir": "C:/tmp/automations",
            "token": "secret-token",
            "endpoint": "http://127.0.0.1:1/activation",
            "guide": "automationDir: C:/tmp/automations",
            "tasks": [{
                "id": "scan",
                "command": "python scan.py",
                "intervalSeconds": 1800,
                "running": true,
                "lastRun": { "exitCode": 1, "durationMs": 1142, "finishedAtMs": 1 }
            }]
        });
        let text = provider_tool_output_from_value("automation", &receipt);
        assert!(text.contains("last run"), "要带出最近一次执行：{text}");
        assert!(text.contains("exit 1"), "要带出退出码：{text}");
        assert!(text.contains("1142ms"), "要带出耗时：{text}");
        assert!(text.contains("secret-token"), "令牌要原样跟到模型眼前：{text}");
    }

    /// 近期段在前、其他已配置模型在后：两段的位置关系不能反，无记录条目只写「无记录」，
    /// 不能顺带编一个成功率出来；末尾的 share 寻址提示保持原样。
    #[test]
    fn team_model_receipt_should_put_recent_before_others() {
        let value = serde_json::json!({
            "window": "24h",
            "models": [{
                "providerShortId": 11,
                "providerName": "某某供应商",
                "modelName": "recent-model",
                "modelShortId": 7,
                "successRate": 1.0,
                "requests": 2,
                "pushable": true,
            }],
            "others": [
                {
                    "providerShortId": 11,
                    "providerName": "某某供应商",
                    "modelName": "other-one",
                    "modelShortId": 8,
                    "successRate": null,
                    "requests": 0,
                    "tokens": 0,
                    "pushable": true,
                },
                {
                    "providerShortId": 12,
                    "providerName": "另一家",
                    "modelName": "other-two",
                    "modelShortId": 9,
                    "successRate": null,
                    "requests": 0,
                    "tokens": 0,
                    "pushable": false,
                    "unpushableReason": "供应商没有可用的密钥",
                },
            ],
            "excluded": [],
        });
        let text = provider_tool_output_from_value("team_model", &value);

        let recent_at = text.find("recent-model").expect("近期条目要在回执里");
        let other_one_at = text.find("other-one").expect("其余条目要在回执里");
        let other_two_at = text.find("other-two").expect("其余条目要在回执里");
        assert!(
            recent_at < other_one_at && other_one_at < other_two_at,
            "近期条目必须排在其他已配置模型前面：{text}"
        );
        assert!(
            text.contains("其他已配置模型 2 个（近期无请求记录）"),
            "其他段要有自己的标题：{text}"
        );
        assert_eq!(
            text.matches("成功率").count(),
            1,
            "只有近期条目带成功率，无记录条目不许编数字：{text}"
        );
        assert!(
            text.contains("不可推（供应商没有可用的密钥）"),
            "不可推原因要原样带出：{text}"
        );
        assert!(
            text.contains("provider=\"#短ID\""),
            "末尾 share 寻址提示要保留原样：{text}"
        );
    }

    /// 近期两窗都没有记录、只剩未停用的已配置模型时：首句改成「以下是全部未停用的已配置模型」，
    /// 不能再输出「当前没有可用模型记录」把明明存在的模型说没了。
    #[test]
    fn team_model_receipt_should_list_all_configured_when_no_recent_records() {
        let value = serde_json::json!({
            "window": "empty",
            "models": [],
            "others": [
                {
                    "providerShortId": 11,
                    "providerName": "某某供应商",
                    "modelName": "model-a",
                    "modelShortId": 7,
                    "successRate": null,
                    "requests": 0,
                    "tokens": 0,
                    "pushable": true,
                },
                {
                    "providerShortId": 11,
                    "providerName": "某某供应商",
                    "modelName": "model-b",
                    "modelShortId": 8,
                    "successRate": null,
                    "requests": 0,
                    "tokens": 0,
                    "pushable": true,
                },
            ],
            "excluded": [],
        });
        let text = provider_tool_output_from_value("team_model", &value);

        assert!(
            text.contains("近期没有请求记录，以下是全部未停用的已配置模型 2 个（已停用的供应商与模型不列出）"),
            "首句要带未停用限定，不能让停用条目缺席看起来像被删了：{text}"
        );
        assert!(
            !text.contains("以下是全部已配置模型"),
            "不带限定的「全部已配置模型」说法不许再出现：{text}"
        );
        assert!(text.contains("model-a"), "回执里要读得到 model-a：{text}");
        assert!(text.contains("model-b"), "回执里要读得到 model-b：{text}");
        assert!(
            !text.contains("当前没有可用模型记录"),
            "还有已配置模型时不许说没有可用模型：{text}"
        );
    }

    /// 推模型的回执必须把档位端给模型：list 每条带可选思考等级，share 回执报实际落的档位。
    #[test]
    fn team_model_receipt_should_show_reasoning_effort() {
        let value = serde_json::json!({
            "window": "24h",
            "models": [{
                "providerShortId": 11,
                "providerName": "某某供应商",
                "modelName": "effort-model",
                "modelShortId": 7,
                "successRate": 1.0,
                "requests": 1,
                "pushable": true,
                "reasoningEfforts": ["none", "low", "medium", "high", "xhigh", "max"],
                "defaultReasoningEffort": "medium",
            }],
            "others": [],
            "excluded": [],
        });
        let text = provider_tool_output_from_value("team_model", &value);
        assert!(
            text.contains("思考等级：none / low / medium / high / xhigh / max（默认 medium）"),
            "list 回执必须把可选思考等级给到模型：{text}"
        );
        assert!(
            text.contains("reasoning_effort"),
            "list 回执要说明用哪个参数指定档位：{text}"
        );
        let shared = provider_tool_output_from_value(
            "team_model",
            &serde_json::json!({
                "ok": true,
                "displayName": "李工",
                "modelName": "某某供应商/effort-model",
                "reasoningEffort": "high",
                "effectiveTiming": "next_dispatch",
            }),
        );
        assert!(
            shared.contains("（思考等级 high）"),
            "share 回执要报实际落的档位：{shared}"
        );
    }
}
