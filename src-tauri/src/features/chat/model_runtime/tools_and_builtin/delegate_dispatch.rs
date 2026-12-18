fn delegate_resolve_context(
    app_state: &AppState,
    source_agent_id: &str,
    source_conversation_id: Option<&str>,
    target_agent_id: &str,
) -> Result<
    (
        AppConfig,
        Vec<AgentProfile>,
        AgentProfile,
        AgentProfile,
        String,
        Option<DelegateRuntimeThread>,
    ),
    String,
> {
    let resolved = conversation_service_v2().resolve_delegate_context(
        app_state,
        source_agent_id,
        source_conversation_id,
        target_agent_id,
    )?;
    Ok((
        resolved.config,
        resolved.agents,
        resolved.source_agent,
        resolved.target_agent,
        resolved.source_conversation_id,
        resolved.thread_context,
    ))
}

fn delegate_create_record(
    app_state: &AppState,
    kind: &str,
    root_conversation_id: &str,
    parent_delegate_id: Option<String>,
    source_agent_id: &str,
    target_agent_id: &str,
    title: &str,
    why: String,
    goal: String,
    todo: String,
    prompt: String,
    notify_assistant_when_done: bool,
    call_stack: Vec<String>,
) -> Result<DelegateEntry, String> {
    delegate_store_create_delegate(
        &app_state.data_path,
        &DelegateCreateInput {
            kind: kind.to_string(),
            conversation_id: root_conversation_id.to_string(),
            parent_delegate_id,
            source_agent_id: source_agent_id.to_string(),
            target_agent_id: target_agent_id.to_string(),
            title: title.to_string(),
            why,
            goal,
            todo,
            prompt,
            notify_assistant_when_done,
            call_stack,
        },
    )
}

fn delegate_failure_message(reason: &str) -> &'static str {
    let lower = reason.to_ascii_lowercase();
    if reason == CHAT_ABORTED_BY_USER_ERROR
        || reason.contains("拒绝")
        || reason.contains("拦截")
        || reason.contains("取消")
        || lower.contains("denied")
        || lower.contains("rejected")
    {
        return "委托失败：操作已被用户拒绝、拦截或取消。本轮停止继续委托该任务，向用户说明现状并等待下一步指示，不要原样重试。";
    }
    if reason.contains("超时") || lower.contains("timeout") {
        return "委托失败：执行超时。请缩小任务范围后改用 mode=\"background\" 重试，或由当前会话直接分步处理，不要原样重复同步等待。";
    }
    if reason.contains("只能使用 wait") {
        return "委托失败：当前上下文不允许 background 模式。请将 mode 改为 \"wait\" 后重试，或由当前会话直接处理。";
    }
    if reason.contains("已在当前调用链中") {
        return "委托失败：目标智能体已在当前调用链中。请勿循环委托，改由当前会话直接完成或更换其他 targetAgent。";
    }
    if reason.contains("delegate.") {
        return "委托失败：参数不合法。请修正参数（type 填 explore/review/work，prompt 非空，mode 填 background 或 wait，targetAgent 勿传空白）后重试。";
    }
    if reason.contains("副手")
        || reason.contains("目标智能体")
        || reason.contains("委托目标人格")
        || reason.contains("智能体名称")
        || reason.contains("外部智能体")
        || reason.contains("可委托名单")
        || reason.contains("发起智能体")
        || reason.contains("来源会话")
        || reason.contains("当前会话 ID")
    {
        return "委托失败：目标智能体或会话上下文不可用。请改用「当前可用智能体」名单中的有效 targetAgent（或省略 targetAgent 使用默认副手）；若副手不存在，请提示用户在设置中恢复副手后再试。";
    }
    "委托失败：子任务执行异常。请检查 reason 后决定缩小任务、切换 targetAgent 或改由当前会话直接处理；无法恢复时如实向用户报告。"
}

fn delegate_failed_result(reason: impl Into<String>) -> Value {
    let reason = reason.into();
    let message = delegate_failure_message(&reason);
    serde_json::json!({
        "ok": false,
        "status": "委托无法送达",
        "reason": reason,
        "message": message
    })
}

const SAME_PERSONA_BACKGROUND_DELEGATE_REASON: &str =
    "你同时担任这个职位，只能使用 wait 等待结果";
const DELEGATE_THREAD_BACKGROUND_ONLY_REASON: &str = "委托线程中只能使用 wait 等待结果";

fn same_persona_background_delegate_block_reason(
    source_agent_id: &str,
    target_agent_id: &str,
) -> Option<&'static str> {
    let source_agent_id = source_agent_id.trim();
    let target_agent_id = target_agent_id.trim();
    if source_agent_id.is_empty() || target_agent_id.is_empty() {
        return None;
    }
    (source_agent_id == target_agent_id).then_some(SAME_PERSONA_BACKGROUND_DELEGATE_REASON)
}

#[cfg(test)]
mod delegate_dispatch_tests {
    use super::*;

    #[test]
    fn same_persona_background_delegate_block_reason_should_only_block_same_agent() {
        assert_eq!(
            same_persona_background_delegate_block_reason("agent-a", "agent-a"),
            Some(SAME_PERSONA_BACKGROUND_DELEGATE_REASON)
        );
        assert_eq!(
            same_persona_background_delegate_block_reason("agent-a", "agent-b"),
            None
        );
    }

    fn delegate_args(prompt: &str) -> DelegateToolArgs {
        DelegateToolArgs {
            mode: None,
            target_agent: Some("worker".to_string()),
            model: None,
            prompt: prompt.to_string(),
        }
    }

    fn external_agent_profile(id: &str, name: &str) -> AgentProfile {
        let mut agent = default_agent();
        agent.id = id.to_string();
        agent.name = name.to_string();
        agent.external = Some(ExternalAgentSpec {
            backend: "codex".to_string(),
            ..ExternalAgentSpec::default()
        });
        agent
    }

