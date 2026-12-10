#[derive(Debug, Clone)]
struct RuntimeOrganizationSnapshot {
    config: AppConfig,
    agents: Vec<AgentProfile>,
    /// 人格主索引：组织就是人格本身，一切解析优先走这里。
    agents_by_id: std::collections::HashMap<String, AgentProfile>,
}

/// 归一化运行态的直属下级：去掉空值、自环、指向不存在人格的边，并移除成环的边。
/// 配置与私有组织都可能写入层级，运行态必须先收敛，后续遍历才安全。
fn normalize_runtime_organization_agent_children(agents: &mut [AgentProfile]) {
    let valid_ids = agents
        .iter()
        .map(|agent| agent.id.trim().to_string())
        .filter(|agent_id| !agent_id.is_empty())
        .collect::<std::collections::HashSet<_>>();
    let mut children_by_parent = std::collections::BTreeMap::<String, Vec<String>>::new();
    for agent in agents.iter() {
        let agent_id = agent.id.trim().to_string();
        if agent_id.is_empty() {
            continue;
        }
        let children = normalize_agent_child_ids(&agent.child_agent_ids, &agent.id)
            .into_iter()
            .filter(|child_id| valid_ids.contains(child_id))
            .collect::<Vec<_>>();
        children_by_parent.insert(agent_id, children);
    }
    let removed = remove_cyclic_child_edges(&mut children_by_parent);
    for agent in agents.iter_mut() {
        let agent_id = agent.id.trim().to_string();
        if agent_id.is_empty() {
            continue;
        }
        if let Some(children) = children_by_parent.get(&agent_id) {
            agent.child_agent_ids = children.clone();
        }
    }
    if !removed.is_empty() {
        let edges = removed
            .iter()
            .map(|(parent_id, child_id)| format!("{parent_id}->{child_id}"))
            .collect::<Vec<_>>()
            .join(", ");
        runtime_log_warn(format!(
            "[系统] 运行组织 跳过成环人格关系 数量={} 边={}",
            removed.len(),
            edges
        ));
    }
}

fn build_runtime_organization_snapshot_from_parts(
    base_config: &AppConfig,
    base_agents: &[AgentProfile],
) -> Result<RuntimeOrganizationSnapshot, String> {
    let config = base_config.clone();
    let mut runtime_data = AppData::default();
    runtime_data.agents = base_agents.to_vec();
    normalize_runtime_organization_agent_children(&mut runtime_data.agents);

    let mut agents_by_id = std::collections::HashMap::<String, AgentProfile>::new();
    for agent in &runtime_data.agents {
        let agent_id = agent.id.trim();
        if agent_id.is_empty() {
            continue;
        }
        agents_by_id.insert(agent_id.to_string(), agent.clone());
    }

    Ok(RuntimeOrganizationSnapshot {
        config,
        agents: runtime_data.agents,
        agents_by_id,
    })
}

fn load_runtime_organization_snapshot(
    state: &AppState,
) -> Result<RuntimeOrganizationSnapshot, String> {
    let config = state_read_config_cached(state)?;
    let agents = state_read_agents_cached(state)?;
    build_runtime_organization_snapshot_from_parts(&config, &agents)
}

/// 人格主索引取人格。组织就是人格本身，新模型下的解析一律走这里。
fn runtime_agent_by_id<'a>(
    snapshot: &'a RuntimeOrganizationSnapshot,
    agent_id: &str,
) -> Option<&'a AgentProfile> {
    let agent_id = agent_id.trim();
    if agent_id.is_empty() {
        return None;
    }
    snapshot.agents_by_id.get(agent_id)
}

/// 一个候选人格是否属于「可被指派/解析」的人格：排除用户人格。
/// 系统人格（`system-persona`）不在此排除，与既有的 `available_non_user_agent` 口径一致。
fn runtime_agent_is_available(agent: &AgentProfile) -> bool {
    !agent.is_built_in_user
}

