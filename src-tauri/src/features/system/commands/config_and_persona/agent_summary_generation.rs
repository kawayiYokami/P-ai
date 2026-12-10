/// 智能体摘要自动重生成：保存人格时若系统提示词真的变了，异步让快速模型用一句话
/// 概括这个智能体擅长什么，写回 `summary`。
///
/// 节流时间与「最后一次生效」序号都只记在进程内存：不进配置结构、不落盘、不改前端类型。
/// 应用重启后这些记录清空，代价只是重启后的第一次提示词修改会重新生成一次摘要。
const AGENT_SUMMARY_THROTTLE: std::time::Duration =
    std::time::Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
struct AgentSummaryGenerationState {
    /// 每个智能体最近一次「成功写回摘要」的时间，用于 24 小时滚动节流。
    last_generated_at: std::collections::HashMap<String, std::time::Instant>,
    /// 每个智能体最近一次保存的序号；生成结果回来时序号已变就丢弃。
    latest_token: std::collections::HashMap<String, u64>,
    next_token: u64,
}

fn agent_summary_generation_state(
) -> &'static std::sync::Mutex<AgentSummaryGenerationState> {
    static STATE: std::sync::OnceLock<
        std::sync::Mutex<AgentSummaryGenerationState>,
    > = std::sync::OnceLock::new();
    STATE.get_or_init(|| {
        std::sync::Mutex::new(AgentSummaryGenerationState::default())
    })
}

fn agent_summary_generation_next_token(agent_id: &str) -> Option<u64> {
    let mut state = agent_summary_generation_state().lock().ok()?;
    state.next_token = state.next_token.wrapping_add(1);
    let token = state.next_token;
    state.latest_token.insert(agent_id.to_string(), token);
    Some(token)
}

fn agent_summary_generation_token_is_current(agent_id: &str, token: u64) -> bool {
    agent_summary_generation_state()
        .lock()
        .map(|state| state.latest_token.get(agent_id).copied() == Some(token))
        .unwrap_or(false)
}

fn agent_summary_generation_recently_generated(agent_id: &str) -> bool {
    agent_summary_generation_state()
        .lock()
        .ok()
        .and_then(|state| state.last_generated_at.get(agent_id).copied())
        .is_some_and(|at| at.elapsed() < AGENT_SUMMARY_THROTTLE)
}

fn agent_summary_generation_record_success(agent_id: &str) {
    if let Ok(mut state) = agent_summary_generation_state().lock() {
        state
            .last_generated_at
            .insert(agent_id.to_string(), std::time::Instant::now());
    }
}

/// 落盘后实际生效的提示词与保存前不同（或该智能体是本次新增）才生成摘要。
///
/// 内置子智能体的提示词在读写两侧都被锁成出厂值，生效提示词不会变，自然不会触发；
/// 内置用户 / 系统人格与外部智能体没有「按提示词工作」的摘要需求，直接排除。
fn agent_summary_generation_targets(
    effective_agents: &[AgentProfile],
    previous_agents: &[AgentProfile],
) -> Vec<(String, String)> {
    let previous_by_id = previous_agents
        .iter()
        .map(|agent| (agent.id.trim(), agent))
        .collect::<std::collections::HashMap<_, _>>();
    effective_agents
        .iter()
        .filter(|agent| !agent.is_built_in_user && !agent.is_built_in_system)
        .filter(|agent| agent.id != USER_PERSONA_ID && agent.id != SYSTEM_PERSONA_ID)
        .filter(|agent| agent.external.is_none())
        .filter(|agent| !agent.system_prompt.trim().is_empty())
        .filter(|agent| {
            previous_by_id
                .get(agent.id.trim())
                .map(|previous| previous.system_prompt != agent.system_prompt)
                .unwrap_or(true)
        })
        .map(|agent| (agent.id.trim().to_string(), agent.system_prompt.clone()))
        .collect()
}

fn build_agent_summary_prompt(system_prompt: &str) -> String {
    format!(
        "你是智能体职责提炼器。根据下面的系统提示词，用一句中文说明这个智能体擅长什么工作。\
只输出 JSON，不要解释，不要 Markdown：{{\"summary\":\"一句话\"}}。\
summary 不要以「这个智能体擅长」开头，不要加引号，不要句末标点，尽量 30 字以内。\n\n系统提示词：\n{}",
        system_prompt.trim()
    )
}

/// 只保留第一句，去掉包裹引号、常见前缀与句末标点。
fn clean_agent_summary_text(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let first_sentence = raw
        .find(|ch| matches!(ch, '。' | '！' | '？' | '!' | '?' | '\n'))
        .map(|index| &raw[..index])
        .unwrap_or(raw);
    let mut text = first_sentence.trim().trim_matches(|ch: char| {
        matches!(
            ch,
            '"' | '\'' | '“' | '”' | '‘' | '’' | '「' | '」' | '『' | '』'
        )
    });
    for prefix in [
        "这个智能体擅长",
        "该智能体擅长",
        "这个智能体主要负责",
        "该智能体主要负责",
        "这个智能体",
        "该智能体",
        "它擅长",
        "This agent specializes in ",
        "This agent is good at ",
        "This agent focuses on ",
        "The agent specializes in ",
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest;
            break;
        }
    }
    let text = text
        .trim_start_matches(|ch: char| {
            matches!(ch, '：' | ':' | '，' | ',' | '、' | '；' | ';' | ' ')
        })
        .trim_end_matches(|ch: char| {
            matches!(ch, '：' | ':' | '，' | ',' | '、' | '；' | ';' | ' ')
        });
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn parse_agent_summary_value(value: &Value) -> Option<String> {
    value
        .get("summary")
        .and_then(Value::as_str)
        .and_then(clean_agent_summary_text)
}