    fn teammate_agents() -> Vec<AgentProfile> {
        let mut source = default_agent();
        source.id = "source-agent".to_string();
        source.name = "发起者".to_string();
        let mut internal = default_agent();
        internal.id = "internal-agent".to_string();
        internal.name = "内置队友".to_string();
        vec![
            source,
            internal,
            default_deputy_agent(),
            default_reviewer_agent(),
            default_explore_agent(),
            external_agent_profile("ext-codex", "小码"),
            default_user_persona(),
        ]
    }

    /// 模型显式指定目标：子智能体与外部智能体放行，普通人格、用户人格、不在名单里的引用都拒绝。
    #[test]
    fn delegate_target_agent_should_only_accept_subagents_and_external() {
        let agents = teammate_agents();
        let teammates = available_delegate_teammates(&agents, "source-agent");

        for (reference, expected_id) in [
            ("ext-codex", "ext-codex"),
            (" 小码 ", "ext-codex"),
            ("worker", DEPUTY_AGENT_ID),
            ("reviewer", REVIEWER_AGENT_ID),
            ("explore", EXPLORE_AGENT_ID),
            (DEPUTY_AGENT_ID, DEPUTY_AGENT_ID),
        ] {
            assert_eq!(
                resolve_delegate_target_teammate(&teammates, reference)
                    .expect("应命中可委托目标")
                    .id
                    .as_str(),
                expected_id,
                "reference={reference}"
            );
        }

        let internal = resolve_delegate_target_teammate(&teammates, "internal-agent")
            .expect_err("普通人格不能被委托");
        assert!(internal.contains("只能委托子智能体或外部智能体"), "{internal}");
        let user = resolve_delegate_target_teammate(&teammates, USER_PERSONA_ID)
            .expect_err("用户人格在可委托名单之外");
        assert!(user.contains("可委托名单"), "{user}");
        let missing =
            resolve_delegate_target_teammate(&teammates, "没这个人").expect_err("名单里没有");
        assert!(missing.contains("可委托名单"), "{missing}");
        assert!(resolve_delegate_target_teammate(&teammates, "   ").is_err());
    }

    /// 两个外部智能体同名时不擅自挑一个——模型必须改用 id。
    #[test]
    fn delegate_target_agent_should_reject_ambiguous_names() {
        let mut source = default_agent();
        source.id = "source-agent".to_string();
        source.name = "发起者".to_string();
        let agents = vec![
            source,
            external_agent_profile("ext-a", "同名"),
            external_agent_profile("ext-b", "同名"),
        ];
        let teammates = available_delegate_teammates(&agents, "source-agent");

        let err = resolve_delegate_target_teammate(&teammates, "同名").expect_err("名称不唯一");
        assert!(err.contains("名称不唯一"), "{err}");
        assert_eq!(
            resolve_delegate_target_teammate(&teammates, "ext-b")
                .expect("按 id 精确命中")
                .id
                .as_str(),
            "ext-b"
        );
    }

    /// 旧参数带 `type` 必须因未知字段被拒；新参数 `targetAgent` + `prompt` 能原样解析。
    /// 这条守着结构体与 schema 同步：再有人给 DelegateToolArgs 加字段忘了改 schema，
    /// 或反过来，模型照 schema 调就会在这里先红。
    #[test]
    fn delegate_args_json_should_reject_legacy_type_and_accept_target_agent() {
        assert!(
            parse_runtime_tool_args::<DelegateToolArgs>(
                r#"{"type":"work","targetAgent":"worker","prompt":"正文"}"#,
            )
            .is_err(),
            "旧参数 type 必须被 deny_unknown_fields 拒掉"
        );

        let args = parse_runtime_tool_args::<DelegateToolArgs>(
            r#"{"targetAgent":"explore","prompt":"找一下这个符号定义在哪"}"#,
        )
        .expect("targetAgent + prompt 应能解析成功");
        assert_eq!(args.target_agent.as_deref(), Some("explore"));
        assert!(args.model.is_none());

        let validated = validate_delegate_args(&args, true).expect("合法调用");
        assert_eq!(validated.mode, DelegateMode::Background);
        assert_eq!(validated.prompt, "找一下这个符号定义在哪");
        assert!(validated.model.is_none());

        let with_model = parse_runtime_tool_args::<DelegateToolArgs>(
            r#"{"targetAgent":"worker","prompt":"正文","model":"供应商/模型"}"#,
        )
        .expect("带 model 应能解析");
        assert_eq!(with_model.model.as_deref(), Some("供应商/模型"));
    }

    #[test]
    fn validate_delegate_args_should_require_target_for_model_entry() {
        let mut missing = delegate_args("正文");
        missing.target_agent = None;
        assert_eq!(
            validate_delegate_args(&missing, true).unwrap_err(),
            "delegate.targetAgent is required"
        );
        let mut blank = delegate_args("正文");
        blank.target_agent = Some("   ".to_string());
        assert_eq!(
            validate_delegate_args(&blank, true).unwrap_err(),
            "delegate.targetAgent is required"
        );
    }

    /// 内部入口（深度回忆、代码审查）由代码指定目标，缺 targetAgent 不算错。
    #[test]
    fn validate_delegate_args_should_allow_missing_target_for_internal_entry() {
        let mut args = delegate_args("内部正文");
        args.target_agent = None;
        let validated = validate_delegate_args(&args, false).expect("内部入口可以不声明目标");
        assert_eq!(validated.prompt, "内部正文");
    }

    #[test]
    fn validate_delegate_args_should_require_prompt() {
        assert_eq!(
            validate_delegate_args(&delegate_args("   \n "), true).unwrap_err(),
            "delegate.prompt is required"
        );
    }

    /// 任务书正文只认 `prompt`：标题从它首行截 32 字，空则「未命名委托」。
    #[test]
    fn delegate_title_from_goal_should_take_first_line_trimmed_to_32_chars() {
        let long_line = "一".repeat(40);
        let prompt = format!("\n  {long_line}  \n第二行不参与标题");
        let validated = validate_delegate_args(&delegate_args(&prompt), true).expect("合法调用");

        assert_eq!(validated.title, "一".repeat(32));
        assert_eq!(validated.prompt, prompt.trim());
        assert_eq!(delegate_title_from_goal("   "), "未命名委托");
    }