/// 招募候选队友：人格库里除用户人格、系统播报人格、当前人格自己之外的全部人格。
/// 队友不看组织关系，队长、队员、毫无组织关系的人格一律算在内；顺序沿用 `agents` 原序。
/// 这份名单只管「谁能被招募」，不代表「谁能被直接委托」——能否被委托还要过
/// `is_subagent || external.is_some()`（见 `available_delegable_target_entries`）。
/// 不要在这里收紧，那会把招募候选一起砍掉。
fn available_delegate_teammates<'a>(
    agents: &'a [AgentProfile],
    current_agent_id: &str,
) -> Vec<&'a AgentProfile> {
    let current_agent_id = current_agent_id.trim();
    agents
        .iter()
        .filter(|agent| !agent.id.trim().is_empty())
        .filter(|agent| !agent.name.trim().is_empty())
        .filter(|agent| !agent.is_built_in_user && !agent.is_built_in_system)
        .filter(|agent| agent.id.trim() != current_agent_id)
        .collect()
}

/// 可委托名单里的一项。`external_agent_id` 是 `Some` 表示这是外部智能体
/// （值是 `delegate.targetAgent` 认的 id），`None` 表示内置智能体；
/// `subagent` 再把它分成子智能体（只能委托）与普通智能体（只能招募）。
#[derive(Debug, Clone, PartialEq, Eq)]
struct DelegateTeammateEntry {
    name: String,
    external_agent_id: Option<String>,
    subagent: bool,
}

/// 可委托名单的三组展示名：智能体、子智能体、外部智能体，各自保持原序。
///
/// 三组的用法不同，所以必须分开：智能体只能招成队员，子智能体只能当委托对象，
/// 外部智能体两样都行。混成一组会让模型拿着子智能体的名字去招募。
///
/// 名字唯一就只写名字——解析器本来就接受按名字点名，露 id 只是噪音。
/// 只有同一个名字被两项以上占用时，id 才是唯一的区分手段，那时才补在名字后面。
struct DelegateTeammateGroups {
    agents: Vec<String>,
    subagents: Vec<String>,
    external: Vec<String>,
}

fn delegate_teammate_groups(entries: &[DelegateTeammateEntry]) -> DelegateTeammateGroups {
    let mut name_counts = std::collections::HashMap::<&str, usize>::new();
    for entry in entries {
        let name = entry.name.trim();
        if !name.is_empty() {
            *name_counts.entry(name).or_default() += 1;
        }
    }
    let mut groups = DelegateTeammateGroups {
        agents: Vec::new(),
        subagents: Vec::new(),
        external: Vec::new(),
    };
    for entry in entries {
        let name = entry.name.trim();
        if name.is_empty() {
            continue;
        }
        let needs_id = name_counts.get(name).copied().unwrap_or(0) > 1;
        let id = entry
            .external_agent_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        match id {
            Some(id) if needs_id => groups.external.push(format!("{name}（id：{id}）")),
            Some(_) => groups.external.push(name.to_string()),
            None if entry.subagent => groups.subagents.push(name.to_string()),
            None => groups.agents.push(name.to_string()),
        }
    }
    groups
}

/// 摘要展示项：一人一项，去重后保持原序。
///
/// 外部智能体带 id，内置人格只留名字：这份名单既给人看也进模型上下文，
/// 所以「谁可以点谁不可以」必须由结构区分，不能靠标签里的括号去猜。
fn available_delegate_teammate_entries(
    agents: &[AgentProfile],
    current_agent_id: &str,
) -> Vec<DelegateTeammateEntry> {
    let mut seen = std::collections::HashSet::<(String, Option<String>)>::new();
    available_delegate_teammates(agents, current_agent_id)
        .into_iter()
        .map(|agent| {
            let name = agent.name.trim().to_string();
            let external_agent_id = agent
                .external
                .as_ref()
                .map(|_| agent.id.trim().to_string())
                .filter(|id| !id.is_empty());
            DelegateTeammateEntry {
                name,
                external_agent_id,
                subagent: agent.is_subagent,
            }
        })
        .filter(|entry| seen.insert((entry.name.clone(), entry.external_agent_id.clone())))
        .collect()
}