fn schedule_agent_summary_generation(
    state: &AppState,
    agent_id: String,
    system_prompt: String,
) {
    let Some(token) = agent_summary_generation_next_token(&agent_id) else {
        runtime_log_warn(format!(
            "[聊天] 失败 任务=安排智能体摘要生成 原因=内存态锁损坏 agent={agent_id}"
        ));
        return;
    };
    #[cfg(test)]
    {
        let _ = state;
        agent_summary_generation_test_record(&agent_id, &system_prompt, token);
    }
    #[cfg(not(test))]
    {
        let state = state.clone();
        tauri::async_runtime::spawn(async move {
            run_agent_summary_generation(&state, &agent_id, &system_prompt, token).await;
        });
    }
}

async fn run_agent_summary_generation(
    state: &AppState,
    agent_id: &str,
    system_prompt: &str,
    token: u64,
) {
    let started_at = std::time::Instant::now();
    if let Err(err) =
        run_agent_summary_generation_inner(state, agent_id, system_prompt, token).await
    {
        runtime_log_warn(format!(
            "[聊天] 失败 任务=自动生成智能体摘要 agent={} 耗时={} 错误={}",
            agent_id,
            started_at.elapsed().as_millis(),
            err
        ));
    }
}

async fn run_agent_summary_generation_inner(
    state: &AppState,
    agent_id: &str,
    system_prompt: &str,
    token: u64,
) -> Result<(), String> {
    // 更新的保存已经排了新任务：旧请求即使回来也不许落库。
    if !agent_summary_generation_token_is_current(agent_id, token) {
        return Ok(());
    }
    if agent_summary_generation_recently_generated(agent_id) {
        runtime_log_info(format!(
            "[聊天] 跳过 任务=自动生成智能体摘要 原因=24小时内已生成 agent={agent_id}"
        ));
        return Ok(());
    }
    // 未配置快速模型＝禁用快速请求：静默跳过，不打 warn、不记生成时间。
    if !agent_summary_generation_quick_model_available(state)? {
        runtime_log_info(format!(
            "[聊天] 跳过 任务=自动生成智能体摘要 原因=未配置快速模型 agent={agent_id}"
        ));
        return Ok(());
    }
    let started_at = std::time::Instant::now();
    let summary = request_agent_summary(state, system_prompt).await?;
    let changed =
        persist_agent_summary_if_current(state, agent_id, system_prompt, token, &summary)?;
    if changed {
        // 广播放在释放人格锁之后（persist 内部已释放）。
        broadcast_sidebar_persona_changed();
        broadcast_personas_updated(state, "agent_summary");
        runtime_log_info(format!(
            "[聊天] 完成 任务=自动生成智能体摘要 agent={agent_id} 耗时={} 摘要={summary}",
            started_at.elapsed().as_millis()
        ));
    } else {
        runtime_log_info(format!(
            "[聊天] 跳过 任务=自动生成智能体摘要 原因=结果已过期或摘要未变化 agent={agent_id}"
        ));
    }
    Ok(())
}

fn agent_summary_generation_quick_model_available(state: &AppState) -> Result<bool, String> {
    #[cfg(test)]
    if agent_summary_generation_test_has_response() {
        return Ok(true);
    }
    Ok(current_tool_review_api_config_id(state)?.is_some())
}

async fn request_agent_summary(
    state: &AppState,
    system_prompt: &str,
) -> Result<String, String> {
    #[cfg(test)]
    if let Some(result) = agent_summary_generation_test_take_response() {
        agent_summary_generation_test_count_request();
        return result.and_then(|raw| {
            let value = serde_json::json!({ "summary": raw });
            parse_agent_summary_value(&value)
                .ok_or_else(|| "快速模型未返回有效摘要".to_string())
        });
    }
    let prompt = build_agent_summary_prompt(system_prompt);
    // 与自动标题同一套快速模型链路：同一个 JSON 通道、同一份「未配置即禁用」语义。
    let output = invoke_quick_model_json_result(
        state,
        "Agent summary",
        &prompt,
        Some(20),
        &["summary"],
        &[],
    )
    .await
    .map_err(|err| err.message)?;
    parse_agent_summary_value(&output.value)
        .ok_or_else(|| "快速模型未返回有效摘要".to_string())
}