    /// 外部智能体传 `model` 必须报错（需求原文：不静默忽略）；不传时正常走外部空候选分支。
    ///
    /// 报错只差一个 `if`，删掉就退化成「假装生效」。所以两边都钉：
    /// 传了报「外部智能体不接受 model」，不传则候选为空（由外部智能体自定、不是不可委派）。
    #[test]
    fn external_delegate_target_model_should_reject_and_empty_without_model() {
        let state = crate::tests::test_chat_runtime_state();
        let source = default_agent();
        let external = external_agent_profile("ext-codex", "小码");
        let preflight = DelegatePreflight {
            config: AppConfig::default(),
            agents: vec![source.clone(), external.clone(), default_user_persona()],
            source_agent: source,
            target_agent: external,
            root_conversation_id: "conversation-ext-model".to_string(),
            current_thread: None,
        };

        // 不传 model：外部目标不被拦死，候选为空（模型由外部智能体自定）。
        let without_model = resolve_delegate_target_api_config_ids(&state, &preflight, None)
            .expect("不传 model 时外部目标应正常解析为空候选");
        assert!(without_model.is_empty(), "实际: {without_model:?}");

        // 传 model + 外部目标：纯函数必须拒绝，文案说清不接受。
        let rejected = delegate_external_target_rejects_model(Some("gpt-y"), true)
            .expect("外部目标传 model 必须被拒");
        assert!(rejected.contains("外部智能体不接受 model"), "{rejected}");

        // 不传 model + 外部目标：不拦（外部目标照常可委派，候选由外部智能体自定）。
        assert!(
            delegate_external_target_rejects_model(None, true).is_none(),
            "不传 model 时外部目标不能被拦死"
        );

        // 传 model + 子智能体：合法用法（强制模型功能本身），不能误拦。
        assert!(
            delegate_external_target_rejects_model(Some("gpt-y"), false).is_none(),
            "子智能体传 model 是强制模型，不该拦"
        );
    }

    /// 强制模型：apiConfigId 精确优先；供应商/模型与裸模型名唯一匹配；多义报错并列候选。
    #[test]
    fn delegate_model_override_should_resolve_exact_and_reject_ambiguous() {
        let mut config = AppConfig::default();
        let mut api_a = ApiConfig::default();
        api_a.id = api_endpoint_id("provider-a", "gpt-x", &default_reasoning_effort());
        api_a.model = "gpt-x".to_string();
        let mut api_b = ApiConfig::default();
        api_b.id = api_endpoint_id("provider-b", "gpt-x", &default_reasoning_effort());
        api_b.model = "gpt-x".to_string();
        let mut api_c = ApiConfig::default();
        api_c.id = api_endpoint_id("provider-a", "gpt-y", &default_reasoning_effort());
        api_c.model = "gpt-y".to_string();
        config.api_configs = vec![api_a.clone(), api_b.clone(), api_c.clone()];
        config.api_providers = vec![
            ApiProviderConfig {
                id: "provider-a".to_string(),
                name: "供应商甲".to_string(),
                ..ApiProviderConfig::default()
            },
            ApiProviderConfig {
                id: "provider-b".to_string(),
                name: "供应商乙".to_string(),
                ..ApiProviderConfig::default()
            },
        ];

        assert_eq!(
            resolve_delegate_model_override_id(&config, &api_b.id).expect("精确命中"),
            api_b.id
        );
        assert_eq!(
            resolve_delegate_model_override_id(&config, "供应商甲/gpt-x").expect("供应商名命中"),
            api_a.id
        );
        assert_eq!(
            resolve_delegate_model_override_id(&config, "provider-a/gpt-y").expect("供应商 id 命中"),
            api_c.id
        );
        assert_eq!(
            resolve_delegate_model_override_id(&config, "gpt-y").expect("裸模型名唯一命中"),
            api_c.id
        );

        let ambiguous = resolve_delegate_model_override_id(&config, "gpt-x").expect_err("同名多义");
        assert!(ambiguous.contains("多个可用模型"), "{ambiguous}");
        assert!(ambiguous.contains(&api_a.id), "{ambiguous}");
        assert!(ambiguous.contains(&api_b.id), "{ambiguous}");
        assert!(
            resolve_delegate_model_override_id(&config, "不存在的模型").is_err(),
            "匹配不到必须报错"
        );

        let overridden =
            apply_delegate_model_override(&config, vec![api_a.id.clone()], Some("gpt-y"))
                .expect("覆盖应成功");
        assert_eq!(overridden[0], api_c.id, "强制模型必须置顶");
    }
}
           

#[derive(Debug, Clone)]
struct ValidatedDelegateArgs {
    mode: DelegateMode,
    title: String,
    /// 成品正文，原样落委托记录的 `prompt` 列。
    prompt: String,
    /// 强制模型入参（apiConfigId / 供应商/模型 / 裸模型名），空白视为未传。
    model: Option<String>,
}

/// 标题：取正文首个非空行截 32 字，空则「未命名委托」。
fn delegate_title_from_goal(goal: &str) -> String {
    let compact = goal
        .trim()
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let title = compact.chars().take(32).collect::<String>();
    if title.trim().is_empty() {
        "未命名委托".to_string()
    } else {
        title
    }
}

/// 校验委托参数。
///
/// `require_target` 只对模型工具入口为真：模型必须显式指定 `targetAgent`；
/// 内部入口（深度回忆、代码审查）由代码用 override 指定目标，传 false。
fn validate_delegate_args(
    args: &DelegateToolArgs,
    require_target: bool,
) -> Result<ValidatedDelegateArgs, String> {
    let mode = parse_delegate_mode(args.mode.as_deref())?;
    if require_target
        && args
            .target_agent
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none()
    {
        return Err("delegate.targetAgent is required".to_string());
    }
    let prompt = args.prompt.trim().to_string();
    if prompt.is_empty() {
        return Err("delegate.prompt is required".to_string());
    }
    let model = args
        .model
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let title = delegate_title_from_goal(&prompt);
    Ok(ValidatedDelegateArgs {
        mode,
        title,
        prompt,
        model,
    })
}