/// 委托上下文用的队友名单：只含可被委托者（子智能体 ∪ 外部智能体）。
///
/// 摘要项现在带 `subagent`，但筛人仍要在 `agents` 侧先做：委托候选与招募候选范围不同，
/// 靠摘要项自己过滤会把草稿态子智能体也放进来。
/// 排除 user / system / 自己与去重保持原序全部沿用原函数。
/// 招募提示仍用 `available_delegate_teammate_entries` 的全量版本——那里候选范围不同。
fn available_delegable_target_entries(
    agents: &[AgentProfile],
    current_agent_id: &str,
) -> Vec<DelegateTeammateEntry> {
    let delegable: Vec<AgentProfile> = agents
        .iter()
        .filter(|agent| {
            // 外部智能体走自己的 CLI 提示词，没有本地职责字段，不参与草稿判定。
            if agent.external.is_some() {
                return true;
            }
            // 草稿态不可被委托：名字或职责还空着的子智能体没写完，
            // 派活过去只会拿到一个没有提示词的目标。
            agent.is_subagent
                && !agent.name.trim().is_empty()
                && !agent.system_prompt.trim().is_empty()
        })
        .cloned()
        .collect();
    available_delegate_teammate_entries(&delegable, current_agent_id)
}

fn runtime_available_agent<'a>(
    snapshot: &'a RuntimeOrganizationSnapshot,
    agent_id: &str,
) -> Option<&'a AgentProfile> {
    runtime_agent_by_id(snapshot, agent_id).filter(|agent| runtime_agent_is_available(agent))
}

/// 解析外部（模型或前端）给出的人格引用：先按 id 精确匹配，再退回按名称忽略大小写匹配。
/// 组织清单只向模型展示人格名称，因此委托链路必须同时接受名称。
/// 名称不唯一时不擅自挑选，直接返回错误让调用方改用人格 id。
fn runtime_resolve_agent_ref<'a>(
    snapshot: &'a RuntimeOrganizationSnapshot,
    agent_ref: &str,
) -> Result<&'a AgentProfile, String> {
    let agent_ref = agent_ref.trim();
    if agent_ref.is_empty() {
        return Err("缺少智能体引用".to_string());
    }
    if let Some(agent) = snapshot.agents_by_id.get(agent_ref) {
        return Ok(agent);
    }
    let mut matched = snapshot
        .agents
        .iter()
        .filter(|agent| agent.name.trim().eq_ignore_ascii_case(agent_ref));
    match (matched.next(), matched.next()) {
        (Some(agent), None) => Ok(agent),
        (Some(_), Some(_)) => Err(format!("智能体名称不唯一，请改用智能体 id：{agent_ref}")),
        (None, _) => Err(format!("未找到智能体：{agent_ref}")),
    }
}

#[cfg(test)]
mod runtime_organization_tests {
    use super::*;

    fn agent_profile(id: &str, name: &str) -> AgentProfile {
        AgentProfile {
            short_id: None,
            id: id.to_string(),
            name: name.to_string(),
            system_prompt: String::new(),
            created_at: String::new(),
            updated_at: String::new(),
            avatar_path: None,
            avatar_updated_at: None,
            is_built_in_user: false,
            is_built_in_system: false,
            is_subagent: false,
            private_memory_enabled: false,
            memory_recall_mode: default_agent_memory_recall_mode(),
            scope: "global".to_string(),
            summary: String::new(),
            resident_skill_names: Vec::new(),
            optional_skill_names: Vec::new(),
            include_system_rules: true,
            api_config_ids: Vec::new(),
            api_config_id: String::new(),
            model_failure_fallback_enabled: false,
            permission_control: AgentPermissionControl::default(),
            child_agent_ids: Vec::new(),
            external: None,
        }
    }