/// 只有序号仍是当前、提示词仍是这次生成时的内容，才允许把摘要写回。
///
/// 写回在人格锁内完成，避免与同时进行的保存互相覆盖；成功写回后才记节流时间，
/// 失败路径既不写摘要也不记时间，下次保存还能再试。
fn persist_agent_summary_if_current(
    state: &AppState,
    agent_id: &str,
    expected_system_prompt: &str,
    token: u64,
    summary: &str,
) -> Result<bool, String> {
    let _agents_guard = lock_agents_mutation()?;
    if !agent_summary_generation_token_is_current(agent_id, token) {
        return Ok(false);
    }
    let mut agents = state_read_agents_cached(state)?;
    let Some(agent) = agents
        .iter_mut()
        .find(|agent| agent.id.trim() == agent_id)
    else {
        return Ok(false);
    };
    if agent.system_prompt != expected_system_prompt {
        return Ok(false);
    }
    if agent.summary == summary {
        agent_summary_generation_record_success(agent_id);
        return Ok(false);
    }
    agent.summary = summary.to_string();
    state_write_agents_cached(state, &agents)?;
    agent_summary_generation_record_success(agent_id);
    Ok(true)
}

/// 测试探针：记录本次测试进程内被安排生成的 (agent id, 提示词, 序号)。
#[cfg(test)]
fn agent_summary_generation_test_scheduled(
) -> &'static std::sync::Mutex<Vec<(String, String, u64)>> {
    static QUEUED: std::sync::OnceLock<
        std::sync::Mutex<Vec<(String, String, u64)>>,
    > = std::sync::OnceLock::new();
    QUEUED.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

#[cfg(test)]
fn agent_summary_generation_test_record(agent_id: &str, system_prompt: &str, token: u64) {
    if let Ok(mut queued) = agent_summary_generation_test_scheduled().lock() {
        queued.push((agent_id.to_string(), system_prompt.to_string(), token));
    }
}

#[cfg(test)]
thread_local! {
    static AGENT_SUMMARY_GENERATION_TEST_RESPONSE: std::cell::RefCell<Option<Result<String, String>>> =
        const { std::cell::RefCell::new(None) };
    static AGENT_SUMMARY_GENERATION_TEST_REQUEST_COUNT: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn agent_summary_generation_test_set_response(result: Result<String, String>) {
    AGENT_SUMMARY_GENERATION_TEST_RESPONSE.with(|slot| {
        *slot.borrow_mut() = Some(result);
    });
}

#[cfg(test)]
fn agent_summary_generation_test_has_response() -> bool {
    AGENT_SUMMARY_GENERATION_TEST_RESPONSE.with(|slot| slot.borrow().is_some())
}

#[cfg(test)]
fn agent_summary_generation_test_clear_response() {
    AGENT_SUMMARY_GENERATION_TEST_RESPONSE.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

#[cfg(test)]
fn agent_summary_generation_test_take_response() -> Option<Result<String, String>> {
    AGENT_SUMMARY_GENERATION_TEST_RESPONSE.with(|slot| slot.borrow_mut().take())
}

#[cfg(test)]
fn agent_summary_generation_test_count_request() {
    AGENT_SUMMARY_GENERATION_TEST_REQUEST_COUNT.with(|count| count.set(count.get() + 1));
}

#[cfg(test)]
fn agent_summary_generation_test_request_count() -> usize {
    AGENT_SUMMARY_GENERATION_TEST_REQUEST_COUNT.with(|count| count.get())
}

#[cfg(test)]
fn agent_summary_generation_test_reset_request_count() {
    AGENT_SUMMARY_GENERATION_TEST_REQUEST_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
fn agent_summary_generation_test_set_last_generated(
    agent_id: &str,
    at: std::time::Instant,
) {
    if let Ok(mut state) = agent_summary_generation_state().lock() {
        state.last_generated_at.insert(agent_id.to_string(), at);
    }
}

#[cfg(test)]
fn agent_summary_generation_test_clear_last_generated(agent_id: &str) {
    if let Ok(mut state) = agent_summary_generation_state().lock() {
        state.last_generated_at.remove(agent_id);
    }
}

#[cfg(test)]
fn agent_summary_generation_test_last_generated(
    agent_id: &str,
) -> Option<std::time::Instant> {
    agent_summary_generation_state()
        .lock()
        .ok()
        .and_then(|state| state.last_generated_at.get(agent_id).copied())
}

#[cfg(test)]
mod agent_summary_cleanup_tests {
    use super::*;

    #[test]
    fn clean_agent_summary_should_strip_quotes_prefix_and_trailing_punctuation() {
        assert_eq!(
            clean_agent_summary_text("“这个智能体擅长整理文档，并自动生成目录。”"),
            Some("整理文档，并自动生成目录".to_string())
        );
        assert_eq!(
            clean_agent_summary_text("\"负责前端组件开发。第二句不要。\""),
            Some("负责前端组件开发".to_string())
        );
        assert_eq!(
            clean_agent_summary_text("该智能体主要负责：接口联调；"),
            Some("接口联调".to_string())
        );
        assert_eq!(clean_agent_summary_text("   "), None);
        assert_eq!(clean_agent_summary_text("。"), None);
    }
}