/// 一个人格能不能被委托：只有子智能体与外部智能体。
///
/// 只在委托路径上判，不收紧共用的 `available_delegate_teammates`——那份名单还供
/// 团队招募与摘要注入使用，收错了会连「把某个人格招进队伍」也一起封掉。
fn delegate_target_is_delegable(agent: &AgentProfile) -> bool {
    agent.is_subagent || agent.external.is_some()
}

/// 外部智能体不接受 `model`：模型由外部智能体自行决定，传了就报错，不静默忽略。
///
/// 单源在这里：模型入口与单测都调这一个函数，删掉入口那句判断测试立刻红。
/// 函数只判「传没传 × 是不是外部目标」两个输入，子智能体传 `model` 是合法用法（强制模型），
/// 不传 `model` 的外部目标照常可委派——这两条都不能误拦。
fn delegate_external_target_rejects_model(
    model: Option<&str>,
    target_is_external: bool,
) -> Option<String> {
    if !target_is_external {
        return None;
    }
    model
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|_| "外部智能体不接受 model：模型由外部智能体自行决定，请去掉 model 参数".to_string())
}

fn check_and_push_call_stack(
    current_thread: Option<&DelegateRuntimeThread>,
    source_agent_id: &str,
    target_agent_id: &str,
) -> Result<Vec<String>, String> {
    let mut call_stack = current_thread
        .map(|thread| thread.call_stack.clone())
        .unwrap_or_else(|| vec![source_agent_id.to_string()]);
    let same_agent = source_agent_id == target_agent_id;
    if !same_agent && call_stack.iter().any(|item| item == target_agent_id) {
        return Err(format!(
            "目标智能体已在当前调用链中，agentId={target_agent_id}"
        ));
    }
    if !same_agent {
        call_stack.push(target_agent_id.to_string());
    }
    Ok(call_stack)
}

#[derive(Debug, Clone)]
struct DelegatePreflight {
    config: AppConfig,
    agents: Vec<AgentProfile>,
    source_agent: AgentProfile,
    target_agent: AgentProfile,
    root_conversation_id: String,
    current_thread: Option<DelegateRuntimeThread>,
}

fn common_delegate_preflight(
    app_state: &AppState,
    source_agent_id: &str,
    source_conversation_id: Option<&str>,
    target_agent_id: &str,
) -> Result<DelegatePreflight, String> {
    let (config, agents, source_agent, target_agent, root_conversation_id, current_thread) =
        delegate_resolve_context(
            app_state,
            source_agent_id,
            source_conversation_id,
            target_agent_id,
        )?;
    Ok(DelegatePreflight {
        config,
        agents,
        source_agent,
        target_agent,
        root_conversation_id,
        current_thread,
    })
}

/// 目标必须是可委托者：在共用队友名单之上再加一道「子智能体或外部智能体」过滤。
///
/// 共用名单本身不收紧（团队招募与摘要注入还要用它）；只有委托路径在这里判。
fn validate_delegate_target_is_teammate(preflight: &DelegatePreflight) -> Result<(), String> {
    let target_agent_id = preflight.target_agent.id.trim();
    let is_delegable = delegate_target_is_delegable(&preflight.target_agent)
        && available_delegate_teammates(&preflight.agents, &preflight.source_agent.id)
            .iter()
            .any(|agent| agent.id.trim() == target_agent_id);
    if is_delegable {
        return Ok(());
    }
    runtime_log_debug(format!(
        "[工具] 目标不在可委托名单 来源人格名={} 目标人格名={}",
        preflight.source_agent.name,
        preflight.target_agent.name
    ));
    Err(format!(
        "只能委托子智能体或外部智能体，目标智能体不在可委托名单里，sourceAgentId={}，targetAgentId={}",
        preflight.source_agent.id, preflight.target_agent.id
    ))
}

/// 解析模型显式给出的 `targetAgent`：只认可委托名单里的子智能体与外部智能体。
///
/// 沿用人格引用口径——先按 id 精确匹配，再按名称忽略大小写匹配，名称不唯一时直接报错
/// 让人格引用改回 id。名单本身取共用的 `available_delegate_teammates`，
/// 可委托性再由 `delegate_target_is_delegable` 在这一层判，不收紧共用名单。
fn resolve_delegate_target_teammate<'a>(
    teammates: &[&'a AgentProfile],
    agent_ref: &str,
) -> Result<&'a AgentProfile, String> {
    let agent_ref = agent_ref.trim();
    if agent_ref.is_empty() {
        return Err("delegate.targetAgent is required".to_string());
    }
    let target = match teammates.iter().find(|agent| agent.id.trim() == agent_ref) {
        Some(agent) => *agent,
        None => {
            let mut matched = teammates
                .iter()
                .filter(|agent| agent.name.trim().eq_ignore_ascii_case(agent_ref));
            match (matched.next(), matched.next()) {
                (Some(agent), None) => *agent,
                (Some(_), Some(_)) => {
                    return Err(format!(
                        "智能体名称不唯一，请改用「当前可用智能体」名单里那个名字后面跟的 id：targetAgent={agent_ref}"
                    ))
                }
                (None, _) => {
                    return Err(format!(
                        "只能委托子智能体或外部智能体，目标智能体不在可委托名单里，targetAgent={agent_ref}；请照抄「当前可用智能体」名单里子智能体或外部智能体的名字"
                    ))
                }
            }
        }
    };
    if !delegate_target_is_delegable(target) {
        return Err(format!(
            "只能委托子智能体或外部智能体，targetAgent={} 不是子智能体或外部智能体",
            target.id
        ));
    }
    Ok(target)
}