    #[test]
    fn available_delegate_teammates_should_exclude_user_system_and_self() {
        let mut user = agent_profile("user-persona", "红豆");
        user.is_built_in_user = true;
        let mut system = agent_profile("system-persona", "系统");
        system.is_built_in_system = true;
        let self_agent = agent_profile("leader", "队长");
        let teammate = agent_profile("deputy-agent", "副手");

        let agents = vec![user, system, self_agent, teammate];
        let entries = available_delegate_teammate_entries(&agents, "leader");

        assert_eq!(entry_names(&entries), vec!["副手".to_string()]);
    }

    /// 外部智能体在名单里带 id：模型只有拿到 id 才能用 targetAgent 点名；内置人格不带。
    #[test]
    fn available_delegate_teammates_should_mark_external_agents_with_id() {
        let source = agent_profile("source", "发起者");
        let internal = agent_profile("internal", "内置队友");
        let mut external = agent_profile("ext-codex", "小码");
        external.external = Some(ExternalAgentSpec {
            backend: "codex".to_string(),
            ..ExternalAgentSpec::default()
        });

        let agents = vec![source, internal, external];
        let entries = available_delegate_teammate_entries(&agents, "source");

        assert_eq!(
            entries,
            vec![
                DelegateTeammateEntry {
                    name: "内置队友".to_string(),
                    external_agent_id: None,
                    subagent: false,
                },
                DelegateTeammateEntry {
                    name: "小码".to_string(),
                    external_agent_id: Some("ext-codex".to_string()),
                    subagent: false,
                },
            ]
        );
    }

    #[test]
    fn available_delegate_teammates_should_keep_agents_order() {
        let agents = vec![
            agent_profile("a", "甲"),
            agent_profile("b", "乙"),
            agent_profile("c", "丙"),
        ];

        let entries = available_delegate_teammate_entries(&agents, "self");

        assert_eq!(
            entry_names(&entries),
            vec!["甲".to_string(), "乙".to_string(), "丙".to_string()]
        );
        assert!(entries.iter().all(|entry| entry.external_agent_id.is_none()));
    }

    #[test]
    fn available_delegate_teammates_should_ignore_organization_relations() {
        // 判据不看 child_agent_ids：队长、队员、无组织关系的人格都是队友。
        let mut leader = agent_profile("leader", "队长");
        leader.child_agent_ids = vec!["member".to_string()];
        let member = agent_profile("member", "队员");
        let stranger = agent_profile("stranger", "外人");

        let agents = vec![leader, member, stranger];

        assert_eq!(
            entry_names(&available_delegate_teammate_entries(&agents, "member")),
            vec!["队长".to_string(), "外人".to_string()]
        );
        assert_eq!(
            entry_names(&available_delegate_teammate_entries(&agents, "leader")),
            vec!["队员".to_string(), "外人".to_string()]
        );
    }

    /// 用途分账：委托上下文只列子智能体与外部智能体；原函数（招募候选）仍列全员。
    /// 两边各钉一条，防止有人图省事把原函数收紧、把招募候选一起砍掉。
    #[test]
    fn delegable_target_entries_should_only_list_subagents_and_external() {
        let source = agent_profile("source", "发起者");
        let support = agent_profile("support", "support");
        let custom = agent_profile("custom-agent", "自定义人格");
        let mut worker = agent_profile("worker-agent", "worker");
        worker.is_subagent = true;
        worker.system_prompt = "执行委托".to_string();
        let mut external = agent_profile("ext-codex", "小码");
        external.external = Some(ExternalAgentSpec {
            backend: "codex".to_string(),
            ..ExternalAgentSpec::default()
        });

        let agents = vec![source, support, custom, worker, external];

        let delegable = available_delegable_target_entries(&agents, "source");
        assert_eq!(
            entry_names(&delegable),
            vec!["worker".to_string(), "小码".to_string()],
            "委托上下文只能列子智能体与外部智能体"
        );

        let recruitable = available_delegate_teammate_entries(&agents, "source");
        assert_eq!(
            entry_names(&recruitable),
            vec![
                "support".to_string(),
                "自定义人格".to_string(),
                "worker".to_string(),
                "小码".to_string()
            ],
            "原函数是招募候选口径，不能顺手收紧"
        );
    }

