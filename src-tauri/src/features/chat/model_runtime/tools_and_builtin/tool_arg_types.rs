#[derive(Debug, Clone, Deserialize, Serialize)]
struct FetchToolArgs {
    url: String,
    #[serde(default)]
    max_length: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct WebSearchToolArgs {
    query: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct MemorySaveToolArgs {
    action: String,
    #[serde(default, rename = "sourceMemoryIds")]
    source_memory_ids: Vec<String>,
    memory: MemorySaveToolMemoryArgs,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct MemorySaveToolMemoryArgs {
    #[serde(rename = "memoryType")]
    memory_type: String,
    judgment: String,
    #[serde(default)]
    reasoning: Option<String>,
    tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct RecallToolArgs {
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    time: Option<String>,
    #[serde(default)]
    offset: Option<usize>,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct BackgroundToolArgs {
    action: String,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct TerminalExecToolArgs {
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
    #[serde(default)]
    commitment: Option<String>,
}

/// 起服务登记的单个地址；`label` 是给用户看的用途标签（如「前端」「接口」），缺省为空串。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ServerUrlToolArg {
    url: String,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ServerToolArgs {
    command: String,
    description: String,
    urls: Vec<ServerUrlToolArg>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ConfigToolArgs {
    command: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AutomationToolArgs {
    /// `get` = 拿目录、令牌、端点与当前清单；`reload` = 重读清单并起停。
    command: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ReadMediaToolArgs {
    #[serde(alias = "absolute_path", alias = "absolutePath")]
    path: String,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct ContactSendFilesToolArgs {
    file_paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
struct GetSessionToolArgs {
    #[serde(default)]
    keyword: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct InformSessionToolArgs {
    session_id: String,
    content: String,
}

/// 讨论会话向主会话提交讨论结论。目标会话固定为讨论会话的父会话，不接受任意投递。
#[derive(Debug, Clone, Deserialize, Serialize)]
struct SubmitDiscussionToolArgs {
    /// 讨论结论正文，必填：结论句打头，后面是依据与未验证项。
    conclusion: String,
    /// 这次讨论实际围绕的议题编号，只填有把握的；没有关联议题就留空，不编造编号。
    #[serde(default)]
    issue_numbers: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct TeamInfoToolArgs {
    /// active = 当前在队的队员；history = 含已请离的历史名册。
    #[serde(default)]
    scope: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct TeamCandidatesToolArgs {}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct TeamRecruitToolArgs {
    /// 队员的人格：填人格名，也兼容智能体 id。同一智能体可招多名，编号是全队编号
    /// （招进来的第一个就是 `#1`），系统分配，不用自己写。
    role: String,
    #[serde(default)]
    duty: Option<String>,
    /// 可选：role 精确命中时不许填（不会覆盖已有智能体）；不精确命中时会先报相近候选，
    /// 只有连相近候选都没有、确实要一个全新人格时才填，内容是新人格的系统提示词。
    #[serde(default)]
    persona: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum TeamSendContext {
    /// 保留上下文：只投递，目标会话继承此前对话。
    Keep,
    /// 全新上下文：投递的同时在目标会话插入压缩分界，目标不继承此前对话。
    /// 带 `plan_path` 时摘要里写明计划文件；不带时只是清空上下文，把这封信当任务说明。
    Fresh,
}

impl Default for TeamSendContext {
    fn default() -> Self {
        Self::Keep
    }
}

impl TeamSendContext {
    fn as_str(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Fresh => "fresh",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct TeamSendToolArgs {
    /// 队员的显示名（如 `worker #2`），也兼容人格名或 id。
    role: String,
    /// 邮件标题，必填。它就是正文第一行（`# 标题`），同时单列进 meta 供 `team_read` 回报。
    title: String,
    content: String,
    /// 这封信对应的议题编号。有看板的会话里必须挂议题；没有看板（远程私聊）填 0。
    issue: u32,
    /// 可选。用 team_info 给出的 conversationId 精确定位；同一智能体有多名在队队员时用它最稳。
    #[serde(default)]
    conversation_id: Option<String>,
    /// 发送上下文：keep = 保留目标会话上下文；fresh = 在目标会话插入压缩分界，从全新上下文开始。
    #[serde(default)]
    context: TeamSendContext,
    /// 可选。只在 `context=fresh` 时允许出现：计划 Markdown 文件路径
    /// （相对目标会话工作区或绝对路径），不读正文。不传就是单纯清空上下文。
    #[serde(default)]
    plan_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct TeamDismissMemberToolArgs {
    /// 队员的显示名（如 `worker #2`），也兼容人格名或 id。
    #[serde(default, rename = "displayName", alias = "role", alias = "display_name")]
    display_name: String,
    /// 可选。用 team_info 给出的 conversationId 精确定位。
    #[serde(default)]
    conversation_id: Option<String>,
}

/// 队员这封信的性质：干完了的汇报，还是卡住了的提问。队长侧只对汇报催议题更新。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum TeamReportIntent {
    /// 汇报：活干完了，或已有阶段结论。
    Report,
    /// 提问：被卡住了，需要队长定夺。
    Question,
}

impl Default for TeamReportIntent {
    fn default() -> Self {
        Self::Report
    }
}

impl TeamReportIntent {
    fn as_str(self) -> &'static str {
        match self {
            Self::Report => "report",
            Self::Question => "question",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct TeamReportToolArgs {
    /// 邮件标题，必填。它就是正文第一行（`# 标题`），同时单列进 meta 供 `team_read` 回报。
    title: String,
    content: String,
    /// 可选。report = 汇报（默认，活干完了或已有阶段结论）；question = 提问
    /// （被卡住了、需要队长定夺）。不传按 report 处理，老调用行为不变。
    #[serde(default)]
    intent: TeamReportIntent,
}

/// 队长查队员最近的发言。`role` 与 `conversation_id` 二选一。
#[derive(Debug, Clone, Deserialize, Serialize)]
struct TeamReadToolArgs {
    /// 队员的显示名（如 `worker #2`），也兼容人格名或 id。
    #[serde(default)]
    role: Option<String>,
    /// 可选。用 team_info 给出的 conversationId 精确定位；同一智能体有多名在队队员时用它最稳。
    #[serde(default)]
    conversation_id: Option<String>,
    /// 想读几条有正文的消息，默认 1，上限 10；超上限按上限返回并说明。
    #[serde(default)]
    limit: Option<usize>,
}

/// 队长推模型：查推荐列表 / 把某个模型推给指定队员。
#[derive(Debug, Clone, Deserialize, Serialize)]
struct TeamModelToolArgs {
    /// `list` 查推荐列表，`share` 推给队员。
    action: String,
    /// `share` 必填：队员的显示名（如 `worker #2`），也兼容人格名或 id。
    #[serde(default)]
    role: Option<String>,
    /// `share` 可选：模型在 `api_config` 域里的短 ID（数字，或数字字符串）。
    /// 留空就是推队长自己此刻在用的那个模型。
    #[serde(default, deserialize_with = "deserialize_optional_short_id")]
    model_short_id: Option<u64>,
    /// `share` 可选：与 `model` 一起按名字寻址——界面上看到的供应商名（或 `#N` / `N` 短 ID 写法），
    /// 与 `model_short_id` 同给时以短 ID 为准。
    #[serde(default)]
    provider: Option<String>,
    /// `share` 可选：要推的模型名（界面上那串字，如 `deepseek-v4.1-flash`），必须与 `provider` 同给；
    /// 前后空格忽略，大小写不敏感。
    #[serde(default)]
    model: Option<String>,
    /// `share` 可选：用 team_info 给出的 conversationId 精确定位；同一智能体有多名在队队员时用它最稳。
    #[serde(default)]
    conversation_id: Option<String>,
    /// `share` 可选：思考等级（前后空格忽略、大小写不敏感）。
    /// 用户没要求思考等级时不要传：指定了要推的模型却没给档位时落 `medium`；省略模型（推队长当前生效模型）
    /// 且没给档位时保持队长此刻的档位。给了非法档位一律报错，不静默降档。
    #[serde(default)]
    reasoning_effort: Option<String>,
}

/// 短 ID 的宽容反序列化：模型可能给数字，也可能给数字字符串，也可能给空串。
/// 空串与 null 都当「没给」，非数字一律报错——静默吞掉会让「推了自己」和「推错了」分不清。
fn deserialize_optional_short_id<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize as _;
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("model_short_id 必须是非负整数")),
        Some(serde_json::Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            trimmed
                .parse::<u64>()
                .map(Some)
                .map_err(|_| serde::de::Error::custom("model_short_id 必须是数字"))
        }
        Some(_) => Err(serde::de::Error::custom(
            "model_short_id 必须是数字或数字字符串",
        )),
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DelegateToolArgs {
    #[serde(default)]
    mode: Option<String>,
    /// 目标人格（id 或名称）。模型入口必填：只能是子智能体，外部智能体不能作为委托目标。
    ///
    /// 内部入口（深度回忆、代码审查）不经模型选择，留空并由调用方用 override 指定目标。
    #[serde(rename = "targetAgent", default)]
    target_agent: Option<String>,
    /// 强制指定模型：与 `team_model` 同一套寻址——`供应商名/模型名` 或 `#供应商短ID/模型名`，
    /// 也接受裸模型名（唯一命中时）。内部入口与用户侧仍可直接传 `apiConfigId` 精确匹配。
    /// 传了就置顶覆盖目标模型。
    #[serde(default)]
    model: Option<String>,
    /// 思考等级，只在同时指定了 `model` 时有意义：精确匹配该模型的档位，不传落 `medium`，
    /// 非法档位报错并列出可用档位，不静默降档。
    #[serde(default)]
    reasoning_effort: Option<String>,
    /// 交给子智能体完成的全部内容：要做什么、为什么、已知事实、交付要求与范围边界。
    /// 它看不到这个会话的对话，这里没写的它不知道。
    prompt: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DeepRecallToolArgs {
    query: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DeepRecallSearchToolArgs {
    query: String,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DeepRecallContextToolArgs {
    conversation_index: usize,
    start_index: usize,
    end_index: usize,
}

fn delegate_arg_new_or_legacy(new_value: &Option<String>, legacy_value: &Option<String>) -> String {
    new_value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            legacy_value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
        .unwrap_or_default()
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DelegateMode {
    Background,
    Wait,
}

fn parse_delegate_mode(raw: Option<&str>) -> Result<DelegateMode, String> {
    // 缺省走后台：除非明确要求串行、顺序执行，或必须拿到结果才能往下走，否则一律 background；
    // 拿不准也用 background。与 schema 里声明的 default 必须一致。
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(DelegateMode::Background),
        Some("background") => Ok(DelegateMode::Background),
        Some("wait") => Ok(DelegateMode::Wait),
        Some(other) => Err(format!(
            "delegate.mode 必须是 `wait` 或 `background`，当前收到：{other}"
        )),
    }
}

#[cfg(test)]
mod tool_arg_types_tests {
    use super::*;

    #[test]
    fn parse_delegate_mode_should_default_to_background() {
        assert_eq!(
            parse_delegate_mode(None).expect("default mode"),
            DelegateMode::Background
        );
        assert_eq!(
            parse_delegate_mode(Some("")).expect("empty mode"),
            DelegateMode::Background
        );
    }

    #[test]
    fn parse_delegate_mode_should_reject_legacy_values() {
        assert!(parse_delegate_mode(Some("sync")).is_err());
        assert!(parse_delegate_mode(Some("async")).is_err());
    }
}

fn debug_text_snippet(text: &str, max_chars: usize) -> String {
    let compact = text.trim().replace('\r', "").replace('\n', "\\n");
    if compact.chars().count() <= max_chars {
        compact
    } else {
        let head = compact.chars().take(max_chars).collect::<String>();
        format!("{head}...")
    }
}

fn debug_exec_result_summary(value: &Value) -> String {
    let Some(obj) = value.as_object() else {
        return debug_value_snippet(value, 320);
    };
    let ok = obj.get("ok").and_then(Value::as_bool).unwrap_or(false);
    let approved = obj.get("approved").and_then(Value::as_bool);
    let timed_out = obj.get("timedOut").and_then(Value::as_bool).unwrap_or(false);
    let exit_code = obj.get("exitCode").and_then(Value::as_i64).unwrap_or(-1);
    let duration_ms = obj.get("durationMs").and_then(Value::as_u64).unwrap_or(0);
    let blocked_reason = obj
        .get("blockedReason")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let command = obj.get("command").and_then(Value::as_str).unwrap_or_default();
    let stdout = obj.get("stdout").and_then(Value::as_str).unwrap_or_default();
    let stderr = obj.get("stderr").and_then(Value::as_str).unwrap_or_default();
    format!(
        "ok={}, approved={}, timedOut={}, exitCode={}, durationMs={}, blockedReason={}, command={}, stdout={}, stderr={}",
        ok,
        approved
            .map(|v| v.to_string())
            .unwrap_or_else(|| "n/a".to_string()),
        timed_out,
        exit_code,
        duration_ms,
        if blocked_reason.is_empty() { "none" } else { blocked_reason },
        debug_text_snippet(command, 160),
        debug_text_snippet(stdout, 220),
        debug_text_snippet(stderr, 220),
    )
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct TimerToolArgs {
    action: String,
    #[serde(default)]
    timer_id: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    conversation_id: Option<String>,
    #[serde(default)]
    dispatch_mode: Option<TimerDispatchMode>,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    run_at: Option<String>,
    #[serde(default)]
    cron: Option<String>,
    #[serde(default)]
    end_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PlanToolArgs {
    action: String,
    path: String,
}