/// 模型入口的目标人格：必填且必须命中可委托名单（子智能体或外部智能体）。
/// 解析不出来直接报错，不静默回落到任何缺省人格。
fn model_delegate_target_agent_id(
    app_state: &AppState,
    source_agent_id: &str,
    target_agent_ref: Option<&str>,
) -> Result<String, String> {
    let agent_ref = target_agent_ref
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "delegate.targetAgent is required".to_string())?;
    let agents = state_read_agents_cached(app_state)?;
    let teammates = available_delegate_teammates(&agents, source_agent_id);
    let target = resolve_delegate_target_teammate(&teammates, agent_ref)?;
    Ok(target.id.clone())
}

fn delegate_target_chat_api_config_ids(
    config: &AppConfig,
    target_agent: &AgentProfile,
) -> Vec<String> {
    agent_effective_chat_api_config_ids(config, target_agent)
}

/// 解析委托目标人格的模型候选。
/// 目标人格配置「跟随会话」时，用发起方会话首选模型（无则回退全局专家）；
/// 否则按人格自身模型解析。
fn resolve_delegate_target_api_config_ids(
    app_state: &AppState,
    preflight: &DelegatePreflight,
    session_id: Option<&str>,
) -> Result<Vec<String>, String> {
    // 外部智能体：执行那一步交给外部智能体，PAI 侧不需要候选模型。
    // 只跳过外部目标的解析；内置目标仍按原规则（非跟随走人格模型、跟随走会话模型兜底）。
    if preflight.target_agent.external.is_some() {
        return Ok(Vec::new());
    }
    if !agent_follows_session_delegate_model(&preflight.target_agent) {
        return Ok(delegate_target_chat_api_config_ids(
            &preflight.config,
            &preflight.target_agent,
        ));
    }
    // 源会话的当前生效模型（自身 → 父链 → 主会话 → 专家 → 第一个可用模型）优先；
    // 解析不出来时再走全局兜底，终点是第一个可用聊天文本模型。
    let source_effective_model = session_id
        .and_then(delegate_session_conversation_id)
        .and_then(|conversation_id| {
            resolve_effective_conversation_model(
                app_state,
                &preflight.config,
                conversation_id.trim(),
            )
        });
    let resolved = resolve_follow_session_delegate_api_config(
        &preflight.config,
        source_effective_model.as_deref(),
    )
    .ok_or_else(|| "跟随会话模型解析失败：无可用模型".to_string())?;
    Ok(vec![resolved])
}

/// 把强制模型入参解析成端点 id：先按 `apiConfigId` 精确匹配（`resolve_chat_api_config_id`），
/// 不中再按「供应商/模型」或裸模型名做唯一匹配。
///
/// 供应商认 provider id 或供应商名；模型认端点 id 里的模型段或 `api.model`。
/// 匹配到多个端点（同名模型配在多个供应商、或同一模型多个思考档位）直接报错列出候选，
/// 让调用方改用 apiConfigId 精确指定，不任选一个。
fn resolve_delegate_model_override_id(
    config: &AppConfig,
    raw: &str,
) -> Result<String, String> {
    let raw = raw.trim();
    if let Some(resolved) = resolve_chat_api_config_id(config, raw) {
        return Ok(resolved);
    }
    let (provider_filter, model_filter) = match raw.split_once('/') {
        Some((provider, model)) => (Some(provider.trim()), model.trim()),
        None => (None, raw),
    };
    if model_filter.is_empty() {
        return Err(format!("指定模型不可用或不支持文本对话，model={raw}"));
    }
    let mut candidates: Vec<String> = Vec::new();
    for api in &config.api_configs {
        if !is_text_chat_api(api) {
            continue;
        }
        let parsed = parse_api_endpoint_id(&api.id);
        let provider_id = parsed.as_ref().map(|(provider, _, _)| provider.as_str());
        let model_name = parsed
            .as_ref()
            .map(|(_, model, _)| model.as_str())
            .filter(|model| !model.is_empty())
            .unwrap_or(api.model.as_str());
        if !model_name.eq_ignore_ascii_case(model_filter) {
            continue;
        }
        if let Some(provider_filter) = provider_filter {
            let provider_name = config
                .api_providers
                .iter()
                .find(|provider| provider.id.trim() == provider_id.unwrap_or_default())
                .map(|provider| provider.name.trim());
            let provider_matched = provider_id
                .map(|provider_id| provider_id.eq_ignore_ascii_case(provider_filter))
                .unwrap_or(false)
                || provider_name
                    .map(|name| name.eq_ignore_ascii_case(provider_filter))
                    .unwrap_or(false);
            if !provider_matched {
                continue;
            }
        }
        if !candidates.contains(&api.id) {
            candidates.push(api.id.clone());
        }
    }
    match candidates.len() {
        1 => Ok(candidates.remove(0)),
        0 => Err(format!("指定模型不可用或不支持文本对话，model={raw}")),
        _ => Err(format!(
            "指定模型匹配到多个可用模型，model={raw}，请改用 apiConfigId 精确指定：{}",
            candidates.join("、")
        )),
    }
}

/// 指定模型覆盖：把强制指定的模型放到候选列表首位，其余保留作失败回退。
fn apply_delegate_model_override(
    config: &AppConfig,
    mut api_config_ids: Vec<String>,
    model_override: Option<&str>,
) -> Result<Vec<String>, String> {
    let Some(raw) = model_override.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(api_config_ids);
    };
    let resolved = resolve_delegate_model_override_id(config, raw)?;
    api_config_ids.retain(|id| id != &resolved);
    api_config_ids.insert(0, resolved);
    Ok(api_config_ids)
}