    /// 草稿态（名字或职责为空）不可被委托：派过去只会得到一个没有提示词的执行者。
    #[test]
    fn draft_subagent_should_be_excluded_from_delegable_targets() {
        let source = agent_profile("source", "发起者");
        let mut named_only = agent_profile("draft-no-prompt", "只有名字");
        named_only.is_subagent = true;
        let mut prompt_only = agent_profile("draft-no-name", "");
        prompt_only.is_subagent = true;
        prompt_only.system_prompt = "职责写了但名字还空着".to_string();
        let mut ready = agent_profile("ready-agent", "写完了");
        ready.is_subagent = true;
        ready.system_prompt = "执行委托".to_string();

        let agents = vec![source, named_only, prompt_only, ready];

        assert_eq!(
            entry_names(&available_delegable_target_entries(&agents, "source")),
            vec!["写完了".to_string()],
            "名字与职责都写好的子智能体才进可委托名单"
        );
    }

    fn entry_names(entries: &[DelegateTeammateEntry]) -> Vec<String> {
        entries.iter().map(|entry| entry.name.clone()).collect()
    }

    fn snapshot_with(agents: Vec<AgentProfile>) -> RuntimeOrganizationSnapshot {
        let agents_by_id = agents
            .iter()
            .map(|agent| (agent.id.clone(), agent.clone()))
            .collect::<std::collections::HashMap<_, _>>();
        RuntimeOrganizationSnapshot {
            config: AppConfig::default(),
            agents,
            agents_by_id,
        }
    }

    #[test]
    fn resolve_agent_ref_should_match_id_and_name() {
        let snapshot = snapshot_with(vec![
            agent_profile("deputy-agent", "副手"),
            agent_profile("hr", "HR"),
        ]);
        assert_eq!(
            runtime_resolve_agent_ref(&snapshot, "deputy-agent")
                .map(|agent| agent.id.as_str()),
            Ok("deputy-agent")
        );
        assert_eq!(
            runtime_resolve_agent_ref(&snapshot, "  副手 ").map(|agent| agent.id.as_str()),
            Ok("deputy-agent")
        );
        assert_eq!(
            runtime_resolve_agent_ref(&snapshot, "hr").map(|agent| agent.id.as_str()),
            Ok("hr")
        );
        assert_eq!(
            runtime_resolve_agent_ref(&snapshot, "HR").map(|agent| agent.id.as_str()),
            Ok("hr")
        );
    }

    #[test]
    fn resolve_agent_ref_should_reject_ambiguous_name_and_unknown_ref() {
        let snapshot = snapshot_with(vec![
            agent_profile("worker-a", "整理员"),
            agent_profile("worker-b", "整理员"),
        ]);
        let ambiguous = runtime_resolve_agent_ref(&snapshot, "整理员").unwrap_err();
        assert!(ambiguous.contains("名称不唯一"), "unexpected: {ambiguous}");
        assert!(runtime_resolve_agent_ref(&snapshot, "worker-a").is_ok());
        let missing = runtime_resolve_agent_ref(&snapshot, "不存在").unwrap_err();
        assert!(missing.contains("未找到智能体"), "unexpected: {missing}");
        assert!(runtime_resolve_agent_ref(&snapshot, "   ").is_err());
    }
}