fn spawn_delegate_task(
    app_state: AppState,
    delegate: DelegateEntry,
    root_conversation_id: String,
    target_api_config_ids: Vec<String>,
    parent_chat_session_key: Option<String>,
) {
    let app_state_for_run = app_state.clone();
    let app_state_for_publish = app_state;
    let delegate_for_run = delegate.clone();
    let delegate_for_publish = delegate;
    tokio::spawn(async move {
        let run_result = delegate_run_thread_to_completion(
            app_state_for_run,
            delegate_for_run,
            target_api_config_ids,
            parent_chat_session_key,
        )
        .await;
        match run_result {
            Ok(result) => {
                let text = if result.assistant_text.trim().is_empty() {
                    format!("《{}》已处理完成。", delegate_for_publish.title.trim())
                } else {
                    result.assistant_text.clone()
                };
                // 后台委托完成以「系统人格引导消息入队」投递，与用户 @委托、代码审查保持一致：
                // 引导入队会把结果当作引导插话并激活主助理，而不是只往会话里平铺一条结果消息。
                if let Err(err) = conversation_service_v2().enqueue_delegate_completion_notification(
                    &app_state_for_publish,
                    &root_conversation_id,
                    &delegate_for_publish.target_agent_id,
                    &delegate_for_publish.title,
                    &text,
                    "delegate_tool_background_completion",
                ) {
                    runtime_log_error(format!(
                        "[工具] 投递委托完成引导消息失败 原因={}",
                        err
                    ));
                }
            }
            Err(err) => {
                // 用户打断不是执行失败：写一条「已取消」，别把 CHAT_ABORTED_BY_USER
                // 包装成「人格所有候选模型均失败」推给用户。
                let cancelled = err == CHAT_ABORTED_BY_USER_ERROR;
                let fail_text = if cancelled {
                    format!("《{}》已取消。", delegate_for_publish.title.trim())
                } else {
                    format!("《{}》执行失败：{}", delegate_for_publish.title.trim(), err)
                };
                if let Err(enqueue_err) = delegate_enqueue_result_message(
                    &app_state_for_publish,
                    &root_conversation_id,
                    &delegate_for_publish.target_agent_id,
                    &fail_text,
                    serde_json::json!({
                        "messageKind": "delegate_result",
                        "delegateId": delegate_for_publish.delegate_id,
                        "delegateKind": delegate_for_publish.kind,
                        "resultStatus": if cancelled { "cancelled" } else { "failed" },
                        "speakerAgentId": delegate_for_publish.target_agent_id,
                        "sourceAgentId": delegate_for_publish.source_agent_id,
                        "targetAgentId": delegate_for_publish.target_agent_id,
                        "error": err,
                    }),
                    delegate_for_publish.notify_assistant_when_done,
                )
                .await
                {
                    runtime_log_error(format!(
                        "[工具] 投递委托失败消息失败 原因={}",
                        enqueue_err
                    ));
                }
            }
        }
    });
}

/// 同步委托的等待上限：这条路径此前没有任何超时，子任务不返回就无限等。
/// 刻意小于通用的 900 秒工具兜底（runtime_execution），因为这里能在超时后主动中止
/// 子任务并带上委托 id 记日志，比被外层统一掐断更有据可查。
const SYNC_DELEGATE_JOIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(600);

/// 等待同步委托子任务；None 表示已到点，中止子任务是调用方的事。
async fn await_sync_delegate_child<T>(
    join: tokio::task::JoinHandle<T>,
    timeout: std::time::Duration,
) -> Option<Result<T, tokio::task::JoinError>> {
    match tokio::time::timeout(timeout, join).await {
        Ok(join_result) => Some(join_result),
        Err(_) => None,
    }
}

async fn run_sync_delegate_on_child_task(
    app_state: AppState,
    delegate: DelegateEntry,
    target_api_config_ids: Vec<String>,
    parent_chat_session_key: String,
) -> Result<SendChatResult, String> {
    // 同步委托仍需等待结果，但不要把子会话整条发送链路直接压在当前工具调用栈上。
    // 远程联系人路径会额外叠加一层上下文准备与 IM 规则处理，直接 await 容易把 tokio worker 栈顶爆。
    let abort_state = app_state.clone();
    let abort_delegate_id = delegate.delegate_id.clone();
    let (child_abort_handle, child_abort_registration) =
        futures_util::future::AbortHandle::new_pair();
    let mut child_abort_guard = SyncDelegateChildAbortGuard::new(child_abort_handle);
    let run_child = futures_util::future::Abortable::new(
        async move {
            delegate_run_thread_to_completion(
                app_state,
                delegate,
                target_api_config_ids,
                Some(parent_chat_session_key),
                )
            .await
        },
        child_abort_registration,
    );
    let join = tokio::spawn(run_child);
    // 子任务永不 resolve 时，以前的裸 await 会把整轮调度挂在这里直到用户手点停止。
    // 超时后不 complete guard：Drop 里的 abort_handle 会掐掉子任务，避免它在报错之后
    // 继续跑完并把一份「成功」结果投递进根会话，与这里回报的失败互相矛盾。
    let join_result = match await_sync_delegate_child(join, SYNC_DELEGATE_JOIN_TIMEOUT).await {
        Some(join_result) => {
            child_abort_guard.complete();
            join_result
        }
        None => {
            let _ = abort_delegate_runtime_thread(
                &abort_state,
                &abort_delegate_id,
                "同步委托等待超时",
            );
            runtime_log_warn(format!(
                "[工具] 同步委托等待超时，已中止子任务 超时={}",
                SYNC_DELEGATE_JOIN_TIMEOUT.as_millis()
            ));
            return Err(format!(
                "同步委托等待超时（{} 秒），已中止本次委托；委托可能未完成，请缩小任务范围或改用后台委托后重试。",
                SYNC_DELEGATE_JOIN_TIMEOUT.as_secs()
            ));
        }
    };
    match join_result {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => {
            let _ = abort_delegate_runtime_thread(
                &abort_state,
                &abort_delegate_id,
                "同步委托子任务被取消",
            );
            Err(CHAT_ABORTED_BY_USER_ERROR.to_string())
        }
        Err(err) => {
            let _ = abort_delegate_runtime_thread(
                &abort_state,
                &abort_delegate_id,
                "同步委托子任务异常结束",
            );
            Err(format!("同步委托子任务异常结束: {err}"))
        }
    }
}

struct SyncDelegateChildAbortGuard {
    abort_handle: futures_util::future::AbortHandle,
    completed: bool,
}

impl SyncDelegateChildAbortGuard {
    fn new(abort_handle: futures_util::future::AbortHandle) -> Self {
        Self {
            abort_handle,
            completed: false,
        }
    }

    fn complete(&mut self) {
        self.completed = true;
    }
}

impl Drop for SyncDelegateChildAbortGuard {
    fn drop(&mut self) {
        if !self.completed {
            self.abort_handle.abort();
        }
    }
}

struct SyncDelegateAbortGuard {
    state: AppState,
    delegate_id: String,
    completed: bool,
}

impl SyncDelegateAbortGuard {
    fn new(state: AppState, delegate_id: String) -> Self {
        Self {
            state,
            delegate_id,
            completed: false,
        }
    }

    fn complete(&mut self) {
        self.completed = true;
    }
}

impl Drop for SyncDelegateAbortGuard {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        let _ = abort_delegate_runtime_thread(
            &self.state,
            &self.delegate_id,
            "同步委托等待层被取消",
        );
    }
}

fn resolve_delegate_call_stack(
    current_thread: Option<&DelegateRuntimeThread>,
    source_agent: &AgentProfile,
    target_agent: &AgentProfile,
) -> Result<Vec<String>, String> {
    check_and_push_call_stack(current_thread, &source_agent.id, &target_agent.id)
}

async fn builtin_delegate(
    app_state: &AppState,
    session_id: &str,
    source_agent_id: Option<&str>,
    args: DelegateToolArgs,
) -> Result<Value, String> {
    // 模型入口：targetAgent 必填，先校验再解析目标。
    let validated = match validate_delegate_args(&args, true) {
        Ok(value) => value,
        Err(err) => return Ok(delegate_failed_result(err)),
    };
    let kind = DELEGATE_TOOL_KIND_DELEGATE;
    let session_agent_id = delegate_session_agent_id(session_id);
    let source_conversation_id = delegate_session_conversation_id(session_id);
    let source_agent_id = source_agent_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or(session_agent_id);
    // 目标只能是子智能体或外部智能体；解析不出来直接报错，不回落缺省人格。
    // 解析放在 preflight 之前，preflight 与校验拿到的是同一个目标。
    let target_agent_id = match model_delegate_target_agent_id(
        app_state,
        &source_agent_id,
        args.target_agent.as_deref(),
    ) {
        Ok(value) => value,
        Err(err) => return Ok(delegate_failed_result(err)),
    };
    let preflight = match common_delegate_preflight(
        app_state,
        &source_agent_id,
        source_conversation_id.as_deref(),
        &target_agent_id,
    ) {
        Ok(value) => value,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 委托目标人格解析失败 目标={target_agent_id} 原因={err}"
            ));
            return Ok(delegate_failed_result(format!("委托目标人格不可用：{err}")));
        }
    };
    if let Err(err) = validate_delegate_target_is_teammate(&preflight) {
        return Ok(delegate_failed_result(err));
    }
    if let Some(message) = delegate_external_target_rejects_model(
        validated.model.as_deref(),
        preflight.target_agent.external.is_some(),
    ) {
        return Ok(delegate_failed_result(message));
    }
    if validated.mode == DelegateMode::Wait {
        return delegate_execute_sync(
            app_state,
            session_id,
            Some(source_agent_id.as_str()),
            kind,
            args,
            None,
            Some(preflight.target_agent.id.as_str()),
        )
        .await;
    }

    if preflight.current_thread.is_some() {
        runtime_log_info(
            "[工具] 委托线程内禁止再次调用 delegate 模式=background".to_string(),
        );
        return Ok(delegate_failed_result(DELEGATE_THREAD_BACKGROUND_ONLY_REASON));
    }
    if let Some(reason) = same_persona_background_delegate_block_reason(
        &source_agent_id,
        &preflight.target_agent.id,
    ) {
        return Ok(delegate_failed_result(reason));
    }
    let call_stack = match resolve_delegate_call_stack(
        preflight.current_thread.as_ref(),
        &preflight.source_agent,
        &preflight.target_agent,
    ) {
        Ok(value) => value,
        Err(err) => return Ok(delegate_failed_result(err)),
    };

    // 模型候选必须在落委托记录之前算出来：`model` 是模型自由写的字符串（写错、同名多义都常见），
    // 解析失败若发生在建记录之后，库里会留下一条永远 `delivered` 的孤儿委托——没有线程、
    // 没有 task、无人收尾，UI 还按活跃委托显示它。错误也统一走 `delegate_failed_result`，
    // 与同文件其它入参错误一个口径（ok:false + 可操作文案），不抛裸 Err。
    let target_api_config_ids = match apply_delegate_model_override(
        &preflight.config,
        resolve_delegate_target_api_config_ids(app_state, &preflight, Some(session_id))?,
        validated.model.as_deref(),
    ) {
        Ok(value) => value,
        Err(err) => return Ok(delegate_failed_result(err)),
    };

    let delegate = delegate_create_record(
        app_state,
        kind,
        &preflight.root_conversation_id,
        None,
        &source_agent_id,
        &preflight.target_agent.id,
        &validated.title,
        String::new(),
        String::new(),
        String::new(),
        validated.prompt,
        true,
        call_stack,
    )?;

    let target_name = preflight
        .target_agent
        .name
        .trim()
        .to_string();
    let target_name = if target_name.is_empty() {
        preflight.target_agent.id.clone()
    } else {
        target_name
    };

    let applied_model = target_api_config_ids.first().cloned();
    spawn_delegate_task(
        app_state.clone(),
        delegate.clone(),
        delegate.conversation_id.clone(),
        target_api_config_ids,
        Some(session_id.to_string()),
    );

    Ok(serde_json::json!({
        "ok": true,
        "status": "委托已送达",
        "delegate": delegate_tool_entry(delegate, applied_model.as_deref()),
        "targetName": target_name
    }))
}

/// 委托回执里的 `delegate` 结构：剔掉委托请求正文。
///
/// `title` / `why` / `goal` / `todo` / `prompt` 是调用方刚写下的内容，原样搬回只是重复计费；
/// `assistantText` 是子智能体产出，不属于入参回显，保持不动。
fn delegate_tool_entry(entry: DelegateEntry, applied_model: Option<&str>) -> Value {
    let mut value = serde_json::to_value(entry).unwrap_or(Value::Null);
    if let Value::Object(map) = &mut value {
        for key in ["title", "why", "goal", "todo", "prompt"] {
            map.remove(key);
        }
        // 回执带上实际生效的模型，方便调用方核对强制模型是否真的覆盖。
        // 外部智能体没有 PAI 模型候选时不写该键。
        if let Some(model) = applied_model.map(str::trim).filter(|value| !value.is_empty()) {
            map.insert("model".to_string(), Value::String(model.to_string()));
        }
    }
    value
}

/// 深度回忆走发起会话自己的当前模型，不读取任何智能体的委托模型配置。
fn resolve_deep_recall_source_api_config_ids(
    app_state: &AppState,
    config: &AppConfig,
    source_conversation_id: Option<&str>,
) -> Result<Vec<String>, String> {
    let conversation_id = source_conversation_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "深度回忆无法确定发起会话的当前模型".to_string())?;
    let resolved = resolve_effective_conversation_model(app_state, config, conversation_id)
        .ok_or_else(|| NO_USABLE_CHAT_MODEL_MESSAGE.to_string())?;
    Ok(vec![resolved])
}

async fn delegate_execute_sync(
    app_state: &AppState,
    session_id: &str,
    source_agent_id: Option<&str>,
    kind: &str,
    args: DelegateToolArgs,
    model_override: Option<&str>,
    target_agent_override: Option<&str>,
) -> Result<Value, String> {
    // 本入口自身不做「目标必须是队友」校验，也不做 preflight 之外的资格判断。
    // 前提是三处调用方都自己保证过目标来源：主入口 `builtin_delegate` 在转调（Wait 模式）前
    // 已经跑完 `common_delegate_preflight` 与 `validate_delegate_target_is_teammate`；深度回忆委托
    // 与工具审查委托的目标由代码构造、不经模型选择。
    // 以后新增调用方若要接模型可控的目标，必须自己先过这两道，否则会绕过可委托名单。
    let validated = match validate_delegate_args(&args, false) {
        Ok(value) => value,
        Err(err) => return Ok(delegate_failed_result(err)),
    };
    // 模型强制指定的模型优先；内部入口用调用方传入的 override。两者都不传时按目标自身模型。
    let effective_model_override = validated.model.as_deref().or(model_override);
    // 目标人格：模型入口由 `builtin_delegate` 解析后传入；内部入口由代码指定
    // （深度回忆=发起者自己，代码审查=审查者）。
    let target_agent_id = target_agent_override
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEPUTY_AGENT_ID);
    let session_agent_id = delegate_session_agent_id(session_id);
    let source_conversation_id = delegate_session_conversation_id(session_id);
    let source_agent_id = source_agent_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or(session_agent_id);
    let preflight = match common_delegate_preflight(
        app_state,
        &source_agent_id,
        source_conversation_id.as_deref(),
        target_agent_id,
    ) {
        Ok(value) => value,
        Err(err) => return Ok(delegate_failed_result(err)),
    };

    let call_stack = match resolve_delegate_call_stack(
        preflight.current_thread.as_ref(),
        &preflight.source_agent,
        &preflight.target_agent,
    ) {
        Ok(value) => value,
        Err(err) => return Ok(delegate_failed_result(err)),
    };

    // 同 background 分支：模型候选先算、再落记录。解析失败（模型名写错、同名多义）若发生在
    // 建记录之后，同样会留下一条无人收尾的 delivered 委托；错误也统一走 `delegate_failed_result`。
    // 深度回忆不是委托：它永远用发起会话当前生效模型，不走目标智能体的委托模型。
    let base_api_config_ids = if kind == DELEGATE_TOOL_KIND_DEEP_RECALL {
        resolve_deep_recall_source_api_config_ids(
            app_state,
            &preflight.config,
            source_conversation_id.as_deref(),
        )?
    } else {
        resolve_delegate_target_api_config_ids(app_state, &preflight, Some(session_id))?
    };
    let target_api_config_ids = match apply_delegate_model_override(
        &preflight.config,
        base_api_config_ids,
        effective_model_override,
    ) {
        Ok(value) => value,
        Err(err) => return Ok(delegate_failed_result(err)),
    };

    let parent_delegate_id = preflight
        .current_thread
        .as_ref()
        .map(|thread| thread.delegate_id.clone());
    let delegate = delegate_create_record(
        app_state,
        kind,
        &preflight.root_conversation_id,
        parent_delegate_id,
        &source_agent_id,
        &preflight.target_agent.id,
        &validated.title,
        String::new(),
        String::new(),
        String::new(),
        validated.prompt,
        true,
        call_stack,
    )?;
    let mut abort_guard = SyncDelegateAbortGuard::new(app_state.clone(), delegate.delegate_id.clone());

    let applied_model = target_api_config_ids.first().cloned();
    let sync_result = run_sync_delegate_on_child_task(
        app_state.clone(),
        delegate.clone(),
        target_api_config_ids,
        session_id.to_string(),
    )
    .await;
    abort_guard.complete();
    match sync_result {
        Ok(run) => Ok(serde_json::json!({
            "ok": true,
            "status": "委托完成",
            "delegate": delegate_tool_entry(delegate, applied_model.as_deref()),
            "conversationId": preflight.root_conversation_id,
            "assistantText": if run.final_response_text.trim().is_empty() { run.assistant_text } else { run.final_response_text },
            "targetAgentId": preflight.target_agent.id,
            "verifyReminder": DELEGATE_RESULT_VERIFY_REMINDER.trim(),
        })),
        Err(err) => {
            let message = delegate_failure_message(&err);
            Ok(serde_json::json!({
                "ok": false,
                "status": "委托无法送达",
                "delegate": delegate_tool_entry(delegate, applied_model.as_deref()),
                "reason": err,
                "message": message
            }))
        }
    }
}
