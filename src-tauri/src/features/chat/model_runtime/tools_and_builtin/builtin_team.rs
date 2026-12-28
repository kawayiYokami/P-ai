// ==================== 会话队伍（team） ====================
//
// 队伍 = 一个普通会话（队长）+ 它的若干追问会话（队员）。
// - 队长工具：team_info / team_recruit（均只看队长身份） / team_send（看名册）
//   / team_model（查推荐列表、把某个模型推给队员）
// - 队员工具：team_report
// 名册落队长会话的 team 字段，成员身份落队员会话自己的 team 字段；两处同写、以队长为准。
// 通讯一律以系统身份投递到目标会话：引导或排队由发信方选择。

const TEAM_LEADER_TOOL_NAMES: [&str; 10] = [
    "team_info",
    "team_candidates",
    "team_recruit",
    "team_send",
    "team_read",
    "team_model",
    "team_dismiss_member",
    "kanban_list",
    "kanban_upsert",
    "kanban_set_plan",
];
const TEAM_MEMBER_TOOL_NAME: &str = "team_report";
const TEAM_MESSAGE_KIND: &str = "team_message";

#[cfg(test)]
thread_local! {
    /// 仅测试用：让下一次建队员直接失败，用来验证「新建人格后招募失败」的回滚路径。
    static TEAM_CREATE_MEMBER_FAIL_ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 兜底汇报扫锚点之后新增消息的条数上限：一次队长指示之后的产出不会比这更长。
const TEAM_STOP_REPORT_SCAN_LIMIT: usize = 100;
pub(crate) const TEAM_NOTICE_KIND: &str = "team_notice";
/// 邮件标题的字符上限：超长不报错，截到上限。
/// 标题现在同时是正文第一行（`# 标题`）与 `team_read` 单列返回的标题字段，两处都不该太长。
const TEAM_MAIL_TITLE_MAX_CHARS: usize = 40;
/// `team_read` 的条数：默认只读最近一条，上限 10。
/// 上限是防后门用的——没有它，这条轻量路径就能被大 limit 用成整读入口。
const TEAM_READ_LIMIT_DEFAULT: usize = 1;
const TEAM_READ_LIMIT_MAX: usize = 10;
/// 单条消息摘要的字符上限：返回值是摘要，不是正文搬运。
const TEAM_READ_SUMMARY_MAX_CHARS: usize = 200;
/// 补读的扫描上限。队员会话尾部常是一长串工具调用，没有上限时补读会一路翻到会话起点，
/// 那就等于把这条轻量路径变成整读。
const TEAM_READ_SCAN_MAX_MESSAGES: usize = 60;

// 队伍三份指引，各写各的：队长通用段与远程私聊补充段，都在每轮拼系统提示时注入；
// 队员那份同样走系统提示注入块。三份都不进会话消息历史——写成消息会被压缩摘要顶掉。
//
// 钉死的一对行为，两条必须同时成立，缺一条即视为违反设计：
//   一、委托不设只读限制：它拿到的工具集与常规子会话一致，能编辑文件。
//   二、只读边界只写在队长指引的「派活」一段：靠指引执行，不靠能力裁剪。
// 给委托加只读权限就破了第一条；从队长指引里删掉那段就破了第二条。
// 两者都属改设计，不属于改实现，动手前必须先向用户确认。
const TEAM_LEADER_RULE_MD: &str =
    include_str!("../../../../../resources/prompts/team-leader-rule.md");
const TEAM_LEADER_RULE_REMOTE_MD: &str =
    include_str!("../../../../../resources/prompts/team-leader-rule-remote.md");
const TEAM_MEMBER_GUIDE_MD: &str =
    include_str!("../../../../../resources/prompts/team-member-guide.md");
/// 现场新建人格、调用方又没给 persona 时的缺省提示词。
/// 占位文件名，待最终通用队员提示词交付后替换，内容只改资源文件。
const TEAM_DEFAULT_PERSONA_MD: &str =
    include_str!("../../../../../resources/prompts/default-teammate.md");

fn team_session_conversation_id(session_id: &str) -> Result<String, String> {
    delegate_session_conversation_id(session_id)
        .ok_or_else(|| "队伍工具缺少 conversation_id".to_string())
}

/// 会话绑定的远程联系人类型：按 bound_conversation_id 反查联系人，与轮次出站源
/// （remote_im_auto_send_source_for_contact_conversation）走同一趟数据、同一个判据键。
fn remote_contact_type_for_bound_conversation(
    state: &AppState,
    conversation_id: &str,
) -> Option<String> {
    state_service_list_remote_im_contacts(state, None)
        .ok()?
        .iter()
        .find(|contact| {
            contact
                .bound_conversation_id
                .as_deref()
                .map(str::trim)
                == Some(conversation_id.trim())
        })
        .map(|contact| contact.remote_contact_type.trim().to_string())
}

/// 队长指导注入块：能拥有名册且非队员身份的会话每轮注入，所有队长共用一份通用段。
pub(crate) fn team_leader_prompt_rule_block(
    state: &AppState,
    conversation: &Conversation,
) -> Option<String> {
    team_leader_prompt_rule_block_for_conversation_id(
        state,
        conversation.id.trim(),
        conversation_is_remote_im_contact(conversation),
    )
}

/// 同上，但只认会话 id：给手里没有 `Conversation` 对象、只有 id 的调用方（MCP 端点）。
/// 是否远程联系人的判定由调用方按会话元数据给出，两条入口共用同一份正文与门控。
pub(crate) fn team_leader_prompt_rule_block_for_conversation_id(
    state: &AppState,
    conversation_id: &str,
    is_remote_im_contact: bool,
) -> Option<String> {
    let meta = conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .ok()?;
    if meta.team.membership.is_some() {
        return None;
    }
    if !conversation_meta_can_own_team_roster(state, &meta) {
        return None;
    }
    // 远程私聊会话每句话都会原文送到用户手机，追加成本段；本地会话不含该段。
    let body = if is_remote_im_contact {
        format!(
            "{}\n\n{}",
            TEAM_LEADER_RULE_MD.trim(),
            TEAM_LEADER_RULE_REMOTE_MD.trim()
        )
    } else {
        TEAM_LEADER_RULE_MD.trim().to_string()
    };
    Some(prompt_xml_block("team leader rule", body))
}

/// 队员指导注入块：带队员身份的会话每轮注入，与队长块互斥。
/// 角色与职责只从会话自己的 membership 取——身份只有一处来源，不另传参数。
/// 走系统提示而不是会话消息：写成消息会进压缩摘要，摘要一滚规则就丢了。
pub(crate) fn team_member_prompt_rule_block(
    state: &AppState,
    conversation: &Conversation,
) -> Option<String> {
    team_member_prompt_rule_block_for_conversation_id(state, conversation.id.trim())
}

/// 同上，但只认会话 id：给手里没有 `Conversation` 对象、只有 id 的调用方（MCP 端点）。
pub(crate) fn team_member_prompt_rule_block_for_conversation_id(
    state: &AppState,
    conversation_id: &str,
) -> Option<String> {
    let meta = conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .ok()?;
    let membership = meta.team.membership.as_ref()?;
    let role = team_membership_display_name(state, membership);
    if role.trim().is_empty() {
        return None;
    }
    let duty = membership.duty.trim();
    let mut head = format!("## 你在队伍里的身份\n\n- 智能体：{role}");
    if !duty.is_empty() {
        head.push_str(&format!("\n- 职责：{duty}"));
    }
    let body = format!("{head}\n\n---\n\n{}", TEAM_MEMBER_GUIDE_MD.trim());
    Some(prompt_xml_block("team member rule", body))
}

/// 讨论会话的目标主会话：普通讨论会话（side_chat、无队员身份）且父会话是本地主会话。
/// 秘书会话的父会话是远程联系人会话，在这里被排除——讨论结论不往联系人会话投。
/// 父会话已归档时同样排除：结论投不进已归档会话，工具不许报假成功（口径同名册判据的 archived_at）。
pub(crate) fn discussion_parent_from_meta(
    state: &AppState,
    meta: &ConversationMetaView,
) -> Option<String> {
    if meta.conversation_kind.trim() != CONVERSATION_KIND_SIDE_CHAT {
        return None;
    }
    if meta.team.membership.is_some() {
        return None;
    }
    let parent_id = meta.parent_conversation_id.as_deref()?.trim();
    if parent_id.is_empty() {
        return None;
    }
    let parent = conversation_service_v2()
        .get_conversation_meta(state, parent_id)
        .ok()?;
    if parent.conversation_kind.trim() != CONVERSATION_KIND_CHAT {
        return None;
    }
    if parent.archived_at.is_some() {
        return None;
    }
    Some(parent_id.to_string())
}

/// 按工具会话键取讨论会话的目标主会话_id。装配门控与执行共用这一份判定。
pub(crate) fn discussion_parent_for_session(
    state: &AppState,
    session_id: &str,
) -> Option<String> {
    let conversation_id = team_session_conversation_id(session_id).ok()?;
    let meta = conversation_service_v2()
        .get_conversation_meta(state, &conversation_id)
        .ok()?;
    discussion_parent_from_meta(state, &meta)
}



/// 能不能拥有队伍名册：前台普通会话、非草稿、未归档；远程联系人仅私聊。
/// 这是队伍策略（权限边界），不是「本地会话」运行时事实；放开或收紧队长范围只改这里。
/// 队员身份（membership）判定刻意留在调用方：执行期要给出「这是队员会话」的具体报错，
/// 装配期要 Leader/Member/None 角色，塞进本判定就得返回三态枚举。
pub(crate) fn conversation_meta_can_own_team_roster(
    state: &AppState,
    meta: &ConversationMetaView,
) -> bool {
    // 归档的事实标记是 archived_at（归档动作只写它，不改 status）；草稿走 is_draft。
    if meta.is_draft || meta.archived_at.is_some() {
        return false;
    }
    match meta.conversation_kind.trim() {
        CONVERSATION_KIND_CHAT => true,
        // 私聊与群聊的绑定会话都是 remote_im_contact，靠 remote_contact_type 区分：仅私聊可当队长。
        CONVERSATION_KIND_REMOTE_IM_CONTACT => {
            remote_contact_type_for_bound_conversation(state, &meta.id)
                .as_deref()
                .map(|value| value.eq_ignore_ascii_case("private"))
                .unwrap_or(false)
        }
        // side_chat（追问，含已请离的前队员）、delegate、system_notification 与未知 kind
        // 一律拒绝：这是名册权限，默认不放行。
        _ => false,
    }
}

/// 队长会话底座：能拥有名册、且自己不是别人的队员，不看名册内容。
/// team_info 走这里常驻；招募与名册操作在此基础上再加各自门控。
fn team_leader_session_meta(state: &AppState, session_id: &str) -> Result<ConversationMetaView, String> {
    let conversation_id = team_session_conversation_id(session_id)?;
    let meta = conversation_service_v2().get_conversation_meta(state, &conversation_id)?;
    if meta.team.membership.is_some() {
        return Err("这是队员会话，不能使用队长的队伍工具；要汇报请用 team_report".to_string());
    }
    if !conversation_meta_can_own_team_roster(state, &meta) {
        return Err("只有未归档的普通会话或远程私聊可以作为队长使用队伍工具".to_string());
    }
    Ok(meta)
}

/// 名册操作入口（send）：只看有没有在队队员。
fn team_leader_meta_for_roster(state: &AppState, session_id: &str) -> Result<ConversationMetaView, String> {
    let meta = team_leader_session_meta(state, session_id)?;
    if !team_has_active_member(&meta.team) {
        return Err("队伍里还没有在队队员：先用 team_recruit 招人".to_string());
    }
    Ok(meta)
}

/// 当前会话作为队员的身份。
fn team_member_meta(
    state: &AppState,
    session_id: &str,
) -> Result<(ConversationMetaView, TeamMembership), String> {
    let conversation_id = team_session_conversation_id(session_id)?;
    let meta = conversation_service_v2().get_conversation_meta(state, &conversation_id)?;
    let membership = meta
        .team
        .membership
        .clone()
        .ok_or_else(|| "当前会话不是队员，没有可以向队长汇报的身份".to_string())?;
    // 归档的事实标记是 archived_at（归档动作只写它，不改 status），与队长门禁同判据。
    if meta.archived_at.is_some() {
        return Err("会话已归档，不能再向队长汇报".to_string());
    }
    Ok((meta, membership))
}

/// 按角色解析人格：填人格名优先，也接受人格 id。同名人格不止一条时要求用人格 id 指定。
fn team_resolve_persona<'a>(
    snapshot: &'a RuntimeOrganizationSnapshot,
    role: &str,
) -> Result<&'a AgentProfile, String> {
    let role = role.trim();
    if role.is_empty() {
        return Err("role 不能为空：填队员的智能体名".to_string());
    }
    if let Some(agent) = snapshot
        .agents
        .iter()
        .find(|agent| agent.id.trim() == role)
    {
        return Ok(agent);
    }
    let named = snapshot
        .agents
        .iter()
        .filter(|agent| agent.name.trim() == role)
        .collect::<Vec<_>>();
    match named.len() {
        0 => {
            // 输错名就把整份人格名单摆出来：人格没有几个，
            // 让调用方自己去猜「最像的那个」既不准也没必要。
            let mut available = Vec::<String>::new();
            for agent in snapshot.agents.iter() {
                if agent.is_built_in_user || agent.is_built_in_system {
                    continue;
                }
                let name = agent.name.trim();
                if !name.is_empty() && !available.iter().any(|item| item == name) {
                    available.push(name.to_string());
                }
            }
            if available.is_empty() {
                return Err(format!(
                    "没有「{role}」这个智能体，现在也没有可用的智能体：先用 config 工具建一个"
                ));
            }
            Err(format!(
                "没有「{role}」这个智能体。可用的智能体：{}",
                available.join("、")
            ))
        }
        1 => Ok(named[0]),
        count => Err(format!(
            "有 {count} 个智能体都叫「{role}」；请改用其中一个智能体 id 指定"
        )),
    }
}

/// 名字编辑距离：只用短名字比较，按 Unicode 字符计算。
fn team_name_edit_distance(left: &[char], right: &[char]) -> usize {
    let mut previous = (0..=right.len()).collect::<Vec<_>>();
    for (left_index, left_char) in left.iter().enumerate() {
        let mut current = vec![left_index + 1];
        for (right_index, right_char) in right.iter().enumerate() {
            let substitution = previous[right_index] + usize::from(left_char != right_char);
            current.push(
                (previous[right_index + 1] + 1)
                    .min(current[right_index] + 1)
                    .min(substitution),
            );
        }
        previous = current;
    }
    previous[right.len()]
}

/// 人格简介的第一句：只截取配置里已有的文本，不补写内容。
fn team_summary_first_sentence(summary: &str) -> String {
    let summary = summary.trim();
    if summary.is_empty() {
        return String::new();
    }
    let mut end = summary.len();
    for (index, ch) in summary.char_indices() {
        if matches!(ch, '。' | '！' | '？' | '!' | '?' | '\n') {
            end = index + ch.len_utf8();
            break;
        }
    }
    let sentence = summary[..end].trim();
    let mut chars = sentence.chars();
    let head = chars.by_ref().take(60).collect::<String>();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// 未精确命中时的相近候选：返回（人格、匹配方式、接近度分）。分越小越像，同分按名字排序。
///
/// 相似不等于命中：调用方必须先让模型确认名字再重发，不能拿它直接招，
/// 更不能因为「有点像」就现场造一个名字相近的新人格，否则同一职责会越造越多。
fn team_similar_agents<'a>(
    snapshot: &'a RuntimeOrganizationSnapshot,
    role: &str,
) -> Vec<(&'a AgentProfile, &'static str, u32)> {
    let role_trimmed = role.trim();
    let role_lower = role_trimmed.to_lowercase();
    let role_chars = role_lower.chars().collect::<Vec<_>>();
    let mut found = Vec::<(&AgentProfile, &'static str, u32)>::new();
    let mut seen = std::collections::HashSet::<String>::new();
    for agent in snapshot.agents.iter() {
        if agent.is_built_in_user || agent.is_built_in_system {
            continue;
        }
        let name = agent.name.trim();
        if name.is_empty() || name == role_trimmed || !seen.insert(name.to_string()) {
            continue;
        }
        let name_lower = name.to_lowercase();
        let name_chars = name_lower.chars().collect::<Vec<_>>();
        let min_chars = role_chars.len().min(name_chars.len());
        // 包含关系先判：它比「差一个字」更能说明调用方想指的是谁。
        let kind_and_score = if min_chars >= 2
            && (name_lower.contains(&role_lower) || role_lower.contains(&name_lower))
        {
            Some(("包含关系", 10 + role_chars.len().max(name_chars.len()) - min_chars))
        } else {
            let distance = team_name_edit_distance(&role_chars, &name_chars);
            if distance == 0 {
                Some(("名字近似", 0))
            } else if distance == 1 {
                Some(("名字近似", 1))
            } else {
                None
            }
        };
        if let Some((kind, score)) = kind_and_score {
            found.push((agent, kind, score as u32));
        }
    }
    found.sort_by(|left, right| {
        left.2
            .cmp(&right.2)
            .then_with(|| left.0.name.trim().cmp(right.0.name.trim()))
    });
    found
}

/// 招募前置校验：队长不能把自己招成队员。
///
/// 同一智能体可以在队里有多名队员（各自独立的追问会话，靠全队编号在名册里区分），
/// 不再限制「一人一席」。这里唯一的拦截是队长本人：队长的人格已经占着这个会话，
/// 再把同人格招成队员只会让寻址（裸人格名）和汇报署名分不清谁是对谁。
fn team_ensure_can_recruit(
    leader: &ConversationMetaView,
    persona_id: &str,
    persona_name: &str,
) -> Result<(), String> {
    let persona_id = persona_id.trim();
    if !persona_id.is_empty() && leader.agent_id.trim() == persona_id {
        return Err(format!(
            "当前会话即为「{persona_name}」，队长不能招募自己，未创建新会话；请改选其他智能体，或在当前会话直接执行。"
        ));
    }
    Ok(())
}


/// 名册里有没有在队队员：send 与挂载共用，只看这个，不看招募开关。
fn team_has_active_member(team: &TeamState) -> bool {
    team.members
        .iter()
        .any(|member| member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE)
}

// ==================== 角色：队员的对外身份 ====================
//
// 同一个智能体可以在同一支队伍里有多名队员。对外名字按「全队编号」加后缀：
// 每名队员从第 1 名起就有号（`李工 #1`、`worker #2`……），请离后编号原样保留、不复用。
// 编号在名册里就是 `number` 本身（全队单调递增、不回收）；身份主键始终是队员会话的 `conversation_id`。

/// 人格名表：agent_id → 人格显示名。一次工具调用只读一次人格快照，队员逐个查表。
struct TeamPersonaNames(Vec<(String, String)>);

impl TeamPersonaNames {
    fn load(state: &AppState) -> Self {
        match load_runtime_organization_snapshot(state) {
            Ok(snapshot) => Self(
                snapshot
                    .agents
                    .iter()
                    .filter(|agent| !agent.name.trim().is_empty())
                    .map(|agent| {
                        (
                            agent.id.trim().to_string(),
                            agent.name.trim().to_string(),
                        )
                    })
                    .collect(),
            ),
            Err(err) => {
                runtime_log_warn(format!(
                    "[工具] 跳过 任务=读取智能体名 原因=快照读取失败 错误={err}"
                ));
                Self(Vec::new())
            }
        }
    }

    fn name_of(&self, agent_id: &str) -> Option<&str> {
        let agent_id = agent_id.trim();
        if agent_id.is_empty() {
            return None;
        }
        self.0
            .iter()
            .find(|(id, _)| id == agent_id)
            .map(|(_, name)| name.as_str())
    }
}

/// 历史数据把编号写进了名字（「3 号 · worker」）。编号不再对外，
/// 读出来时去掉这个前缀即可，库里的原值不动——不做数据迁移。
fn strip_legacy_member_number_prefix(name: &str) -> String {
    let text = name.trim();
    let Some((head, tail)) = text.split_once('·') else {
        return text.to_string();
    };
    let Some(number) = head.trim().strip_suffix('号') else {
        return text.to_string();
    };
    let number = number.trim();
    let tail = tail.trim();
    if number.is_empty() || tail.is_empty() || !number.chars().all(|value| value.is_ascii_digit()) {
        return text.to_string();
    }
    tail.to_string()
}

/// 按人格基名和全队编号拼对外名字：第 1 名起就带编号（`worker-1`）。
/// number=0（未分配的占位/残缺条目）不拼后缀，只有裸人格名。
fn team_display_name_with_number(base_name: &str, number: u32) -> String {
    let base_name = base_name.trim();
    if number == 0 {
        base_name.to_string()
    } else {
        format!("{base_name}-{number}")
    }
}

/// 落库显示名去掉我们追加过的「 #N」或「-N」，还原成人格基名。
/// 存量条目的 display_name 是按 per-agent `seq` 写的（如 `worker #1`），
/// 跟当前全队 `number` 对不上时也不能原样拼，避免 `worker-1 #2` 双编号：
/// 只要尾部是「 #纯数字」，就剥掉它，显示层会按当前 number 重新拼
/// （`display_name` 只在招募时写过，只是渲染缓存，用户没法在名册里编辑它）。
fn team_display_base_name(member: &TeamMemberEntry) -> String {
    let stored = member.display_name.trim();
    if stored.is_empty() {
        return strip_legacy_member_number_prefix(&member.name);
    }
    if let Some((base, suffix)) = stored.rsplit_once('#') {
        let suffix = suffix.trim();
        if !base.trim().is_empty()
            && !suffix.is_empty()
            && suffix.chars().all(|c| c.is_ascii_digit())
        {
            return base.trim().to_string();
        }
    }
    if member.number > 0 {
        let suffix = format!("-{}", member.number);
        if let Some(base) = stored.strip_suffix(&suffix) {
            if !base.trim().is_empty() {
                return base.trim().to_string();
            }
        }
    }
    stored.to_string()
}

/// 名册条目的对外显示名：全队编号在招募时就定死、永不改变，所以任何一名在队
/// 队员（含刚被请离的历史条目，按规则读时重拼）都显示 `人格名-number`。
/// number=0 的占位条目没有编号，只显示裸人格名。只改显示，不回写库。
fn team_member_display_name(member: &TeamMemberEntry) -> String {
    team_display_name_with_number(&team_display_base_name(member), member.number)
}

/// 队员会话视角的显示名：按 membership 回队长名册找条目，走统一渲染；
/// 名册里翻不到（历史/异常）时按自己的全队编号拼裸名（membership.number 本就随招募定死）。
fn team_membership_display_name(
    state: &AppState,
    membership: &TeamMembership,
) -> String {
    let leader_id = membership.leader_conversation_id.trim();
    if !leader_id.is_empty() {
        if let Ok(leader) = conversation_service_v2().get_conversation_meta(state, leader_id) {
            if let Some(member) = leader
                .team
                .members
                .iter()
                .find(|member| member.number == membership.number)
            {
                return team_member_display_name(member);
            }
        }
    }
    let base = strip_legacy_member_number_prefix(&membership.name);
    if base.trim().is_empty() {
        return String::new();
    }
    team_display_name_with_number(&base, membership.number)
}

/// 队员会话当前挂的人格：名册条目优先读落库的 agent_id，旧数据再查会话。
fn team_member_agent_id(state: &AppState, member: &TeamMemberEntry) -> String {
    let stored = member.agent_id.trim();
    if !stored.is_empty() {
        return stored.to_string();
    }
    let conversation_id = member.conversation_id.trim();
    if conversation_id.is_empty() {
        return String::new();
    }
    conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .map(|meta| meta.agent_id.trim().to_string())
        .unwrap_or_default()
}

/// 角色名：人格名优先；人格已被删除时退回名册里的名字（去编号前缀）。
fn team_role_name(persona_names: &TeamPersonaNames, agent_id: &str, stored_name: &str) -> String {
    persona_names
        .name_of(agent_id)
        .map(str::to_string)
        .unwrap_or_else(|| strip_legacy_member_number_prefix(stored_name))
}

/// 裸编号（`2` 或 `#2`）不能单独当寻址用：不知道是哪个智能体的第 2 个。
fn team_role_is_bare_number(role: &str) -> bool {
    let text = role.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    !digits.is_empty() && digits.chars().all(|value| value.is_ascii_digit())
}

fn team_ambiguity_error(candidates: &[(String, String)], role: &str) -> String {
    let list = candidates
        .iter()
        .map(|(display, conversation_id)| format!("{display}（{conversation_id}）"))
        .collect::<Vec<_>>()
        .join("、");
    format!(
        "当前有 {} 名在队队员匹配「{role}」（{list}），存在歧义且未执行任何操作；请改用完整显示名或 conversation_id 精确指定一名。",
        candidates.len()
    )
}

/// 按名字定位在队队员。解析顺序：
/// 1. `conversation_id`（含数字短号）精确命中；
/// 2. 全队编号简写（`#2` / `2`）：全队唯一，命中即返回；
/// 3. 完整显示名（`worker #2`）精确命中；
/// 4. `agent_id` 或裸人格名：仅当队内该智能体只有一名在队实例时生效，多个实例判歧义、回候选，不猜。
fn team_find_active_member_by_role(
    state: &AppState,
    team: &TeamState,
    persona_names: &TeamPersonaNames,
    role: &str,
    conversation_id: Option<&str>,
) -> Result<TeamMemberEntry, String> {
    let role = role.trim();
    let conversation_id = conversation_id.map(str::trim).unwrap_or_default();
    let active = team
        .members
        .iter()
        .filter(|member| member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE)
        .collect::<Vec<_>>();
    if !conversation_id.is_empty() {
        let resolved = resolve_conversation_id_reference(state, conversation_id)
            .ok()
            .flatten()
            .unwrap_or_else(|| conversation_id.to_string());
        return active
            .into_iter()
            .find(|member| member.conversation_id.trim() == resolved.trim())
            .cloned()
            .ok_or_else(|| {
                format!("会话 {conversation_id} 不在当前在队名册中，未执行任何操作；请先调用 team_info 查看最新在队名册与 conversationId 后重试。")
            });
    }
    if role.is_empty() {
        return Err(
            "缺少队员标识，未执行任何操作；请传入队员显示名（如 worker #2）、conversationId，或在唯一匹配时传入智能体名/ID。".to_string(),
        );
    }
    // 裸编号（如「#2」/「2」）是全队编号的简写：全队编号唯一，命中即返回。
    // 已请离的号不在 active 里，既找不到回路也不冒认。
    if team_role_is_bare_number(role) {
        let digits = role.trim().strip_prefix('#').unwrap_or(role.trim());
        if let Ok(wanted) = digits.parse::<u32>() {
            return active
                .into_iter()
                .find(|member| member.number == wanted)
                .cloned()
                .ok_or_else(|| {
                    format!(
                        "{wanted} 号队员不在当前在队名册中，未执行任何操作；请先调用 team_info 核对在队编号与状态。"
                    )
                });
        }
        return Err(format!(
            "编号「{role}」无法解析为有效数字，未执行任何操作；请改用完整显示名（如 worker #2）或 team_info 返回的 conversationId。"
        ));
    }

    // 每个在队队员一次算出三个可匹配的键：显示名、裸人格名、人格 id。
    let rows = active
        .into_iter()
        .map(|member| {
            let agent_id = team_member_agent_id(state, member);
            let base = team_role_name(persona_names, &agent_id, &member.name);
            let display = team_member_display_name(member);
            (member.clone(), display, base, agent_id)
        })
        .collect::<Vec<_>>();
    let row_hits =
        |predicate: &dyn Fn(&(TeamMemberEntry, String, String, String)) -> bool| -> Vec<usize> {
            rows.iter()
                .enumerate()
                .filter(|(_, row)| predicate(row))
                .map(|(index, _)| index)
                .collect()
        };
    let candidates_of = |indices: &[usize]| -> Vec<(String, String)> {
        indices
            .iter()
            .map(|&index| {
                (
                    rows[index].1.clone(),
                    rows[index].0.conversation_id.trim().to_string(),
                )
            })
            .collect()
    };

    // 裸人格名/agent 名在有多个实例时必须判歧义，即使第 1 个的显示名恰好等于它。
    let base_hits = row_hits(&|(_, _, base, _)| base.as_str() == role);
    if base_hits.len() > 1 {
        return Err(team_ambiguity_error(&candidates_of(&base_hits), role));
    }
    let display_hits = row_hits(&|(_, display, _, _)| display.as_str() == role);
    match display_hits.len() {
        1 => return Ok(rows[display_hits[0]].0.clone()),
        count if count > 1 => {
            return Err(team_ambiguity_error(&candidates_of(&display_hits), role));
        }
        _ => {}
    }
    let agent_hits = row_hits(&|(_, _, _, agent_id)| agent_id.as_str() == role);
    match agent_hits.len() {
        1 => return Ok(rows[agent_hits[0]].0.clone()),
        count if count > 1 => {
            return Err(team_ambiguity_error(&candidates_of(&agent_hits), role));
        }
        _ => {}
    }
    if base_hits.len() == 1 {
        return Ok(rows[base_hits[0]].0.clone());
    }

    // 一个都没对上：把名册整个摆出来，别让调用方再调一次 team_info。
    let mut roster_names = Vec::<String>::new();
    for (_, display, _, _) in &rows {
        if !display.trim().is_empty() && !roster_names.iter().any(|item| item == display) {
            roster_names.push(display.clone());
        }
    }
    if roster_names.is_empty() {
        return Err("队伍里还没有在队队员：先用 team_recruit 招人".to_string());
    }
    Err(format!(
        "队伍里没有「{role}」这名队员。名册上只有：{}",
        roster_names.join("、")
    ))
}


fn team_leader_mount_flags(state: &AppState, session_id: &str) -> Option<()> {
    let conversation_id = team_session_conversation_id(session_id).ok()?;
    team_leader_mount_for_conversation(state, &conversation_id)
}

/// 队长挂载位的判定本体，按会话 id 直接查一次 meta。
///
/// 工具装配（`team_leader_mount_flags`）与技能装配（[`conversation_is_team_leader`]）共用这一份：
/// 托管技能要按会话角色去留，若技能层另写一份判定，「成员已离队但名册还在」这类边界上
/// 两处会分叉——工具当他是队员、技能当他是队长，同一轮里自相矛盾。
fn team_leader_mount_for_conversation(
    state: &AppState,
    conversation_id: &str,
) -> Option<()> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return None;
    }
    let meta = conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .ok()?;
    if meta.team.membership.is_some() {
        return None;
    }
    if !conversation_meta_can_own_team_roster(state, &meta) {
        return None;
    }
    Some(())
}

/// 这条会话是不是队长会话。托管技能的注入条件用这一个判据。
///
/// 只看名册权限与成员身份，不看名册内容：队长名下还没有队员时，也仍然是队长会话。
pub(crate) fn conversation_is_team_leader(state: &AppState, conversation_id: &str) -> bool {
    team_leader_mount_for_conversation(state, conversation_id).is_some()
}

/// 工具装配用的角色判定：队长（普通会话，不看开关与名册）/ 队员（带成员身份的追问）/ 都不是。
/// 开关与名册的细粒度过滤在装配处按 team_leader_mount_flags 再做。
fn team_role_for_session(state: &AppState, session_id: &str) -> TeamToolRole {
    let Ok(conversation_id) = team_session_conversation_id(session_id) else {
        return TeamToolRole::None;
    };
    let Ok(meta) = conversation_service_v2().get_conversation_meta(state, &conversation_id) else {
        return TeamToolRole::None;
    };
    if meta.team.membership.is_some() {
        return TeamToolRole::Member;
    }
    if conversation_meta_can_own_team_roster(state, &meta) {
        return TeamToolRole::Leader;
    }
    TeamToolRole::None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TeamToolRole {
    Leader,
    Member,
    None,
}

/// 建好一名队员后的结果，招募工具与预创建共用。
/// number 只给内部收尾（回滚、日志）用，不进入任何工具返回值。
struct TeamCreatedMember {
    role: String,
    display_name: String,
    conversation_id: String,
}

fn team_tool_is_leader_tool(name: &str) -> bool {
    TEAM_LEADER_TOOL_NAMES.contains(&name)
}

/// 议题看板只在本地主会话挂载。
/// 队长身份比看板宽：远程私聊会话也能当队长，但它没有本地看板，
/// 挂上去只会让模型调用后吃一个「只能在主会话使用」的错误。
pub(crate) fn team_session_allows_kanban(state: &AppState, session_id: &str) -> bool {
    let Ok(conversation_id) = team_session_conversation_id(session_id) else {
        return false;
    };
    let Ok(meta) = conversation_service_v2().get_conversation_meta(state, &conversation_id) else {
        return false;
    };
    meta.conversation_kind.trim() == CONVERSATION_KIND_CHAT
        && !meta.is_remote_im_contact
        && !meta.is_delegate
        && !meta.is_draft
        && meta.archived_at.is_none()
}

/// 队伍消息的发信方：署名与发件人本人格。谁发的由 speaker_agent_id 与 provider_meta.teamName
/// 承载，正文不重复署名；这里只补人格名与发件人本人格，不另存角色标记。
pub(crate) struct TeamMessageSender {
    /// 发信方角色名（人格名）；系统口径的通知为空。
    pub(crate) name: String,
    /// 发件人本人格。邮件必须由人本人发出，只有通知类才留空走系统人格。
    pub(crate) agent_id: Option<String>,
}

/// 队伍邮件的头：标题。
/// 邮件与通知的分别就在这个结构有没有值——没有它的是通知，有它的是邮件。
struct TeamMailHeader {
    title: String,
}

/// 标题超长不报错，截到上限。截断处补省略号，
/// 既让模型看得出没被原样采用，正文里也不像写漏了。
fn team_mail_title(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut chars = trimmed.chars();
    let head: String = chars.by_ref().take(TEAM_MAIL_TITLE_MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// 团队来件正文前置一行署名。
///
/// 折叠体展开要能看到这封信是谁发的；署名用对外显示名，外部智能体带 `#N`，
/// 同 agent 多实例在正文里也能分清。
fn team_body_with_sender(display_name: &str, body: &str) -> String {
    let display_name = display_name.trim();
    let body = body.trim();
    if display_name.is_empty() {
        return body.to_string();
    }
    if body.is_empty() {
        return format!("发件人：{display_name}");
    }
    format!("发件人：{display_name}\n\n{body}")
}

pub(crate) fn team_system_message(
    text: String,
    message_kind: &str,
    sender: TeamMessageSender,
    mail: Option<TeamMailHeader>,
) -> ChatMessage {
    let mut provider_meta = serde_json::json!({
        "messageKind": message_kind,
        "teamMessage": true,
    });
    if !sender.name.trim().is_empty() {
        provider_meta["teamName"] = serde_json::json!(sender.name.trim());
    }
    // 邮件正文由服务端拼成一整段 markdown：标题进 <summary>，正文在折叠体内。
    // 默认收起：标题在外面、内容点开看，收起态也要能一眼读到标题说清了什么。
    // 写法与系统提醒共用同一份，正文里自带的结构标签会先被中和，队员写的正文撑不破外层。
    // 标题同时单列进 meta，供 team_read 回报时不重复搬运正文。
    let text = match mail {
        Some(mail) => {
            provider_meta["teamMailTitle"] = serde_json::json!(mail.title.trim());
            format_fold_block(mail.title.trim(), &text, false)
        }
        None => text,
    };
    ChatMessage {
        id: Uuid::new_v4().to_string(),
        role: "assistant".to_string(),
        created_at: now_iso(),
        // 邮件由发件人本人格署名；只有通知类留空，走系统人格。
        speaker_agent_id: Some(
            sender
                .agent_id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .unwrap_or(SYSTEM_PERSONA_ID)
                .to_string(),
        ),
        parts: vec![MessagePart::Text {
            text,
            reasoning_content: None,
        }],
        extra_text_blocks: Vec::new(),
        provider_meta: Some(provider_meta),
        tool_call: None,
        mcp_call: None,
        meme_annotations: None,
    }
}

/// 队伍消息是否需要助手立刻作出反应。
///
/// 判据取消息类别，不取目标会话类型——按会话类型判断会让远端会话行为分叉。
/// `team_notice` 是状态留痕（「队员上下文已整理」「你已被请离」），读不读都不影响任何人干活；
/// 其余队伍消息是待处理结果（队长派的活、队员的汇报），不激活就会一直躺在历史里没人管。
fn team_message_activates_assistant(message: &ChatMessage) -> bool {
    let kind = message
        .provider_meta
        .as_ref()
        .and_then(|meta| meta.get("messageKind"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    !kind.eq_ignore_ascii_case(TEAM_NOTICE_KIND)
}

/// 把一条队伍消息投递到目标会话：来源=系统。
///
/// 是否激活助手只由消息类别决定（见 `team_message_activates_assistant`）：
/// notice 一律不激活、走普通队列；report 与派活一律激活。
/// `mode` 只对会激活的消息生效——留痕消息即使调用方要求 guided 也降级为普通队列，
/// 否则出队提升时会被重新置为激活（`claim_guided_queue_events_for_conversation`），
/// 只置 `activate_assistant = false` 而不收窄队列模式等于没改。
fn team_enqueue_message(
    state: &AppState,
    target_conversation_id: &str,
    message: ChatMessage,
    mode: &str,
) -> Result<(), String> {
    team_enqueue_message_with_plan_compaction(state, target_conversation_id, message, mode, None)
}

/// 与 `team_enqueue_message` 相同，额外携带一条全新上下文分界（`context=fresh` 时）。
///
/// 分界挂在事件的 runtime_context 上（仅进程内），由 scheduler 落盘时写到该邮件之前。
fn team_enqueue_message_with_plan_compaction(
    state: &AppState,
    target_conversation_id: &str,
    message: ChatMessage,
    mode: &str,
    plan_compaction: Option<ChatMessage>,
) -> Result<(), String> {
    let target_meta =
        conversation_service_v2().get_conversation_meta(state, target_conversation_id)?;
    let activates_assistant = team_message_activates_assistant(&message);
    let queue_mode = if activates_assistant && mode.trim().eq_ignore_ascii_case("guided") {
        ChatQueueMode::Guided
    } else {
        ChatQueueMode::Normal
    };
    let mut runtime_context = runtime_context_new("team_message", TEAM_MESSAGE_KIND);
    runtime_context.request_id = Some(format!("team-message-request-{}", Uuid::new_v4()));
    runtime_context.dispatch_id = Some(format!("team-message-dispatch-{}", Uuid::new_v4()));
    runtime_context.target_conversation_id = Some(target_conversation_id.to_string());
    runtime_context.root_conversation_id = target_meta
        .root_conversation_id
        .clone()
        .or_else(|| Some(target_conversation_id.to_string()));
    runtime_context.executor_agent_id = Some(target_meta.agent_id.clone());
    runtime_context.plan_compaction = plan_compaction;
    let event = ChatPendingEvent {
        id: format!("team-message-{}", Uuid::new_v4()),
        conversation_id: target_conversation_id.to_string(),
        created_at: now_iso(),
        created_at_ms: now_unix_ms(),
        source: ChatEventSource::Team,
        queue_mode,
        held: false,
        messages: vec![message],
        activate_assistant: activates_assistant,
        assistant_message_id: None,
        session_info: ChatSessionInfo {
            agent_id: target_meta.agent_id.clone(),
        },
        runtime_context: Some(runtime_context),
        sender_info: None,
    };
    let ingress = ingress_chat_event(state, event)?;
    trigger_chat_event_after_ingress_with_delay(state, ingress, std::time::Duration::from_secs(1));
    Ok(())
}

/// 队员那一轮请求出错时，把原始报错转给队长。
///
/// 判据只有一条：出错了没有。拿会话自己的 `team.membership`——有就是队员，发给它的
/// 队长；没有就什么都不做。不做计数、不做节流、不加任何按时间或按进度的判断。
/// 用户主动中断不算出错，不通知。
/// 投递形态是引导：这条回执是「请求已经失败」的实时事实，排队会让队长在整轮收口前
/// 一直把它当一个还在跑的队员看。
fn team_notify_leader_member_failed(state: &AppState, conversation_id: &str, error: &str) {
    let conversation_id = conversation_id.trim();
    let error = error.trim();
    if conversation_id.is_empty() || error.is_empty() || error == CHAT_ABORTED_BY_USER_ERROR {
        return;
    }
    let meta = match conversation_service_v2().get_conversation_meta(state, conversation_id) {
        Ok(meta) => meta,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=队员出错通知 原因=会话元数据读取失败 错误={err}"
            ));
            return;
        }
    };
    let Some(membership) = meta.team.membership.as_ref() else {
        return;
    };
    let leader_conversation_id = membership.leader_conversation_id.trim().to_string();
    if leader_conversation_id.is_empty() {
        return;
    }
    let display_name = team_membership_display_name(state, membership);
    let display_name = if display_name.trim().is_empty() {
        "队员".to_string()
    } else {
        display_name
    };
    // 标题只说两件事：哪个队员、什么错。多行报错取第一行当摘要，正文仍是原文。
    let brief = error.lines().next().unwrap_or("").trim();
    let title = team_mail_title(&format!("队员「{display_name}」请求失败：{brief}"));
    let mut message = team_system_message(
        team_body_with_sender(&display_name, &error),
        TEAM_MESSAGE_KIND,
        TeamMessageSender {
            name: String::new(),
            agent_id: None,
        },
        Some(TeamMailHeader {
            title: title.clone(),
        }),
    );
    // 失败通知同样附议题：队员已经停在半路，队长更需要此刻就看见这个议题是什么状态，
    // 否则转发接住了、看板却留着旧状态。查询口径与主动汇报完全一致
    // （`active_issue_for_member`，绑定看议题 assignee 的全队编号，不认 `team_send` 的参上值）。
    let mut kanban_session = crate::kanban::KanbanSession::new();
    let mut active_issue = kanban_session.active_issue_for_member(
        state,
        &leader_conversation_id,
        membership.number,
    );
    let auto_rolled = team_rollback_issue_to_todo(
        state,
        &leader_conversation_id,
        &mut active_issue,
        "队员本轮失败，自动退回待办",
    );
    let pending_todo_line = team_pending_todo_line(state, &leader_conversation_id);
    attach_team_member_report_hidden_prompt(
        &mut message,
        &display_name,
        conversation_id,
        &title,
        &TeamReportPromptKind::Failed(active_issue.as_ref(), auto_rolled),
        pending_todo_line.as_deref(),
    );
    // 投递形态取引导：队员这一轮已经挂了，队长此刻就该知道，排队会等到本轮收口之后才被消费。
    match team_enqueue_message(state, &leader_conversation_id, message, "guided") {
        Ok(()) => runtime_log_info(format!(
            "[工具] 完成 任务=队员出错通知 智能体={display_name} 会话={}",
            meta.title
        )),
        Err(err) => runtime_log_warn(format!(
            "[工具] 失败 任务=队员出错通知 智能体={display_name} 会话={} 原因={err}",
            meta.title
        )),
    }
}

// ==================== 待汇报标记与停止兜底汇报 ====================

/// 队长向队员发话：给这次指示打上「待汇报」标记，起点锚定在这封信上。
///
/// 标记落会话元数据，不落进程内存——中途重启也不能把「还欠队长一封信」丢掉。
/// 队长再次发话即重新置位并换锚点，等于把上一次的账一笔勾销。
fn team_mark_member_pending_report(
    state: &AppState,
    member_conversation_id: &str,
    anchor_message_id: &str,
) {
    let member_conversation_id = member_conversation_id.trim();
    if member_conversation_id.is_empty() {
        return;
    }
    let anchor = anchor_message_id.trim().to_string();
    let result = state_update_conversation_metadata_cached(state, member_conversation_id, |conversation| {
        if let Some(membership) = conversation.team.membership.as_mut() {
            membership.pending_report = true;
            membership.pending_report_anchor = if anchor.is_empty() {
                None
            } else {
                Some(anchor.clone())
            };
        }
        Ok(())
    });
    match result {
        Ok(_) => runtime_log_info(format!(
            "[工具] 完成 任务=标记待汇报 锚点={anchor}"
        )),
        Err(err) => runtime_log_warn(format!(
            "[工具] 失败 任务=标记待汇报 原因={err}"
        )),
    }
}

/// 清「待汇报」标记。四个时机共用这一个入口：队员已汇报、队长再次发话、自动转发完成、
/// 用户打断（见 `team_clear_member_pending_report_on_user_interrupt`）。
fn team_clear_member_pending_report(state: &AppState, member_conversation_id: &str) {
    let member_conversation_id = member_conversation_id.trim();
    if member_conversation_id.is_empty() {
        return;
    }
    let result = state_update_conversation_metadata_cached(state, member_conversation_id, |conversation| {
        if let Some(membership) = conversation.team.membership.as_mut() {
            membership.pending_report = false;
            membership.pending_report_anchor = None;
        }
        Ok(())
    });
    if let Err(err) = result {
        runtime_log_warn(format!(
            "[工具] 失败 任务=清除待汇报标记 原因={err}"
        ));
    }
}

/// 用户打断某一轮之后清「待汇报」标记。
///
/// 这一条不挂在调度收口上：收口那条路要先过 `conversation_is_stopped` 的三条判定，
/// 用户点停止后紧接着发新消息时，这一批会直接转去处理队列，收口这处根本不会执行，
/// 标记就带着上一次的旧锚点留到了下一轮。前台点停止是唯一能确定「这一轮是用户自己不要了」
/// 的时机，所以由停止命令在真的打断到东西之后调用这里。
///
/// 只清这一次停止对应的那个会话：不是队员会话、或者本来就不欠汇报时一个字节都不写，
/// 免得用户每点一次停止就白改一次别的会话的元数据。
fn team_clear_member_pending_report_on_user_interrupt(state: &AppState, conversation_id: &str) {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return;
    }
    let meta = match conversation_service_v2().get_conversation_meta(state, conversation_id) {
        Ok(meta) => meta,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=用户打断后清待汇报标记 原因=会话元数据读取失败 错误={err}"
            ));
            return;
        }
    };
    let Some(membership) = meta.team.membership.as_ref() else {
        return;
    };
    if !membership.pending_report {
        return;
    }
    team_clear_member_pending_report(state, conversation_id);
    runtime_log_info(format!(
        "[工具] 完成 任务=用户打断后清待汇报标记 会话={}",
        meta.title
    ));
}

/// 一条消息算不算队员本轮的产出：必须是它自己的 assistant 正文。
///
/// 队伍消息（邮件/通知）本身也是 assistant 角色，但那是别人发给它的，
/// 不能拿来回投给队长，否则等于把队长自己的话原样退回去。
fn team_member_output_text(message: &ChatMessage) -> Option<String> {
    if message.role.trim() != "assistant" {
        return None;
    }
    let is_team_message = message
        .provider_meta
        .as_ref()
        .and_then(|meta| meta.get("teamMessage"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if is_team_message {
        return None;
    }
    if message
        .speaker_agent_id
        .as_deref()
        .map(str::trim)
        == Some(SYSTEM_PERSONA_ID)
    {
        return None;
    }
    let text = message_text_content(message);
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// 队员停下调度时的兜底汇报。
///
/// 「停下」这个判定不在这里：队列为空、无待消费引导、无正在进行的上下文整理三条
/// 由调度收口那处统一判一次（`handle_conversation_stopped`），这里只认标记与失败态。
///
/// 失败态直接清标记不转发：出错已经有独立通知（`team_notify_leader_member_failed`），
/// 再转发一次会让队长一次失败收到两封信。
fn team_forward_member_stop_report(state: &AppState, conversation_id: &str, round_ok: bool) {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return;
    }
    let meta = match conversation_service_v2().get_conversation_meta(state, conversation_id) {
        Ok(meta) => meta,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=停止兜底汇报 原因=会话元数据读取失败 错误={err}"
            ));
            return;
        }
    };
    let Some(membership) = meta.team.membership.as_ref() else {
        return;
    };
    if !membership.pending_report {
        return;
    }
    if !round_ok {
        team_clear_member_pending_report(state, conversation_id);
        runtime_log_info(format!(
            "[工具] 跳过 任务=停止兜底汇报 会话={} 原因=本轮失败，已有失败通知",
            meta.title
        ));
        return;
    }
    let leader_conversation_id = membership.leader_conversation_id.trim().to_string();
    if leader_conversation_id.is_empty() {
        return;
    }
    let anchor = membership
        .pending_report_anchor
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    // 只扫锚点之后新增的消息：不拿整段历史去扫，否则上一轮的旧话会被当成本次汇报。
    let read_after_anchor = |anchor: Option<&str>| {
        conversation_service_v2().get_messages_after_with_fallback(
            state,
            conversation_id,
            anchor,
            TEAM_STOP_REPORT_SCAN_LIMIT,
        )
    };
    let messages = match read_after_anchor(anchor.as_deref()) {
        Ok((messages, _)) => messages,
        Err(err) => {
            // 锚点那封信还没落进历史（这一轮根本没跑起来）时退回最近一页，
            // 仍然只读有界的一小段，不整读会话。
            runtime_log_warn(format!(
                "[工具] 降级 任务=停止兜底汇报 会话={} 原因=锚点消息未落历史，改读最近一页 错误={err}",
                meta.title
            ));
            match read_after_anchor(None) {
                Ok((messages, _)) => messages,
                Err(err) => {
                    runtime_log_warn(format!(
                        "[工具] 跳过 任务=停止兜底汇报 会话={} 原因=消息读取失败 错误={err}",
                        meta.title
                    ));
                    return;
                }
            }
        }
    };
    let output = messages.iter().rev().find_map(team_member_output_text);
    let role = team_membership_display_name(state, membership);
    let role = if role.trim().is_empty() {
        "队员".to_string()
    } else {
        role
    };
    // 邮件头与正文的分工：一行字也要折叠——折叠体里放署名，标题放这次说了什么。
    // 多行时首行提到标题，正文只留首行之后的部分，同一句话不写两遍。
    // 没有正文也要投：静默等于让队长以为活丢了，占位说明只留能定位的两个会话 id。
    let (mail, body) = match output {
        Some(text) => {
            let trimmed = text.trim();
            let first_line = trimmed.lines().next().unwrap_or("").trim();
            let rest = trimmed
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_string();
            let title = if first_line.is_empty() {
                format!("队员「{role}」本轮结束")
            } else {
                team_mail_title(first_line)
            };
            // 正文一律带署名行：单行的内容已经在标题里，正文就只剩「谁说的」。
            let body = team_body_with_sender(&role, &rest);
            (Some(TeamMailHeader { title }), body)
        }
        None => (
            Some(TeamMailHeader {
                title: format!("队员「{role}」本轮没有产出正文"),
            }),
            team_body_with_sender(
                &role,
                &format!("- 会话：`{conversation_id}`\n- 队长会话：`{leader_conversation_id}`"),
            ),
        ),
    };
    let mail_title = mail
        .as_ref()
        .map(|header| header.title.clone())
        .unwrap_or_default();
    let mut message = team_system_message(
        body,
        TEAM_MESSAGE_KIND,
        TeamMessageSender {
            name: role.clone(),
            agent_id: Some(meta.agent_id.clone()),
        },
        mail,
    );
    // 停下兜底转发也带上议题：这封信是「队员已经停了」的第一现场，队长在这一手上
    // 就该看见手里那个议题还挂着什么状态，别等下一轮才想起来改看板。
    // 查询口径与主动汇报一致（`active_issue_for_member`）。
    let mut kanban_session = crate::kanban::KanbanSession::new();
    let mut active_issue = kanban_session.active_issue_for_member(
        state,
        &leader_conversation_id,
        membership.number,
    );
    let auto_rolled = team_rollback_issue_to_todo(
        state,
        &leader_conversation_id,
        &mut active_issue,
        "队员中断工作，自动退回待办",
    );
    let pending_todo_line = team_pending_todo_line(state, &leader_conversation_id);
    attach_team_member_report_hidden_prompt(
        &mut message,
        &role,
        conversation_id,
        &mail_title,
        &TeamReportPromptKind::ForwardedStop(active_issue.as_ref(), auto_rolled),
        pending_todo_line.as_deref(),
    );
    let outcome = team_enqueue_message(state, &leader_conversation_id, message, "guided");
    match outcome {
        Ok(()) => runtime_log_info(format!(
            "[工具] 完成 任务=停止兜底汇报 智能体={role} 会话={}",
            meta.title
        )),
        Err(err) => runtime_log_warn(format!(
            "[工具] 失败 任务=停止兜底汇报 智能体={role} 会话={} 原因={err}",
            meta.title
        )),
    }
    // 转发一旦落定就清标记：同一件事不重复投，也不给下一次停下留残账。
    team_clear_member_pending_report(state, conversation_id);
}

/// 队员当前状态：正在跑（忙碌）/ 最近一轮失败（报错）/ 空闲。
/// 忙碌看运行态与待处理队列；报错看会话活动标记（后台跑完才会写，前台正在观看的会话不写）。
/// 会话的数字短号：只住在 `conversation_metadata.short_id` 列，读一次元数据取用。
fn team_conversation_short_id(state: &AppState, conversation_id: &str) -> Option<u64> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return None;
    }
    conversation_service_v2()
        .get_conversation_meta(state, conversation_id)
        .ok()
        .and_then(|meta| meta.short_id)
}

fn team_member_state(state: &AppState, conversation_id: &str) -> (String, Option<String>) {    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return ("idle".to_string(), None);
    }
    let running = match get_conversation_runtime_state(state, conversation_id) {
        Ok(MainSessionState::AssistantStreaming) => Some("正在生成回复".to_string()),
        Ok(MainSessionState::OrganizingContext) => Some("正在整理上下文".to_string()),
        Ok(MainSessionState::Idle) => None,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=读取队员运行态 原因={err}"
            ));
            None
        }
    };
    if let Some(detail) = running {
        return ("busy".to_string(), Some(detail));
    }
    match conversation_has_pending_queue_events(state, conversation_id) {
        Ok(true) => return ("busy".to_string(), Some("有排队消息待处理".to_string())),
        Ok(false) => {}
        Err(err) => runtime_log_warn(format!(
            "[工具] 跳过 任务=读取队员待处理队列 原因={err}"
        )),
    }
    match conversation_list_activity_mark(state, conversation_id) {
        Some(mark) if mark.activity.trim() == "failed" => (
            "error".to_string(),
            Some(
                mark.failed_message
                    .map(|text| text.trim().to_string())
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(|| "上一轮执行失败".to_string()),
            ),
        ),
        _ => ("idle".to_string(), None),
    }
}

/// 「这个会话在用哪个模型」的对外形状：会话字段里存了能用的模型就是显式，
/// 字段为空或已失效（被删 / 哨兵 / 非文本）则给调用方传入的生效值并标继承，
/// 值不留空——留空等于又开了个开环。
/// 生效值由调用方定（队长算自己的、队员算队长的），这里只做显式判定与名称映射：
/// 模型名取 `api_configs` 条目的 `name`，供应商名按 `api_providers` 反查（同
/// `team_model_provider_info` 的口径）。
fn team_conversation_model_json(
    config: &AppConfig,
    stored_api_config_id: Option<&str>,
    effective_api_config_id: Option<&str>,
) -> Value {
    let explicit = stored_api_config_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|raw_id| resolve_concrete_chat_model(config, Some(raw_id)));
    let (api_config_id, inherited) = match explicit {
        Some(id) => (id, false),
        None => (
            effective_api_config_id
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_default(),
            true,
        ),
    };
    let mut id_parts = api_config_id.split("::");
    let provider_key = id_parts.next().unwrap_or_default().trim();
    let model_segment = id_parts.next().unwrap_or_default().trim();
    let model_name = config
        .api_configs
        .iter()
        .find(|api| api.id.trim() == api_config_id)
        .map(|api| api.name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| model_segment.to_string());
    let provider_name = if provider_key.is_empty() || model_segment.is_empty() {
        String::new()
    } else {
        team_model_provider_info(config, provider_key, model_segment)
            .map(|(name, _, _)| name)
            .unwrap_or_default()
    };
    serde_json::json!({
        "apiConfigId": api_config_id,
        "providerName": provider_name,
        "modelName": model_name,
        "inherited": inherited,
    })
}

fn team_member_entry_json(
    state: &AppState,
    persona_names: &TeamPersonaNames,
    member: &TeamMemberEntry,
    config: &AppConfig,
    leader_effective_model: Option<&str>,
) -> Value {
    let (member_state, state_detail) = team_member_state(state, &member.conversation_id);
    let agent_id = team_member_agent_id(state, member);
    let mut value = serde_json::json!({
        "role": team_role_name(persona_names, &agent_id, &member.name),
        "displayName": team_member_display_name(member),
        "agentId": agent_id,
        "number": member.number,
        "duty": member.duty,
        "status": member.status,
        "conversationId": member.conversation_id,
        "worktreePath": member.worktree_path,
        "workBranch": member.work_branch,
        "state": member_state,
    });
    // 模型只读会话 meta 的存量字段（每名队员多读一次）：读不到（会话已删）就给空模型，
    // 不猜队长的值冒充他的；没设过时用队长生效值并标继承，share 推完在这里能复核。
    let member_meta = conversation_service_v2()
        .get_conversation_meta(state, member.conversation_id.trim())
        .ok();
    value["model"] = team_conversation_model_json(
        config,
        member_meta
            .as_ref()
            .and_then(|meta| meta.preferred_api_config_id.as_deref()),
        if member_meta.is_some() {
            leader_effective_model
        } else {
            None
        },
    );
    // 短号只在会话建好并补号后才有：没有就不铺这个键，免得名册里到处是 null。
    if let Some(short_id) = team_conversation_short_id(state, &member.conversation_id) {
        value["shortId"] = serde_json::json!(short_id);
    }
    if let Some(detail) = state_detail {
        value["stateDetail"] = serde_json::json!(detail);
    }
    value
}

/// 名册挂在队长会话上，队员会话被删掉时名册不会自己知道。
/// 查名册时就地核对一次：会话已不在的在队条目收口成已请离（编号保留），并把结果带回去。
fn team_close_missing_member_entries(
    state: &AppState,
    leader: &mut ConversationMetaView,
) -> Vec<String> {
    let missing = leader
        .team
        .members
        .iter()
        .filter(|member| member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE)
        .filter(|member| !member.conversation_id.trim().is_empty())
        .filter(|member| {
            conversation_service_v2()
                .get_conversation_meta(state, member.conversation_id.trim())
                .is_err()
        })
        .map(|member| {
            (
                member.number,
                team_member_display_name(member),
            )
        })
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return Vec::new();
    }
    let missing_numbers = missing
        .iter()
        .map(|(number, _)| *number)
        .collect::<Vec<_>>();
    let dismissed_at = now_iso();
    let leader_conversation_id = leader.id.clone();
    match state_update_conversation_metadata_cached(state, &leader_conversation_id, |conversation| {
        for member in conversation.team.members.iter_mut() {
            if member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE
                && missing_numbers.contains(&member.number)
            {
                member.status = TEAM_MEMBER_STATUS_DISMISSED.to_string();
                member.dismissed_at = Some(dismissed_at.clone());
            }
        }
        Ok(())
    }) {
        Ok(_) => {
            for member in leader.team.members.iter_mut() {
                if member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE
                    && missing_numbers.contains(&member.number)
                {
                    member.status = TEAM_MEMBER_STATUS_DISMISSED.to_string();
                    member.dismissed_at = Some(dismissed_at.clone());
                }
            }
            runtime_log_info(format!(
                "[工具] 完成 任务=收口失效队员 主导会话={} 智能体={} 状态=dismissed",
                leader.title,
                missing.iter().map(|(_, role)| role.as_str()).collect::<Vec<_>>().join("、")
            ));
        }
        Err(err) => runtime_log_warn(format!(
            "[工具] 跳过 任务=收口失效队员 主导会话={} 原因={}",
            leader.title, err
        )),
    }
    missing.into_iter().map(|(_, role)| role).collect()
}

/// 名册编号 -> 对外显示名。给议题归属用：议题只存编号，收发边界上才翻成名字。
///
/// 显示名（`worker #1` / `worker #2`）而不是裸人格名：同一外部智能体多实例时，
/// 按裸名做 key 会互相覆盖，议题既指派不到具体实例，回读也分不清是谁。
/// `include_dismissed` 为真时连已请离的一起返回：历史议题还挂着当年的人，
/// 显示上要能说出那是谁，不能因为人走了就变成无主。
/// 这里只读不写——渲染路径也会调，不该顺手改名册。
fn team_member_number_roles(
    state: &AppState,
    leader_conversation_id: &str,
    include_dismissed: bool,
) -> Result<Vec<(u32, String)>, String> {
    let leader = conversation_service_v2().get_conversation_meta(state, leader_conversation_id)?;
    Ok(leader
        .team
        .members
        .iter()
        .filter(|member| include_dismissed || member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE)
        .map(|member| (member.number, team_member_display_name(member)))
        .collect())
}

/// 名册为空时附在回执上的两件事：可用队友名单（按能否指定分组）+ 一句英文提示。
///
/// 提示刻意用英文：队伍工具回执统一走英文，模型照抄去用比读中文更省事。
/// 分两支写：有名单时点明「上面的名字既能直接委托、也能招成队员」；
/// 一个都不剩时只剩「用 config 工具新建人格」这一条路，不能还叫它去看上面。
///
/// 名单分三组下发：智能体只能招成队友，子智能体只能当委托对象，外部智能体只能招成队友。
/// 内置两组按名字认，外部智能体要按 `delegate.targetAgent` 的 id 认，所以外部那组带 id。
fn empty_roster_hint(teammate_entries: Vec<DelegateTeammateEntry>) -> Vec<(&'static str, Value)> {
    const NOTICE_WITH_NAMES: &str = "No teammates on this roster yet. Only subagents above can take a delegate directly; every other agent above (including external executors) can only be recruited as a teammate first. If none of them fits the task, create a new agent with the config tool and recruit it.";
    const NOTICE_WITHOUT_NAMES: &str = "No teammates on this roster yet, and no other agent is available. Create a new agent with the config tool, then recruit it.";
    let groups = delegate_teammate_groups(&teammate_entries);
    if groups.agents.is_empty() && groups.subagents.is_empty() && groups.external.is_empty() {
        return vec![("notice", serde_json::json!(NOTICE_WITHOUT_NAMES))];
    }
    let mut hints = Vec::<(&'static str, Value)>::new();
    if !groups.agents.is_empty() {
        hints.push(("availableTeammates", serde_json::json!(groups.agents)));
    }
    if !groups.external.is_empty() {
        hints.push((
            "availableExternalTeammates",
            serde_json::json!(groups.external),
        ));
    }
    hints.push(("notice", serde_json::json!(NOTICE_WITH_NAMES)));
    hints
}

fn builtin_team_info(
    state: &AppState,
    session_id: &str,
    args: TeamInfoToolArgs,
) -> Result<Value, String> {
    let mut leader = team_leader_session_meta(state, session_id).map_err(|err| {
        format!("无法读取队长会话元信息（{err}），当前未能获取队伍名册；请稍后重试，若持续失败则停止团队编排并向用户说明。")
    })?;
    let persona_names = TeamPersonaNames::load(state);
    let closed_missing_members = team_close_missing_member_entries(state, &mut leader);
    let include_history = args
        .scope
        .as_deref()
        .map(|value| value.trim().eq_ignore_ascii_case("history"))
        .unwrap_or(false);
    // 模型信息只读配置缓存与会话 meta：队长没显式设过时用生效链兜底并标继承，
    // 队员没设过时用队长生效值（在条目里标继承）。读不到配置只降级模型字段，不拖垮名册。
    let config = match state_read_config_cached(state) {
        Ok(config) => config,
        Err(err) => {
            runtime_log_warn(format!("[工具] 跳过 任务=读取配置展示模型 原因={err}"));
            AppConfig::default()
        }
    };
    let leader_effective_model = resolve_effective_conversation_model(state, &config, &leader.id);
    let leader_model = team_conversation_model_json(
        &config,
        leader.preferred_api_config_id.as_deref(),
        leader_effective_model.as_deref(),
    );
    let members = leader
        .team
        .members
        .iter()
        .filter(|member| {
            include_history || member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE
        })
        .map(|member| {
            team_member_entry_json(
                state,
                &persona_names,
                member,
                &config,
                leader_effective_model.as_deref(),
            )
        })
        .collect::<Vec<_>>();
    // 名册只给数据：范围、人数、有没有人这三个都能从 members 自己看出来，
    // 「有没有队友」这句话交给回执文案层说，不在这里铺开关。
    let mut output = serde_json::json!({
        "leaderModel": leader_model,
        "members": members,
    });
    // 没队员时把可用队友摆出来：这份名单与摘要注入同源，既能直接委托也能招进来当队员，
    // 所以标题是「可用」而不是「可委托」。名册有人时不掺进来，免得两种语义混在一张表里。
    if members.is_empty() {
        let teammate_entries =
            available_delegate_teammate_entries(&state_read_agents_cached(state)?, &leader.agent_id);
        for (key, value) in empty_roster_hint(teammate_entries) {
            output[key] = value;
        }
    }
    if !closed_missing_members.is_empty() {
        output["closedMissingMembers"] = serde_json::json!(
            closed_missing_members
                .iter()
                .map(|role| serde_json::json!({ "role": role }))
                .collect::<Vec<_>>()
        );
    }
    Ok(output)
}

/// 人格配置里的职责描述：外部执行者也取同一字段，没有就留空，不另行生成。
fn candidate_entry_duty(agents: &[AgentProfile], entry: &DelegateTeammateEntry) -> String {
    let matched = match entry.external_agent_id.as_deref() {
        Some(agent_id) => agents
            .iter()
            .find(|agent| agent.id.trim() == agent_id.trim()),
        None => agents
            .iter()
            .find(|agent| agent.name.trim() == entry.name.trim()),
    };
    matched
        .map(|agent| agent.summary.trim().to_string())
        .unwrap_or_default()
}

/// 可招募候选。数据源与空名册提示同源（`available_delegate_teammate_entries`），
/// 分组也复用 `delegate_teammate_groups`，避免候选口径与摘要注入漂移。
/// 子智能体只能委托、不能招募，故不进任何可见分组。
fn builtin_team_candidates(state: &AppState, session_id: &str) -> Result<Value, String> {
    let leader = team_leader_session_meta(state, session_id).map_err(|err| {
        format!("无法读取队长会话元信息（{err}），当前未能获取可招募候选；请稍后重试，若持续失败则停止团队编排并向用户说明。")
    })?;
    let agents = state_read_agents_cached(state)?;
    // 在队判定按显示名（`worker #N`）对照，不拿人格名对照：
    // 同一人格可招多名，按人格名对照会把还能再招的同人格误判成已入队。
    let roster_display_names = leader
        .team
        .members
        .iter()
        .filter(|member| member.status.trim() == TEAM_MEMBER_STATUS_ACTIVE)
        .map(team_member_display_name)
        .collect::<Vec<_>>();
    let roster_lookup = roster_display_names
        .iter()
        .map(|name| name.trim())
        .collect::<std::collections::HashSet<_>>();
    let entries = available_delegate_teammate_entries(&agents, &leader.agent_id)
        .into_iter()
        .filter(|entry| !roster_lookup.contains(entry.name.trim()))
        .collect::<Vec<_>>();
    let groups = delegate_teammate_groups(&entries);
    // 两个分组与 entries 的分桶顺序一致，直接 zip 取职责描述。
    let internal = groups
        .agents
        .iter()
        .zip(
            entries
                .iter()
                .filter(|entry| entry.external_agent_id.is_none() && !entry.subagent),
        )
        .map(|(name, entry)| {
            serde_json::json!({
                "name": name,
                "duty": candidate_entry_duty(&agents, entry),
            })
        })
        .collect::<Vec<_>>();
    let external = groups
        .external
        .iter()
        .zip(
            entries
                .iter()
                .filter(|entry| entry.external_agent_id.is_some()),
        )
        .map(|(name, entry)| {
            serde_json::json!({
                "name": name,
                "duty": candidate_entry_duty(&agents, entry),
            })
        })
        .collect::<Vec<_>>();
    Ok(serde_json::json!({
        "internal": internal,
        "external": external,
        "inRoster": roster_display_names,
    }))
}

/// 队员→队长这封信在队长侧的提醒形态。
///
/// 分档口径是**队员此刻还在不在工作**，不是「这封信算不算完成」：
/// - 主动 `team_report`（`Completed` / `Question`）：队员还活着、仍在队内，能继续 `team_send` 派活；
/// - 停下兜底转发（`ForwardedStop`）：这是调度收口后的自动转发，队员已经停止工作；
/// - 失败通知（`Failed`）：这一轮请求挂了，队员同样已经停止工作。
///
/// 后两条绝不能写成「他在等你处理这一步」——它不会再自己继续，下一步完全由队长决定。
enum TeamReportPromptKind<'a> {
    /// 主动汇报：`bool` 表示这次是否已自动把绑定议题置为待审。
    Completed(Option<&'a crate::kanban::KanbanActiveIssueSummary>, bool),
    Question,
    /// 停下兜底：`bool` 表示这次是否已自动把绑定议题退回待办。
    ForwardedStop(Option<&'a crate::kanban::KanbanActiveIssueSummary>, bool),
    /// 本轮失败：`bool` 表示这次是否已自动把绑定议题退回待办。
    Failed(Option<&'a crate::kanban::KanbanActiveIssueSummary>, bool),
}

impl TeamReportPromptKind<'_> {
    /// 这封信是不是来自一个已经停止工作的队员。
    fn member_stopped(&self) -> bool {
        matches!(
            self,
            TeamReportPromptKind::ForwardedStop(..) | TeamReportPromptKind::Failed(..)
        )
    }
}

/// 议题维护提醒：三段格式化只此一处，主动汇报、停下转发、失败通知共用。
///
/// 没绑在办议题时把话说全，不拼空编号；`Question` 不调它——队员提问时议题还没有
/// 定论，催更新是错的。
fn team_member_report_issue_line(
    issue: Option<&crate::kanban::KanbanActiveIssueSummary>,
    auto_pushed: bool,
) -> Option<String> {
    let Some(issue) = issue else {
        return Some("该队员未绑定议题，没有议题状态需要更新。".to_string());
    };
    let issue_title = issue.title.trim();
    let title_segment = if issue_title.is_empty() {
        String::new()
    } else {
        format!("「{issue_title}」")
    };
    // 汇报路径已经把议题推到待审了，别再让队长去「更新状态」——他该做的是审这一格。
    // 报错与中断已经自动退回待办，也照同样口径说清「已替你改过」，不再催队长自己改。
    if auto_pushed {
        let status = issue.status.trim();
        if status == crate::kanban::KANBAN_STATUS_IN_REVIEW {
            return Some(format!(
                "该队员绑定的议题是 #{}{}，已随这次汇报自动置为 `{}`（待审），你审过之后再决定下一步。",
                issue.number,
                title_segment,
                status
            ));
        }
        return Some(format!(
            "该队员绑定的议题是 #{}{}，已自动退回 `{}`（待办），等你重新安排。",
            issue.number, title_segment, status
        ));
    }
    Some(format!(
        "回应完这条，记得把对应议题的状态改掉（看板上别留旧状态）：该队员绑定的议题是 #{}{}，当前状态是 `{}`，请及时更新议题状态。",
        issue.number,
        title_segment,
        issue.status.trim()
    ))
}

/// 队员→队长汇报的隐藏提醒正文：只进模型上下文，不进正文。
///
/// 三条投递路径（主动汇报、停下兜底转发、失败通知）统一挂这一段；队长→队员的
/// `team_send` 是队长自己发的，不挂。首行按「队员此刻还在不在工作」差分：仍在队内
/// 的明说可以继续派活，已停止的先讲清「已停止工作、不会再自己继续」。核心动作是
/// 先用 `update_todo` 把未回应消息逐条建项、逐个回应，不能合并概括；末行是优先级声明。
fn team_member_report_hidden_prompt(
    display_name: &str,
    member_conversation_id: &str,
    title: &str,
    kind: &TeamReportPromptKind,
    pending_todo_line: Option<&str>,
) -> String {
    let opening = match kind {
        TeamReportPromptKind::Completed(..) => format!(
            "[系统提醒] 队员 {}（{}）刚发来汇报，标题是「{}」。这个队员已经完成工作 / 交回了阶段结论，但它仍在队内、没有退出，随时可以继续用 `team_send` 给它派活。",
            display_name.trim(),
            member_conversation_id.trim(),
            title.trim()
        ),
        TeamReportPromptKind::Question => format!(
            "[系统提醒] 队员 {}（{}）刚发来提问，标题是「{}」。这个队员被卡住了，等你定夺；它仍在队内、没有退出，你回复后可以继续用 `team_send` 给它派活。",
            display_name.trim(),
            member_conversation_id.trim(),
            title.trim()
        ),
        TeamReportPromptKind::ForwardedStop(..) => format!(
            "[系统提醒] 本消息是队员 {}（{}）的自动转发，该队员已停止工作。标题是「{}」。",
            display_name.trim(),
            member_conversation_id.trim(),
            title.trim()
        ),
        TeamReportPromptKind::Failed(..) => format!(
            "[系统提醒] 队员 {}（{}）的请求已经失败，该队员已停止工作。标题是「{}」。",
            display_name.trim(),
            member_conversation_id.trim(),
            title.trim()
        ),
    };
    // 已停止的两条不能再说「他在等你处理这一步」：它不会再自己继续，下一步全由队长决定。
    let waiting_line = if kind.member_stopped() {
        "它不会再自己继续下去，下一步完全由你决定；要它接着干活就重新用 `team_send` 派活，不是给你参考。"
    } else {
        "他在等你处理这一步，不是给你参考。"
    };
    // 三条投递路径共用同一段议题格式化（`team_member_report_issue_line`），
    // 只有提问档不附：议题那时还没有定论，催更新是错的。
    let issue_line: Option<String> = match kind {
        TeamReportPromptKind::Completed(issue, auto_pushed) => {
            team_member_report_issue_line(*issue, *auto_pushed)
        }
        TeamReportPromptKind::ForwardedStop(issue, auto_rolled)
        | TeamReportPromptKind::Failed(issue, auto_rolled) => {
            team_member_report_issue_line(*issue, *auto_rolled)
        }
        TeamReportPromptKind::Question => None,
    };
    let issue_segment = issue_line
        .as_deref()
        .map(|line| format!("\n{line}"))
        .unwrap_or_default();
    // 回执里的待办提醒：队长此刻要看的都在这句话里，看板还有待办就顺手提一句。
    let pending_segment = pending_todo_line
        .map(|line| format!("\n{line}"))
        .unwrap_or_default();
    format!(
        "{opening}\n\
         {waiting_line}\n\
         请先用 `update_todo` 把所有还没回应的队员消息建成清单，一条消息一项，逐个回应、回应完逐项勾掉，不要几条合并成一句概括就算回应完了；再看用户此刻的话，用户的问题若与清单里某条相关，合并协调处理。{issue_segment}{pending_segment}\n\
         内容就在这条消息里，不要再用 `team_read` 复读同一封。\n\
         用户对这件事的直接指令优先于本提醒。",
    )
}

/// 把队员→队长汇报的隐藏提醒挂到消息上。载体沿用既有 `hiddenPromptText`，
/// 不新增消息类型、不往正文里追加内容。
fn attach_team_member_report_hidden_prompt(
    message: &mut ChatMessage,
    display_name: &str,
    member_conversation_id: &str,
    title: &str,
    kind: &TeamReportPromptKind,
    pending_todo_line: Option<&str>,
) {
    if let Some(provider_meta) = message.provider_meta.as_mut() {
        provider_meta["hiddenPromptText"] = serde_json::json!(
            team_member_report_hidden_prompt(
                display_name,
                member_conversation_id,
                title,
                kind,
                pending_todo_line,
            )
        );
    }
}

/// 队员报错/中断：名下在办议题不在待办时自动退回待办，负责人保持不变。
///
/// 方案早已定过（不是回待议那种方向未定），回队列等队长重新安排。
/// 返回是否真的写了状态；写不动只记告警，不拦信。
fn team_rollback_issue_to_todo(
    state: &AppState,
    leader_conversation_id: &str,
    issue: &mut Option<crate::kanban::KanbanActiveIssueSummary>,
    note: &str,
) -> bool {
    let Some(summary) = issue.as_mut() else {
        return false;
    };
    if summary.status.trim() == crate::kanban::KANBAN_STATUS_TODO {
        return false;
    }
    let item = crate::kanban::KanbanIssueUpsertItem {
        issue_number: Some(summary.number),
        title: None,
        status: Some(crate::kanban::KANBAN_STATUS_TODO.to_string()),
        assignee: None,
        note: Some(note.to_string()),
        parent_number: None,
        worktree: None,
        write_scopes: None,
    };
    match crate::kanban::kanban_apply_upsert(state, leader_conversation_id, &[item]) {
        Ok(_) => {
            summary.status = crate::kanban::KANBAN_STATUS_TODO.to_string();
            true
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=队员报错或中断后更新议题状态 议题=#{} 目标状态={} 原因={err}",
                summary.number,
                crate::kanban::KANBAN_STATUS_TODO
            ));
            false
        }
    }
}

/// 给队长的提醒里附的待办摘要；看板没有待办时为空。
fn team_pending_todo_line(state: &AppState, leader_conversation_id: &str) -> Option<String> {
    let leader = leader_conversation_id.trim();
    if leader.is_empty() {
        return None;
    }
    crate::kanban::kanban_pending_todo_reminder(state, leader)
}

/// 队员自己的身份说明（给队员自己看名册范围用）。
fn builtin_team_report(
    state: &AppState,
    session_id: &str,
    args: TeamReportToolArgs,
) -> Result<Value, String> {
    let (meta, membership) = team_member_meta(state, session_id)?;
    let content = args.content.trim();
    if content.is_empty() {
        return Err("content 不能为空，汇报未送达队长，用户侧尚未收到本轮汇报；请填写完整汇报内容后重新调用 team_report。".to_string());
    }
    let title = team_mail_title(&args.title);
    if title.is_empty() {
        return Err("title 不能为空（界面列表依赖标题展示结论），汇报未送达队长，用户侧尚未收到本轮汇报；请补充明确结论标题后重新调用 team_report。".to_string());
    }
    // 署名用对外显示名（`worker #1` / `worker #2`）：同一外部智能体多实例时裸名分不清是谁。
    let role = team_membership_display_name(state, &membership);
    // 署名写进正文：折叠体展开要能一眼看到这封信是谁发的，不能只靠消息头。
    let body = team_body_with_sender(&role, content);
    // 队员→队长的汇报统一挂隐藏提醒：队长容易只盯着用户的问题、漏掉正在等他的队员。
    // 只进模型上下文，不进正文；兜底转发与失败通知用同一个挂载点（见 helper）。
    let mut message = team_system_message(
        body,
        TEAM_MESSAGE_KIND,
        TeamMessageSender {
            name: role.clone(),
            agent_id: Some(meta.agent_id.clone()),
        },
        Some(TeamMailHeader {
            title: title.clone(),
        }),
    );
    // 议题绑定不在 `team_send` 的 issue 参数上（那只校验存在、回执回显，不落库），
    // 持久绑定在看板议题的 assignee.member_number 上；按 membership 的全队编号取
    // 在办议题，多条时取编号最小那条（`active_issue_for_member` 既有口径，与会话概览同源）。
    // 汇报与提问都要取：汇报把它推到待审，提问把它退回待议。
    let mut kanban_session = crate::kanban::KanbanSession::new();
    let mut active_issue = kanban_session.active_issue_for_member(
        state,
        &membership.leader_conversation_id,
        membership.number,
    );
    // 议题状态跟着这次动作走：汇报=有结论等队长审（待审），提问=卡住了等定夺（待议）。
    // 改不动状态不影响汇报本身投递，只记一条告警——汇报先送到，比卡在状态上重要。
    // 顺序是先改状态、后投递：投递若失败，看板会短暂出现「已置待审却没有这封汇报」，
    // 队员重试即自愈（同状态再写一次仍成功并重新投递），这个窗口接受不另做回滚。
    let (next_status, next_status_label) = match args.intent {
        TeamReportIntent::Report => (crate::kanban::KANBAN_STATUS_IN_REVIEW, "待审"),
        TeamReportIntent::Question => (crate::kanban::KANBAN_STATUS_DISCUSSING, "待议"),
    };
    let mut issue_status_text: Option<String> = None;
    let mut auto_pushed = false;
    let bound_issue_number = active_issue.as_ref().map(|issue| issue.number);
    if let Some(issue_number) = bound_issue_number {
        let item = crate::kanban::KanbanIssueUpsertItem {
            issue_number: Some(issue_number),
            title: None,
            status: Some(next_status.to_string()),
            assignee: None,
            note: Some(format!(
                "队员 {role} 发起{}，自动置为{next_status_label}",
                if args.intent == TeamReportIntent::Report {
                    "汇报"
                } else {
                    "提问"
                }
            )),
            parent_number: None,
            worktree: None,
            write_scopes: None,
        };
        match crate::kanban::kanban_apply_upsert(
            state,
            &membership.leader_conversation_id,
            &[item],
        ) {
            Ok(_) => {
                auto_pushed = true;
                // 状态刚写进看板，就地更新这份摘要，让隐藏提醒里读到的状态与看板同源；
                // 再新建一次 `KanbanSession` 重取会读到它自己的 board 快照，不可靠。
                if let Some(issue) = active_issue.as_mut() {
                    issue.status = next_status.to_string();
                }
                issue_status_text =
                    Some(format!("议题 #{issue_number} 已置为「{next_status_label}」"));
            }
            Err(err) => runtime_log_warn(format!(
                "[工具] 跳过 任务=队员汇报后更新议题状态 议题=#{issue_number} 目标状态={next_status} 原因={err}"
            )),
        }
    }
    let prompt_kind = match args.intent {
        TeamReportIntent::Report => {
            TeamReportPromptKind::Completed(active_issue.as_ref(), auto_pushed)
        }
        TeamReportIntent::Question => TeamReportPromptKind::Question,
    };
    let pending_todo_line = team_pending_todo_line(state, &membership.leader_conversation_id);
    attach_team_member_report_hidden_prompt(
        &mut message,
        &role,
        &meta.id,
        &title,
        &prompt_kind,
        pending_todo_line.as_deref(),
    );
    let message_id = message.id.clone();
    team_enqueue_message(state, &membership.leader_conversation_id, message, "guided").map_err(
        |err| format!("提交汇报失败（{err}），汇报未送达队长，用户侧尚未收到本轮汇报；请稍后重试，若持续失败则向用户说明当前汇报受阻。"),
    )?;
    // 队员已经自己汇报过：清掉待汇报标记，同一件事不再由兜底再投一遍。
    team_clear_member_pending_report(state, &meta.id);
    runtime_log_info(format!(
        "[工具] 完成 任务=队员汇报 智能体={role} 意图={}",
        args.intent.as_str()
    ));
    // 回执带 intent 只供内部格式化分支（`runtime_abstractions` 按它选句意），
    // 不外显成字段名给队员看；issueNumber/issueTitle 在绑了在办议题时有值，
    // issueStatusText 说明这次把议题推到了哪一格（改不动时为 null）。
    Ok(serde_json::json!({
        "leaderConversationId": membership.leader_conversation_id,
        "messageId": message_id,
        "intent": args.intent.as_str(),
        "issueNumber": active_issue.as_ref().map(|issue| issue.number),
        "issueTitle": active_issue.as_ref().map(|issue| issue.title.trim().to_string()),
        "issueStatusText": issue_status_text,
    }))
}

/// 讨论会话把结论提交回主会话：目标固定为父会话（本地主会话），不接受任意投递。
///
/// 主会话侧的形态与队员汇报同源：折叠邮件（标题为结论首行）、引导入队并唤醒处理，
/// 外加 `discussionResult` 标记与一段隐藏提醒说清「采纳与否由主会话定」。
/// 涉及议题在这里只做校验与标注：编号必须在主会话看板上存在，不存在整单拒绝，
/// 宁可让讨论方改对了再提，也不静默丢掉议题关联。
fn builtin_submit_discussion(
    state: &AppState,
    session_id: &str,
    args: SubmitDiscussionToolArgs,
) -> Result<Value, String> {
    let conversation_id = team_session_conversation_id(session_id)?;
    let meta = conversation_service_v2().get_conversation_meta(state, &conversation_id)?;
    let parent_id = discussion_parent_from_meta(state, &meta).ok_or_else(|| {
        "提交未送达：当前会话不是讨论会话，没有可提交到的主会话，结论仍留在这段讨论里没有丢；请在讨论会话（从主会话开启的侧边会话）里调用 submit_discussion，主会话与队员会话不要调用本工具。"
            .to_string()
    })?;
    let conclusion = args.conclusion.trim();
    if conclusion.is_empty() {
        return Err("结论不能为空，提交未送达主会话，讨论内容仍留在这边；请填写结论正文（结论句打头）后重新调用 submit_discussion。".to_string());
    }
    // 议题编号去重保序；0 是「未挂」的哨兵值，直接丢掉不当真实编号。
    let mut issue_numbers: Vec<u32> = Vec::new();
    for number in &args.issue_numbers {
        if *number != 0 && !issue_numbers.contains(number) {
            issue_numbers.push(*number);
        }
    }
    let parent_meta = conversation_service_v2().get_conversation_meta(state, &parent_id)?;
    let mut issue_refs: Vec<String> = Vec::new();
    for number in &issue_numbers {
        match parent_meta.issues.iter().find(|issue| issue.number == *number) {
            Some(issue) => {
                let issue_title = issue.title.trim();
                if issue_title.is_empty() {
                    issue_refs.push(format!("#{number}（{}）", issue.status.trim()));
                } else {
                    issue_refs.push(format!(
                        "#{number}「{issue_title}」（{}）",
                        issue.status.trim()
                    ));
                }
            }
            None => {
                return Err(format!(
                    "议题 #{number} 在主会话看板上不存在，提交已取消、结论未送达，讨论内容仍留在这边；请核对编号后重新提交，确认不了就只提交结论、不带 issue_numbers。"
                ));
            }
        }
    }
    let body = if issue_refs.is_empty() {
        conclusion.to_string()
    } else {
        format!("{conclusion}\n\n---\n\n涉及议题：{}", issue_refs.join("、"))
    };
    let sender = TeamPersonaNames::load(state)
        .name_of(&meta.agent_id)
        .unwrap_or_default()
        .to_string();
    let first_line = conclusion.lines().next().unwrap_or("").trim();
    let title = {
        let derived = team_mail_title(first_line);
        if derived.is_empty() {
            "讨论结论".to_string()
        } else {
            derived
        }
    };
    let mut message = team_system_message(
        team_body_with_sender(&sender, &body),
        TEAM_MESSAGE_KIND,
        TeamMessageSender {
            name: sender.clone(),
            agent_id: Some(meta.agent_id.clone()),
        },
        Some(TeamMailHeader {
            title: title.clone(),
        }),
    );
    if let Some(provider_meta) = message.provider_meta.as_mut() {
        provider_meta["discussionResult"] = serde_json::json!(true);
        provider_meta["hiddenPromptText"] = serde_json::json!(
            "[系统提醒] 这是讨论会话提交的结论：采纳与否、涉及议题怎么改，由主会话决定，讨论会话无权执行其中的动作。\n\
             用户对这件事的直接指令优先于本提醒。"
        );
    }
    let message_id = message.id.clone();
    team_enqueue_message(state, &parent_id, message, "guided").map_err(|err| {
        format!("提交失败（{err}）：系统侧没能把结论送进主会话队列，结论仍留在这边没有丢；请稍后重新调用 submit_discussion，若持续失败请向用户说明提交受阻。")
    })?;
    runtime_log_info(format!(
        "[工具] 完成 任务=提交讨论结论 智能体={sender} 涉及议题数={}",
        issue_numbers.len()
    ));
    Ok(serde_json::json!({
        "parentConversationId": parent_id,
        "messageId": message_id,
        "issueNumbers": issue_numbers,
    }))
}

/// `action=list`：近期有请求记录的模型按成功率在前，其余已配置模型（`others`）补齐在后。
///
/// 24 小时窗口是实时源；全空才退到 7 天落盘。两窗都没有记录时不返回空回执：
/// 配置里还有模型就正常返回、把它们列进 `others`；记录与配置都空才明说没有。
fn builtin_team_model_list(state: &AppState) -> Result<Value, String> {
    let config = state_read_config_cached(state)?;
    let snapshot_24h = model_health_snapshot_24h();
    // 只有 24 小时全空才去查库：正常情况下实时源就够了。
    let snapshot_7d = if snapshot_24h.is_empty() {
        model_health_snapshot_7d(state)?
    } else {
        Vec::new()
    };
    let (window, rankings) = team_model_pick_window(snapshot_24h, snapshot_7d);
    // 近期无记录不等于没模型可推：配置里还有模型就走正常返回补齐（others），
    // 只有记录与配置都空才用空回执。近期段为空时也不必再去查 token 量。
    let others = team_model_configured_others(&config, &rankings);
    if rankings.is_empty() && others.is_empty() {
        return Ok(team_model_empty_result());
    }
    let token_totals = if rankings.is_empty() {
        std::collections::HashMap::new()
    } else {
        let since = match window {
            "24h" => now_utc() - time::Duration::hours(MODEL_HEALTH_WINDOW_HOURS),
            _ => now_utc() - time::Duration::hours(MODEL_HEALTH_RETENTION_HOURS),
        };
        team_model_token_totals(state, &message_store::usage_trail_hour_bucket(since))?
    };
    Ok(team_model_build_list_result(
        &config,
        window,
        &rankings,
        &token_totals,
        others,
    ))
}

/// 把一窗近期排名与全量已配置模型组装成 list 返回值。抽成纯函数只为能直接喂
/// 「近期全空、配置非空」这种全局内存态造不出来的分支做单测，不必去清健康度注册表。
fn team_model_build_list_result(
    config: &AppConfig,
    window: &str,
    rankings: &[ModelHealthRanking],
    token_totals: &std::collections::HashMap<(String, String), u64>,
    others: Vec<Value>,
) -> Value {
    let mut models = Vec::with_capacity(rankings.len());
    let mut excluded = Vec::new();
    for ranking in rankings.iter() {
        let (provider_name, provider_short_id, model_short_id) =
            team_model_provider_info(config, &ranking.provider_key, &ranking.model_name)
                .unwrap_or_default();
        let pushable_label =
            team_model_pushable_label(config, &ranking.provider_key, &ranking.model_name);
        let tokens = token_totals
            .get(&(ranking.provider_key.clone(), ranking.model_name.clone()))
            .copied()
            .unwrap_or(0);
        models.push(serde_json::json!({
            "providerName": provider_name,
            "providerShortId": provider_short_id,
            "modelName": ranking.model_name,
            "modelShortId": model_short_id,
            "successRate": (ranking.success_rate() * 10000.0).round() / 10000.0,
            "requests": ranking.counters.requests,
            "scoredRequests": ranking.scored_requests(),
            "tokens": tokens,
            "pushable": pushable_label.starts_with("可推"),
            "unpushableReason": (!pushable_label.starts_with("可推")).then_some(pushable_label),
            "reasoningEfforts": team_model_reasoning_efforts(config, &ranking.provider_key),
            "defaultReasoningEffort": TEAM_MODEL_DEFAULT_REASONING_EFFORT,
        }));
        if ranking.counters.excluded_failures() > 0 {
            excluded.push(serde_json::json!({
                "modelName": ranking.model_name,
                "providerName": provider_name,
                "providerShortId": provider_short_id,
                "authFailures": ranking.counters.auth,
                "paramFailures": ranking.counters.param,
                "contextOverflowFailures": ranking.counters.context_overflow,
            }));
        }
    }
    serde_json::json!({
        "window": window,
        "models": models,
        "others": others,
        "excluded": excluded,
        "note": "按成功率降序，标识与界面一致：供应商名 + 模型名就是寻址串，也可用任一短 ID。近期无请求记录的已配置模型列在 others：successRate 为 null、请求次数与 token 为 0，无数据就是无数据，不编造数字。excluded 里的鉴权 / 参数 / 上下文超长失败不计入成功率，单列供排查配置问题。模型按「供应商 + 模型 + 思考等级」寻址：reasoningEfforts 是该模型可选档位，share 用 reasoning_effort 指定，留空落 defaultReasoningEffort（medium），非法档位会报错并列出可用档位；成功率与 token 按模型聚合，不分档。share 可传 provider + model（界面那串字），也可传 model_short_id；两者都不传才推队长当前生效的模型（此时不传 reasoning_effort 就保持队长当前档位，传了就换成该档）。不可推的条目会写明原因。",
    })
}

/// 配置里已配置、但近期没有请求记录的模型：按供应商与模型在配置里的顺序补齐在近期段之后。
///
/// 跳过已停用供应商、已停用模型与空模型名；已出现在近期段（相同供应商 id + 模型名）的
/// 不重复列，同一供应商同名模型重复配置也只列一次（先出现的那条，其短 ID 与界面一致）。
/// 去重键两侧都先 trim 再比较：供应商 id 来自手改的 JSON 时可能带空格，
/// 而统计键那侧源头已 trim，只 trim 一侧会让同一模型在两段各列一次。
/// 顺序只跟配置走：`seen` 只做成员判据，不贡献迭代序，同一份配置每次输出一致。
/// 无记录就是无数据：`successRate` 为 null，次数与 token 为 0，不编造数字。
fn team_model_configured_others(
    config: &AppConfig,
    rankings: &[ModelHealthRanking],
) -> Vec<Value> {
    let mut seen: std::collections::HashSet<(String, String)> = rankings
        .iter()
        .map(|ranking| {
            (
                ranking.provider_key.trim().to_string(),
                ranking.model_name.trim().to_string(),
            )
        })
        .collect();
    let mut others = Vec::new();
    for provider in config.api_providers.iter().filter(|item| !item.deprecated) {
        for model in provider.models.iter().filter(|item| !item.deprecated) {
            let model_name = model.model.trim();
            if model_name.is_empty() {
                continue;
            }
            let key = (provider.id.trim().to_string(), model_name.to_string());
            if !seen.insert(key) {
                continue;
            }
            let (provider_name, provider_short_id, model_short_id) =
                team_model_provider_info(config, &provider.id, model_name).unwrap_or_default();
            let pushable_label = team_model_pushable_label(config, &provider.id, model_name);
            others.push(serde_json::json!({
                "providerName": provider_name,
                "providerShortId": provider_short_id,
                "modelName": model_name,
                "modelShortId": model_short_id,
                "successRate": null,
                "requests": 0,
                "tokens": 0,
                "pushable": pushable_label.starts_with("可推"),
                "unpushableReason": (!pushable_label.starts_with("可推")).then_some(pushable_label),
                "reasoningEfforts": team_model_reasoning_efforts(config, &provider.id),
                "defaultReasoningEffort": TEAM_MODEL_DEFAULT_REASONING_EFFORT,
            }));
        }
    }
    others
}

/// 24 小时与 7 天都没有记录、且配置里也没有可用模型时的回执：明说没有记录，不硬推。
/// 抽出来是为了这条内容能被直接测到，不必去清全局内存态。
fn team_model_empty_result() -> Value {
    serde_json::json!({
        "window": "empty",
        "models": [],
        "others": [],
        "excluded": [],
        "note": "最近没有成功记录：24 小时与 7 天内都没有任何模型的请求记录。",
    })
}

/// 选窗口：24 小时有数据就用它；否则退到 7 天；都没有就是空。
///
/// 抽成纯函数只为一件事——三条分支要能被测试直接喂，不必真去造全局内存态。
fn team_model_pick_window(
    snapshot_24h: Vec<ModelHealthRanking>,
    snapshot_7d: Vec<ModelHealthRanking>,
) -> (&'static str, Vec<ModelHealthRanking>) {
    if !snapshot_24h.is_empty() {
        return ("24h", snapshot_24h);
    }
    if !snapshot_7d.is_empty() {
        return ("7d", snapshot_7d);
    }
    ("empty", Vec::new())
}

/// 从 usage_trail 按「供应商 + 模型」聚合 token 量。
///
/// usage_trail 的 provider_key 与健康度计数用的是同一个来源
/// （`usage_provider_key_from_api_config`），所以两边的键能直接对上。
fn team_model_token_totals(
    state: &AppState,
    since_bucket: &str,
) -> Result<std::collections::HashMap<(String, String), u64>, String> {
    let rows = message_store::chat_metadata_store_usage_trail_query(
        &state.data_path,
        Some(since_bucket),
    )?;
    let mut totals = std::collections::HashMap::new();
    for row in rows {
        let key = (row.provider_key, row.model_name);
        let entry = totals.entry(key).or_insert(0u64);
        *entry = entry.saturating_add(row.tokens.total_tokens);
    }
    Ok(totals)
}

/// 统计键 → 供应商与模型的显示信息。
///
/// 统计键是「provider_key + 模型名」，provider_key 是供应商配置 id：
/// 转成供应商显示名后给模型看，内部键不进文案。
/// 供应商已删除、或该模型已不在供应商模型列表里时返回 None，列表里标成不可推。
fn team_model_provider_info(
    config: &AppConfig,
    provider_key: &str,
    model_name: &str,
) -> Option<(String, Option<u64>, Option<u64>)> {
    let provider = config
        .api_providers
        .iter()
        .find(|item| item.id == provider_key)?;
    let model = provider.models.iter().find(|item| {
        !item.deprecated && item.model.trim() == model_name.trim()
    });
    let model_short_id = model.and_then(|item| item.short_id);
    let provider_name = provider.name.trim().to_string();
    Some((
        if provider_name.is_empty() {
            "未命名供应商".to_string()
        } else {
            provider_name
        },
        provider.short_id,
        model_short_id,
    ))
}

/// 「现在这个模型能不能推过去」：供应商与模型条目都在、文本聊天开着、且能拿到 key。
///
/// 判据在供应商条目层，不经派生端点；模型短 ID 只做展示，不参与能不能推的判断，
/// 这样号还没补齐时也不会把可推的标成不可推。
/// 凭据按**实际解析来源**判（与 `resolve_api_config_with_data_path` 同源三分支），
/// 不能拿 `api_keys` 一把尺量到底：Codex custom_url 真正用的是 `codex_custom_api_key`，
/// OAuth / 本地登录类读的是登录态，这里不替它断言，标「可推（登录凭证在推送时校验）」。
fn team_model_pushable_label(config: &AppConfig, provider_key: &str, model_name: &str) -> &'static str {
    let Some(provider) = config
        .api_providers
        .iter()
        .find(|item| item.id == provider_key)
    else {
        return "该供应商已不存在";
    };
    if provider.deprecated {
        return "供应商已停用";
    }
    if !provider.enable_text || !provider.request_format.is_chat_text() {
        return "该供应商未开启文本聊天";
    }
    let named = provider
        .models
        .iter()
        .filter(|item| item.model.trim() == model_name.trim())
        .collect::<Vec<_>>();
    if named.is_empty() {
        return "该模型已不在供应商的模型列表里";
    }
    if named.iter().all(|item| item.deprecated) {
        return "该模型已停用";
    }
    if provider.request_format.is_codex() {
        match normalize_codex_auth_mode(&provider.codex_auth_mode).as_str() {
            CODEX_AUTH_MODE_CUSTOM_URL => {
                if provider
                    .codex_custom_api_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_none()
                {
                    return "未配置 Codex 自定义密钥";
                }
                return "可推";
            }
            _ => return "可推（登录凭证在推送时校验）",
        }
    }
    if provider.api_keys.iter().all(|key| key.trim().is_empty()) {
        return "供应商没有可用的密钥";
    }
    "可推"
}

/// 推模型不指定思考等级时落的档位：与前端模型选择器默认档一致（medium）。
/// 文本协议的可选档位集合都含 medium（codex 五档、其余六档），正常不会缺失。
const TEAM_MODEL_DEFAULT_REASONING_EFFORT: &str = "medium";

/// 某供应商（配置 id）的模型可选思考等级；供应商已不在配置里时返回空数组。
fn team_model_reasoning_efforts(config: &AppConfig, provider_key: &str) -> Vec<String> {
    config
        .api_providers
        .iter()
        .find(|provider| provider.id == provider_key)
        .map(|provider| reasoning_efforts_for_request_format(provider.request_format))
        .unwrap_or_default()
}

/// 端点 id 的宽容拆解：前两段是供应商与模型，第三段是思考等级，两段式端点第三段为空。
/// 与 `parse_api_endpoint_id` 的差别只在此处容忍两段式旧情形。
fn team_model_endpoint_parts(endpoint_id: &str) -> Option<(String, String, Option<String>)> {
    let mut parts = endpoint_id.trim().splitn(3, "::");
    let provider_id = parts.next()?.trim().to_string();
    let model_name = parts.next()?.trim().to_string();
    if provider_id.is_empty() || model_name.is_empty() {
        return None;
    }
    let effort = parts
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Some((provider_id, model_name, effort))
}

/// 某模型的全部可推端点：供应商 + 模型名匹配、启用文本、且协议能聊天。
/// 一个模型几档思考等级就是几条端点，顺序跟 `api_configs` 一致（档位序）。
fn team_model_chat_endpoints(
    config: &AppConfig,
    provider_key: &str,
    model_name: &str,
) -> Vec<ApiConfig> {
    config
        .api_configs
        .iter()
        .filter(|api| {
            api.enable_text
                && api.request_format.is_chat_text()
                && api.model.trim() == model_name.trim()
                && team_model_endpoint_parts(&api.id)
                    .is_some_and(|(provider_id, _, _)| provider_id == provider_key.trim())
        })
        .cloned()
        .collect()
}

/// 某供应商配置 id 的展示名：文案里给模型看，内部 id 不进回执。
fn team_model_provider_label(config: &AppConfig, provider_id: &str) -> String {
    config
        .api_providers
        .iter()
        .find(|provider| provider.id == provider_id)
        .map(|provider| provider.name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| provider_id.to_string())
}

/// 在端点集合里按思考等级挑一条。
///
/// - 指定了档位：只在带档端点里精确匹配；匹配不上就报错并列出可用档位，不静默降档
///   （推模型是主动选择，降档会让模型以为设了 high 实际落到 none）。
/// - 没指定档位：优先 `medium`；该模型只有两段式无档端点时原样取第一条，保持旧行为。
fn team_model_pick_endpoint(
    endpoints: &[ApiConfig],
    provider_label: &str,
    model_name: &str,
    requested_effort: Option<&str>,
) -> Result<ApiConfig, String> {
    let Some(first) = endpoints.first() else {
        return Err(format!(
            "「{provider_label}」下的模型「{model_name}」目前不可推（没有能聊天的端点），未修改模型，对用户无影响；请先调用 team_model(action=list) 查看这条的不可推原因。"
        ));
    };
    let effort_of =
        |api: &ApiConfig| team_model_endpoint_parts(&api.id).and_then(|(_, _, effort)| effort);
    match requested_effort {
        Some(requested) => {
            if let Some(found) = endpoints
                .iter()
                .find(|api| effort_of(api).as_deref() == Some(requested))
            {
                return Ok(found.clone());
            }
            let available: Vec<String> = endpoints.iter().filter_map(effort_of).collect();
            let available_text = if available.is_empty() {
                "该模型没有可选的思考等级".to_string()
            } else {
                available.join(" / ")
            };
            Err(format!(
                "模型「{model_name}」没有思考等级「{requested}」，未修改模型，对用户无影响；可用档位：{available_text}。请从 team_model(action=list) 的 reasoningEfforts 里选一档后重试。"
            ))
        }
        None => {
            if let Some(found) = endpoints.iter().find(|api| {
                effort_of(api).as_deref() == Some(TEAM_MODEL_DEFAULT_REASONING_EFFORT)
            }) {
                return Ok(found.clone());
            }
            Ok(first.clone())
        }
    }
}

/// 按名字解析要推的端点：界面写什么，这里认什么。
///
/// 供应商侧接受三样写法：显示名（去空格、大小写不敏感）、短 ID（`#12` 或纯数字 `12`）。
/// 模型名只认去空格后的完全相等（真实模型标识大小写敏感）。
/// 命中的供应商里没有该模型、或多个同名供应商都有该模型时，一律报错并列出候选，不默默选第一条。
fn team_model_resolve_named_endpoint(
    config: &AppConfig,
    provider: &str,
    model: &str,
    requested_effort: Option<&str>,
) -> Result<ApiConfig, String> {
    let provider_arg = provider.trim();
    let model_arg = model.trim();
    let short_id_arg = provider_arg
        .strip_prefix('#')
        .unwrap_or(provider_arg)
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|_| {
            provider_arg
                .chars()
                .all(|c| c == '#' || c.is_ascii_digit())
                && provider_arg.chars().any(|c| c.is_ascii_digit())
        });
    let matched_providers: Vec<&ApiProviderConfig> = if let Some(short_id) = short_id_arg {
        config
            .api_providers
            .iter()
            .filter(|item| item.short_id == Some(short_id))
            .collect()
    } else {
        config
            .api_providers
            .iter()
            .filter(|item| item.name.trim().eq_ignore_ascii_case(provider_arg))
            .collect()
    };
    if matched_providers.is_empty() {
        return Err(format!(
            "没有名为「{provider_arg}」的供应商，未修改模型，对用户无影响；请先调用 team_model(action=list) 按界面显示核对供应商名后重试。"
        ));
    }
    let mut matches = Vec::new();
    for entry in matched_providers.iter() {
        if entry
            .models
            .iter()
            .any(|item| !item.deprecated && item.model.trim() == model_arg)
        {
            matches.push(entry.id.clone());
        }
    }
    if matches.is_empty() {
        return Err(format!(
            "供应商「{provider_arg}」下没有模型「{model_arg}」，未修改模型，对用户无影响；请先调用 team_model(action=list) 查看该供应商实际可用的模型名后重试。"
        ));
    }
    if matches.len() > 1 {
        let mut lines = vec![format!(
            "按「{provider_arg} / {model_arg}」匹配到多条，请改用短 ID，未修改模型，对用户无影响。"
        )];
        for candidate_id in matches.iter() {
            if let Some(candidate) = config
                .api_providers
                .iter()
                .find(|item| item.id == candidate_id.as_str())
            {
                let provider_mark = candidate
                    .short_id
                    .map(|number| format!("#{number}"))
                    .unwrap_or_else(|| "无供应商短 ID".to_string());
                let model_mark = candidate
                    .models
                    .iter()
                    .find(|item| item.model.trim() == model_arg && !item.deprecated)
                    .and_then(|item| item.short_id)
                    .map(|number| format!("模型短 ID #{number}"))
                    .unwrap_or_else(|| "该模型没有模型短 ID".to_string());
                let status = team_model_pushable_label(config, candidate_id.as_str(), model_arg);
                lines.push(format!(
                    "- 供应商 {}「{}」/ {}（{}，{}）",
                    provider_mark,
                    candidate.name.trim(),
                    model_arg,
                    model_mark,
                    status
                ));
            }
        }
        lines.push(
            "同名供应商是不同端点，不要任选一条；请用上面候选的短 ID（model_short_id，或 provider 传 #短ID）精确指定，无法确认时让用户选择。"
                .to_string(),
        );
        return Err(lines.join("\n"));
    }
    let provider_id = matches[0].clone();
    let endpoints = team_model_chat_endpoints(config, provider_id.as_str(), model_arg);
    team_model_pick_endpoint(&endpoints, provider_arg, model_arg, requested_effort)
}

/// 校验一条 api_config 能不能真的推过去：能拿到 key、能用于聊天文本。
///
/// 「供应商存在」与「有 key」这两条不在这里重复判：`resolve_api_config` 解析供应商条目时
/// 已经把它们挡掉了——供应商不在表里就回落到条目自己的 `api_key`，一个 key 都拿不到就直接
/// 报错。这里只把它的原因包成对模型可读的句子，再补会话模型的统一校验。
fn team_model_validate_pushable_model(
    state: &AppState,
    config: &AppConfig,
    api: &ApiConfig,
) -> Result<String, String> {
    let label = if api.name.trim().is_empty() {
        api.id.as_str()
    } else {
        api.name.trim()
    };
    resolve_api_config(config, Some(api.id.as_str())).map_err(|err| {
        format!("模型「{label}」不可推（{err}），未修改模型，对用户无影响；请先调用 team_model(action=list) 改选可推送模型。")
    })?;
    // 会话模型的统一校验：存在、不是角色哨兵、enable_text 且可用于聊天文本。
    resolve_validated_conversation_model_id(state, &api.id).map_err(|err| {
        format!("模型「{label}」不可推（{err}），未修改模型，对用户无影响；请先调用 team_model(action=list) 改选可推送模型。")
    })
}

/// 队长查模型推荐列表，或把某个模型推给指定队员。
async fn builtin_team_model(
    state: &AppState,
    session_id: &str,
    args: TeamModelToolArgs,
) -> Result<Value, String> {
    match args.action.trim().to_ascii_lowercase().as_str() {
        "list" => builtin_team_model_list(state),
        "share" => builtin_team_model_share(state, session_id, &args),
        "" => Err("action 必填：list 查推荐列表，share 把模型推给队员".to_string()),
        other => Err(format!("action 只能是 list 或 share，收到：{other}")),
    }
}

/// 推送成功后仍要告诉队长生效时机：队员正在跑时改的是下一轮。
fn builtin_team_model_share(
    state: &AppState,
    session_id: &str,
    args: &TeamModelToolArgs,
) -> Result<Value, String> {
    let role_arg = args
        .role
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "action=share 时必须传入 role，未修改队员模型，对用户无影响；请填入目标队员显示名、编号或 conversationId 后重试。".to_string())?;
    let leader = team_leader_meta_for_roster(state, session_id)?;
    let leader_conversation_id = leader.id.clone();
    let persona_names = TeamPersonaNames::load(state);
    let member = team_find_active_member_by_role(
        state,
        &leader.team,
        &persona_names,
        role_arg,
        args.conversation_id.as_deref(),
    )?;
    let agent_id = team_member_agent_id(state, &member);
    let role = team_role_name(&persona_names, &agent_id, &member.name);
    let display_name = team_member_display_name(&member);
    let member_conversation_id = member.conversation_id.trim().to_string();
    if member_conversation_id.is_empty() {
        return Err(format!("「{display_name}」尚无可用会话，未修改模型，对用户无影响；请先用 team_recruit 招募并激活队员后再推送。"));
    }
    if conversation_service_v2()
        .get_conversation_meta(state, &member_conversation_id)
        .is_err()
    {
        return Err(format!("「{display_name}」的会话已不存在，无法推送模型，对用户无影响；请先调用 team_info 刷新名册，必要时重新招募。"));
    }
    let config = state_read_config_cached(state)?;
    let requested_effort = args
        .reasoning_effort
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    // 寻址优先级：短 ID（模型级）先定位模型、再按思考等级落端点；短 ID 留空看名字；都不传才推队长当前生效模型。
    // 短 ID 挂在模型条目上，一个模型几档端点共享同号，所以它只能定位模型，档位另由 reasoning_effort 定。
    let target_model = if let Some(short_id) = args.model_short_id {
        let anchor = config
            .api_configs
            .iter()
            .find(|api| api.short_id == Some(short_id))
            .ok_or_else(|| {
                format!(
                    "没有短 ID 为 {short_id} 的模型配置，未修改模型，对用户无影响；请先调用 team_model(action=list) 查看有效模型名与短 ID 后重试。"
                )
            })?;
        let (provider_id, model_name) = team_model_endpoint_parts(&anchor.id)
            .map(|(provider_id, model_name, _)| (provider_id, model_name))
            .ok_or_else(|| {
                format!(
                    "短 ID 为 {short_id} 的模型配置端点格式无法解析，未修改模型，对用户无影响。"
                )
            })?;
        let endpoints = team_model_chat_endpoints(&config, &provider_id, &model_name);
        let provider_label = team_model_provider_label(&config, &provider_id);
        let api =
            team_model_pick_endpoint(&endpoints, &provider_label, &model_name, requested_effort)?;
        team_model_validate_pushable_model(state, &config, &api)?
    } else if let (Some(provider_arg), Some(model_arg)) = (
        args.provider
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty()),
        args.model
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty()),
    ) {
        let api = team_model_resolve_named_endpoint(&config, provider_arg, model_arg, requested_effort)?;
        team_model_validate_pushable_model(state, &config, &api)?
    } else if args.provider.as_deref().is_some_and(|value| !value.trim().is_empty())
        || args.model.as_deref().is_some_and(|value| !value.trim().is_empty())
    {
        let provider_given = args
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let model_given = args
            .model
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let detail = match (provider_given, model_given) {
            (Some(given), None) => {
                format!("已提供 provider「{given}」，缺少 model（要推的模型名）")
            }
            (None, Some(given)) => {
                format!("已提供 model「{given}」，缺少 provider（供应商名或 #短ID）")
            }
            _ => "provider 与 model 都缺少".to_string(),
        };
        return Err(format!(
            "{detail}，未修改模型，对用户无影响；provider 与 model 必须同时传入（界面上显示的「供应商 / 模型」整串），请补齐后重试。"
        ));
    } else {
        let leader_api_config_id =
            resolve_effective_conversation_model(state, &config, &leader_conversation_id)
                .ok_or_else(|| "队长当前没有可用模型，未修改队员模型，对用户无影响；请先为队长配置可用模型，或在 share 时显式传入 provider 与 model（界面上的供应商名和模型名）。".to_string())?;
        match requested_effort {
            None => leader_api_config_id,
            Some(effort) => {
                // 推队长模型但换一档：从队长端点拆出 供应商 + 模型，再在该模型端点里按档位定位。
                let (provider_id, model_name) = team_model_endpoint_parts(&leader_api_config_id)
                    .map(|(provider_id, model_name, _)| (provider_id, model_name))
                    .ok_or_else(|| "队长当前模型的端点格式无法解析，未修改队员模型，对用户无影响。".to_string())?;
                let endpoints = team_model_chat_endpoints(&config, &provider_id, &model_name);
                let provider_label = team_model_provider_label(&config, &provider_id);
                let api = team_model_pick_endpoint(
                    &endpoints,
                    &provider_label,
                    &model_name,
                    Some(effort),
                )?;
                team_model_validate_pushable_model(state, &config, &api)?
            }
        }
    };
    let previous_model = conversation_service_v2()
        .get_conversation_meta(state, &member_conversation_id)
        .ok()
        .and_then(|conversation_meta| conversation_meta.preferred_api_config_id)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let target_model_name = config
        .api_configs
        .iter()
        .find(|api| api.id == target_model)
        .map(|api| api.name.trim().to_string())
        .filter(|name| !name.is_empty());
    conversation_service_v2().set_preferred_api_config_id(
        state,
        &member_conversation_id,
        Some(target_model.clone()),
    )?;
    let (member_state, _) = team_member_state(state, &member_conversation_id);
    let effective_timing = if member_state == "busy" {
        "after_current_round"
    } else {
        "next_dispatch"
    };
    let target_effort = team_model_endpoint_parts(&target_model).and_then(|(_, _, effort)| effort);
    runtime_log_info(format!(
        "[工具] 完成 任务=队长推送模型 智能体={display_name} 原值={} 模型={target_model} 档位={} 时机={effective_timing}",
        previous_model.as_deref().unwrap_or(""),
        target_effort.as_deref().unwrap_or("")
    ));
    Ok(serde_json::json!({
        "ok": true,
        "role": role,
        "displayName": display_name,
        "agentId": agent_id,
        "conversationId": member_conversation_id,
        "previousModelApiConfigId": previous_model,
        "modelApiConfigId": target_model,
        "modelName": target_model_name,
        "reasoningEffort": target_effort,
        "effectiveTiming": effective_timing,
    }))
}

async fn builtin_team_dismiss_member(
    state: &AppState,
    session_id: &str,
    args: TeamDismissMemberToolArgs,
) -> Result<Value, String> {
    let leader = team_leader_meta_for_roster(state, session_id)?;
    let persona_names = TeamPersonaNames::load(state);
    let member = team_find_active_member_by_role(
        state,
        &leader.team,
        &persona_names,
        &args.display_name,
        args.conversation_id.as_deref(),
    )?;
    let display_name = team_member_display_name(&member);
    let member_conversation_id = member.conversation_id.trim();
    if member_conversation_id.is_empty() {
        return Err(format!("「{display_name}」尚无可用会话，未执行请离，对用户无影响；请先调用 team_info 查看名册状态，无需重复请离。"));
    }
    // 请离前先处理名下未完成议题：进行中的退回待办（中断回队列），其余状态不变，一律摘负责人。
    // 改不动只告警、照常请离——请离是坏会话的止损动作，不能被看板卡住。
    let mut dismiss_note: Option<String> = None;
    if team_session_allows_kanban(state, session_id) {
        let mut reassign_items = Vec::new();
        for issue in &leader.issues {
            let assigned_to_member = issue.assignee.kind.trim() == "member"
                && issue.assignee.member_number == Some(member.number);
            if !assigned_to_member || issue.status.trim() == "done" {
                continue;
            }
            let in_progress = issue.status.trim() == crate::kanban::KANBAN_STATUS_IN_PROGRESS;
            reassign_items.push(crate::kanban::KanbanIssueUpsertItem {
                issue_number: Some(issue.number),
                title: None,
                status: in_progress.then(|| crate::kanban::KANBAN_STATUS_TODO.to_string()),
                assignee: Some("none".to_string()),
                note: Some(if in_progress {
                    "队员已请离，自动退回待办并解除指派".to_string()
                } else {
                    "队员已请离，自动解除指派".to_string()
                }),
                parent_number: None,
                worktree: None,
                write_scopes: None,
            });
        }
        if !reassign_items.is_empty() {
            if let Err(err) =
                crate::kanban::kanban_apply_upsert(state, &leader.id, &reassign_items)
            {
                runtime_log_warn(format!(
                    "[工具] 跳过 任务=请离后处理队员名下议题 智能体={display_name} 原因={err}"
                ));
                dismiss_note =
                    Some(format!("名下议题状态未能同步（{err}），请离照常完成"));
            }
        }
    }
    // 请离之后这条会话不再使用：先请对端清掉外部会话，再删本地会话。
    // 会话仍在执行时统一入口只记日志跳过，不阻断请离。
    delete_bound_external_session(state, member_conversation_id).await;
    conversation_service_v2()
        .delete_conversation(state, member_conversation_id)
        .map_err(|err| {
            format!("删除队员会话时出错（{err}），队员会话可能未完全清理，对用户对应会话状态尚不确定；请先调用 team_info 核对名册状态，必要时重试或向用户反馈。")
        })?;
    Ok(serde_json::json!({
        "ok": true,
        "displayName": display_name,
        "conversationId": member_conversation_id,
        "note": dismiss_note,
    }))
}

async fn builtin_team_send(
    state: &AppState,
    session_id: &str,
    args: TeamSendToolArgs,
) -> Result<Value, String> {
    let leader = team_leader_meta_for_roster(state, session_id)?;
    let content = args.content.trim();
    if content.is_empty() {
        return Err("content 不能为空，未投递任何消息，对用户与队员会话无影响；请补充非空 content 后重新调用 team_send。".to_string());
    }
    let title = team_mail_title(&args.title);
    if title.is_empty() {
        return Err("title 不能为空（界面折叠块依赖标题作为表头），未投递消息，对用户与队员会话无影响；请补充简明 title 后重新调用 team_send。".to_string());
    }
    let plan_path_arg = args
        .plan_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if args.context == TeamSendContext::Keep && plan_path_arg.is_some() {
        return Err(
            "context=keep 时不支持传入 plan_path，未投递消息，对用户无影响；若需清空上下文并按计划执行请改用 context=fresh，否则移除 plan_path 后重试。"
                .to_string(),
        );
    }
    let persona_names = TeamPersonaNames::load(state);
    let member = team_find_active_member_by_role(
        state,
        &leader.team,
        &persona_names,
        &args.role,
        args.conversation_id.as_deref(),
    )?;
    let agent_id = team_member_agent_id(state, &member);
    let role = team_role_name(&persona_names, &agent_id, &member.name);
    let display_name = team_member_display_name(&member);
    let member_conversation_id = member.conversation_id.clone();
    if member_conversation_id.trim().is_empty() {
        return Err(format!("「{display_name}」尚无可用会话，未投递消息，对用户无影响；请先调用 team_info 确认状态，必要时重新招募或改派其他在队队员。"));
    }
    // 传信前的纯读校验（不产生副作用）：计划文件解析、fresh 未收口拦截。
    let mut plan_path_for_receipt: Option<String> = None;
    let fresh_plan_file = match args.context {
        TeamSendContext::Keep => None,
        TeamSendContext::Fresh => match plan_path_arg {
            Some(plan_path) => {
                let target_conversation = conversation_service_v2()
                    .get_conversation_metadata_record(state, member_conversation_id.trim())?;
                let base_root =
                    terminal_default_workspace_for_conversation_resolved(state, Some(&target_conversation))
                        .map(|workspace| workspace.path)
                        .or_else(|_| plan_assistant_space_canonical(state))?;
                let resolved = resolve_plan_file_for_conversation(&base_root, plan_path).map_err(
                    |err| format!("计划文件校验未通过（{err}），未投递消息，对用户无影响；请确认文件存在、为 .md 且不超过 512 KiB 后修正路径重试。"),
                )?;
                plan_path_for_receipt = Some(resolved.display_path.clone());
                Some(resolved)
            }
            // fresh 不带路径是合法用法：没计划文件也能清上下文，这封信就是任务说明。
            None => None,
        },
    };
    // 派活挂议题是提议不是门槛：没挂（编号 0 或议题不存在）照样发信，只在回执里提一句。
    // 强制拦截会让「只是沟通」的邮件发不出去，也会让没有看板的远程派活整条废掉。
    let issue_number = args.issue;
    let mut issue_note: Option<String> = None;
    let mut issue_status_text: Option<String> = None;
    let kanban_allowed = team_session_allows_kanban(state, session_id);
    if kanban_allowed && args.context == TeamSendContext::Fresh {
        // fresh 是开新起点；名下还有未收口议题就先收口，不把中断旧活耦合进一个动作里。
        let mut kanban_session = kanban::KanbanSession::new();
        if let Some(issue) = kanban_session.active_issue_for_member(state, &leader.id, member.number) {
            let title_segment = {
                let trimmed = issue.title.trim();
                if trimmed.is_empty() {
                    String::new()
                } else {
                    format!("「{trimmed}」")
                }
            };
            return Err(format!(
                "「{display_name}」名下仍有未收口议题 #{}{}（{}），未投递消息，对用户与队员会话无影响；请先收口或改派后再用 context=fresh。",
                issue.number,
                title_segment,
                issue.status.trim()
            ));
        }
    }
    if kanban_allowed {
        let explicit = issue_number > 0
            && kanban::kanban_issue_exists(state, &leader.id, issue_number)?;
        if issue_number > 0 && !explicit {
            issue_note = Some(format!(
                "议题 #{issue_number} 不存在，这封信没有挂到任何议题上，也没有改动任何议题，对投递无影响。"
            ));
        }
        // 传信即开工：这封信指定的议题（没指定就是他名下那条）直接指派给他并推到进行中。
        // 显式给了一个不存在的编号时不回落名下议题——那是另一个对象，不能替它改状态。
        // 一条都没有就只提示绑定，不拦这封信——询问和通知本来就不需要议题。
        let mut kanban_session = kanban::KanbanSession::new();
        let bound = kanban_session.active_issue_for_member(state, &leader.id, member.number);
        let target = if explicit {
            Some(issue_number)
        } else if issue_number > 0 {
            None
        } else {
            bound.as_ref().map(|issue| issue.number)
        };
        let plan_sync = target.and_then(|number| {
            fresh_plan_file
                .as_ref()
                .map(|resolved| (number, resolved.display_path.clone()))
        });
        match target {
            Some(number)
                if bound.as_ref().is_some_and(|issue| {
                    issue.number == number
                        && issue.status.trim() == kanban::KANBAN_STATUS_IN_PROGRESS
                }) =>
            {
                issue_status_text =
                    Some(format!("议题 #{number} 已在进行中，无需再改"));
                if let Some((plan_number, plan_path)) = plan_sync {
                    match kanban::kanban_apply_upsert_with_plan(
                        state,
                        &leader.id,
                        &[],
                        Some((plan_number, plan_path.as_str())),
                    ) {
                        Ok(_) => {}
                        Err(err) => {
                            runtime_log_warn(format!(
                                "[工具] 跳过 任务=队长传信后同步议题计划 议题=#{plan_number} 原因={err}"
                            ));
                            issue_note =
                                Some(format!("议题 #{plan_number} 的计划未能同步：{err}"));
                        }
                    }
                }
            }
            Some(number) => {
                let item = kanban::KanbanIssueUpsertItem {
                    issue_number: Some(number),
                    title: None,
                    status: Some(kanban::KANBAN_STATUS_IN_PROGRESS.to_string()),
                    assignee: Some(format!("member:{display_name}")),
                    note: Some(format!("队长给 {display_name} 传信派活，自动置为进行中")),
                    parent_number: None,
                    worktree: None,
                    write_scopes: None,
                };
                let plan_update = plan_sync
                    .as_ref()
                    .map(|(plan_number, plan_path)| (*plan_number, plan_path.as_str()));
                match kanban::kanban_apply_upsert_with_plan(
                    state,
                    &leader.id,
                    &[item],
                    plan_update,
                ) {
                    Ok(_) => {
                        issue_status_text =
                            Some(format!("议题 #{number} 已置为「进行中」"));
                    }
                    Err(err) => {
                        runtime_log_warn(format!(
                            "[工具] 跳过 任务=队长传信后更新议题状态 议题=#{number} 目标状态={} 原因={err}",
                            kanban::KANBAN_STATUS_IN_PROGRESS
                        ));
                        // 改不动就说清原因：多半是他名下还挂着另一条在办议题。
                        issue_note = Some(format!("议题 #{number} 没能置为进行中：{err}"));
                    }
                }
            }
            None => {
                let hint = "该队员当前没有绑定议题。如果这封信是派活、有对应的待办议题，请先把议题指派给他；只是询问或通知可以忽略这句。";
                issue_note = Some(match issue_note {
                    Some(existing) => format!("{existing}{hint}"),
                    None => hint.to_string(),
                });
            }
        }
    }
    let issue_entry = leader
        .issues
        .iter()
        .find(|issue| issue_number > 0 && issue.number == issue_number);
    let issue_title = issue_entry
        .map(|issue| issue.title.trim())
        .filter(|title| !title.is_empty())
        .map(str::to_string);
    let issue_status = issue_entry
        .map(|issue| issue.status.trim())
        .filter(|status| !status.is_empty())
        .map(str::to_string);
    let body = content.to_string();
    // 全新上下文：先请外部智能体清掉旧对端会话，再落本地分界。顺序不能反——本地先断代、
    // 下一轮又连回旧会话，就是假断代。清不掉就整封信不发，由调用方决定重试时机。
    // 计划文件已在上面的纯读预校验里解析完成，这里只做对端会话清理。
    let mut context_note: Option<String> = None;
    if args.context == TeamSendContext::Fresh
        && read_conversation_external_binding(state, member_conversation_id.trim()).is_some()
    {
        match clear_bound_external_session_for_fresh_send(
            state,
            member_conversation_id.trim(),
        )
        .await
        {
            Ok(ExternalSessionClearOutcome::Cleared) => {
                context_note = Some("已清掉对端旧会话，本地上下文已断代。".to_string());
            }
            Ok(ExternalSessionClearOutcome::PeerUnsupported) => {
                context_note = Some(
                    "本地上下文已清，对端不支持清理，对端历史仍在。".to_string(),
                );
            }
            Ok(ExternalSessionClearOutcome::NothingBound) => {
                context_note = Some("对端原本没有续接会话，无需清理。".to_string());
            }
            Err(ExternalSessionClearError::Busy) => {
                return Err(format!(
                    "「{display_name}」会话仍在执行，无法清对端会话，未投递消息；请等这轮执行结束后重试。"
                ));
            }
            Err(ExternalSessionClearError::StateReadFailed(err)) => {
                return Err(format!(
                    "「{display_name}」读取会话运行态失败（{err}），无法确认会话空闲，未投递消息；请稍后重试。"
                ));
            }
            Err(ExternalSessionClearError::DeleteFailed(err)) => {
                return Err(format!(
                    "「{display_name}」对端旧会话清理失败（{err}），未投递消息；原有续接保持不变，请排查后重试。"
                ));
            }
            Err(ExternalSessionClearError::UnbindFailed(err)) => {
                return Err(format!(
                    "「{display_name}」对端旧会话已清但本地续接 id 摘除失败（{err}），未投递消息；请稍后重试。"
                ));
            }
        }
    }
    let message = team_system_message(
        body.clone(),
        TEAM_MESSAGE_KIND,
        TeamMessageSender {
            name: String::new(),
            agent_id: Some(leader.agent_id.clone()),
        },
        Some(TeamMailHeader {
            title: title.clone(),
        }),
    );
    let message_id = message.id.clone();
    let plan_boundary = match args.context {
        TeamSendContext::Keep => None,
        // fresh 无论有没有计划文件都落分界；没有计划文件，分界里就一个字都不提它。
        TeamSendContext::Fresh => Some(build_context_fresh_compaction_message(
            &title,
            &body,
            fresh_plan_file
                .as_ref()
                .map(|resolved| resolved.display_path.as_str()),
            &message_id,
        )),
    };
    team_enqueue_message_with_plan_compaction(
        state,
        &member_conversation_id,
        message,
        "guided",
        plan_boundary,
    )?;
    // 这次指示之后队员若安静停下，产出要自动投回来：标记与锚点都落在这封信上。
    team_mark_member_pending_report(state, &member_conversation_id, &message_id);
    runtime_log_info(format!(
        "[工具] 完成 任务=队长派话 智能体={display_name} 议题={issue_number} 上下文={} 计划文件={}",
        args.context.as_str(),
        plan_path_for_receipt.is_some()
    ));
    // 状态刚被推成进行中，回执里的 issueStatus 也跟着走，别让两处说法打架。
    let issue_status = if issue_status_text.is_some() {
        Some(kanban::KANBAN_STATUS_IN_PROGRESS.to_string())
    } else {
        issue_status
    };
    let pending_todo_text = kanban::kanban_pending_todo_reminder(state, &leader.id);
    Ok(serde_json::json!({
        "role": role,
        "displayName": display_name,
        "agentId": agent_id,
        "issueNumber": issue_number,
        "issueTitle": issue_title,
        "issueStatus": issue_status,
        "issueStatusText": issue_status_text,
        "conversationId": member_conversation_id,
        "messageId": message_id,
        "context": args.context.as_str(),
        "contextNote": context_note,
        "planPath": plan_path_for_receipt,
        "note": issue_note,
        "pendingTodoText": pending_todo_text,
    }))
}

/// 队长读队员最近的发言。
///
/// 两条硬边界：
/// - 目标一律经队长自己的名册解析，不接受任意 `conversation_id`。否则这个工具就是
///   「读任意会话」的通用入口，`limit` 上限也拦不住定向窥探。
/// - `limit` 一律 clamp 到上限，超限时在返回值里说明，不做静默截断——静默截断会让模型
///   以为自己看全了。
fn builtin_team_read(
    state: &AppState,
    session_id: &str,
    args: TeamReadToolArgs,
) -> Result<Value, String> {
    let leader = team_leader_meta_for_roster(state, session_id)?;
    let role_arg = args.role.as_deref().unwrap_or("").trim().to_string();
    let conversation_id_arg = args
        .conversation_id
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_string();
    if role_arg.is_empty() && conversation_id_arg.is_empty() {
        return Err(
            "缺少队员标识，未读取历史，对用户无影响；请传入队员显示名或 team_info 给出的 conversationId 后重试。"
                .to_string(),
        );
    }
    let persona_names = TeamPersonaNames::load(state);
    let member = team_find_active_member_by_role(
        state,
        &leader.team,
        &persona_names,
        &role_arg,
        Some(conversation_id_arg.as_str()),
    )?;
    let agent_id = team_member_agent_id(state, &member);
    let role = team_role_name(&persona_names, &agent_id, &member.name);
    let display_name = team_member_display_name(&member);
    let member_conversation_id = member.conversation_id.trim().to_string();
    if member_conversation_id.is_empty() {
        return Err(format!("「{display_name}」尚无可用会话，未读取历史，对用户无影响；请先调用 team_info 确认队员状态。"));
    }
    let requested_limit = args.limit.unwrap_or(TEAM_READ_LIMIT_DEFAULT);
    let limit = requested_limit.clamp(1, TEAM_READ_LIMIT_MAX);
    let paths = message_store::message_store_paths(&state.data_path, &member_conversation_id)?;

    let mut collected: Vec<ChatMessage> = Vec::new();
    let mut has_more = false;
    let mut scan_truncated = false;
    if let Some(page) = message_store::chat_store_read_recent_messages_page_cached(&paths, limit)? {
        collected = page.messages;
        has_more = page.has_more;
    }
    // 队员会话尾部常是工具调用或工具结果，没有可读正文。补读让「有正文的条数」够 limit，
    // 但只在还没到扫描上限时往前翻，否则长尾工具消息就能把这条轻量路径变成整读。
    while team_read_body_count(&collected) < limit && has_more {
        if collected.len() >= TEAM_READ_SCAN_MAX_MESSAGES {
            scan_truncated = true;
            break;
        }
        let Some(oldest_id) = collected.first().map(|message| message.id.clone()) else {
            break;
        };
        let Some(page) = message_store::chat_store_read_messages_before(&paths, &oldest_id, limit)?
        else {
            break;
        };
        if page.messages.is_empty() {
            has_more = false;
            break;
        }
        has_more = page.has_more;
        let mut merged = page.messages;
        merged.extend(collected);
        collected = merged;
    }

    let body_count = team_read_body_count(&collected);
    let messages = collected
        .iter()
        .map(team_read_message_entry)
        .collect::<Vec<_>>();
    let mut notes: Vec<String> = Vec::new();
    if requested_limit > TEAM_READ_LIMIT_MAX {
        notes.push(format!("条数上限按 {TEAM_READ_LIMIT_MAX} 截断"));
    }
    if body_count < limit {
        notes.push(format!(
            "只有 {body_count} 条带正文，其余都是工具调用"
        ));
    }
    if scan_truncated {
        notes.push(format!(
            "已扫到上限 {TEAM_READ_SCAN_MAX_MESSAGES} 条，更早的没读"
        ));
    }
    runtime_log_info(format!(
        "[工具] 完成 任务=队长读队员消息 主导会话={} 智能体={role} 上限={limit} 返回={} 正文={body_count}",
        leader.title,
        messages.len()
    ));
    Ok(serde_json::json!({
        "role": role,
        "displayName": display_name,
        "agentId": agent_id,
        "conversationId": member_conversation_id,
        "hasMore": has_more,
        "messages": messages,
        "notes": notes,
    }))
}

/// 消息的可读正文：只取 Text 片段。工具调用、工具结果没有 Text 片段，取出来是空串。
fn team_read_message_text(message: &ChatMessage) -> String {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            MessagePart::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn team_read_body_count(messages: &[ChatMessage]) -> usize {
    messages
        .iter()
        .filter(|message| !team_read_message_text(message).is_empty())
        .count()
}

/// 单条消息的摘要。
///
/// 标题单列，正文剥掉服务端拼在外层的折叠结构——两处用途不同，标题已经在 `title` 字段里，
/// 摘要不该把 `<details>` 这些结构标签搬运给模型。老消息首行是 `# 标题`，两种形态都认。
/// 正文不再带角色署名前缀：发信人身份由 speaker_agent_id 与 teamName 承载，
/// 模型读上下文时也靠它们判断谁在说话。
/// 摘要压成一行并截断，返回值不搬运正文。
fn team_read_message_entry(message: &ChatMessage) -> Value {
    let meta_title = message
        .provider_meta
        .as_ref()
        .and_then(|meta| meta.get("teamMailTitle"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_string();
    let text = team_read_message_text(message);
    let (fold_title, body) = match split_team_mail_fold(&text) {
        Some((fold_title, body)) => (Some(fold_title), body),
        None => (None, strip_mail_heading(&text, &meta_title)),
    };
    let title = if meta_title.is_empty() {
        fold_title.unwrap_or_default()
    } else {
        meta_title
    };
    let (summary, has_body) = if body.is_empty() {
        ("（工具调用，无正文）".to_string(), false)
    } else {
        (team_read_summary(&body), true)
    };
    let mut entry = serde_json::json!({
        "id": message.id,
        "role": message.role,
        "createdAt": message.created_at,
        "hasBody": has_body,
        "summary": summary,
    });
    if !title.is_empty() {
        entry["title"] = serde_json::json!(title);
    }
    entry
}

/// 拆开服务端拼的邮件折叠块：`<details>` / `<details open>` + `<summary>标题</summary>` + 正文 + `</details>`。
///
/// 只认 `format_fold_block` 生成的这一种形态，认不出就返回 None，交给老格式处理。
fn split_team_mail_fold(text: &str) -> Option<(String, String)> {
    let mut lines = text.trim().lines();
    let head = lines.next()?.trim().to_ascii_lowercase();
    if head != "<details>" && head != "<details open>" {
        return None;
    }
    let summary = lines
        .next()?
        .trim()
        .strip_prefix("<summary>")?
        .strip_suffix("</summary>")?
        .trim()
        .to_string();
    let body = lines.collect::<Vec<_>>().join("\n");
    let body = body.trim();
    let body = body.strip_suffix("</details>").unwrap_or(body);
    Some((summary, body.trim().to_string()))
}

/// 老格式邮件正文剥掉首行的 `# 标题`：标题已单列，摘要里不再重复一遍。
fn strip_mail_heading(text: &str, title: &str) -> String {
    if title.is_empty() {
        return text.to_string();
    }
    text.strip_prefix(&format!("# {title}"))
        .map(|rest| rest.trim_start().to_string())
        .unwrap_or_else(|| text.to_string())
}

fn team_read_summary(text: &str) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = one_line.chars();
    let head: String = chars.by_ref().take(TEAM_READ_SUMMARY_MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// 建一名队员：占编号 → 建追问会话（带该角色的人格）→ 写成员身份 → 回填名册会话 id。
/// `number` 是全队编号：招募时由 `next_number` 分配、分配后永不改变、请离后也不复用；
/// 对外名字直接按它拼（`李工 #1`、`worker #2`……）。
/// 招募三条入口（工具、界面、预创建）共用这一条路径。
/// 工作树不归招募管：队长自己用 git 建好，再把路径发给队员。
async fn team_create_member(
    state: &AppState,
    leader: &ConversationMetaView,
    role: &str,
    duty: &str,
    agent_id: &str,
) -> Result<TeamCreatedMember, String> {
    #[cfg(test)]
    if TEAM_CREATE_MEMBER_FAIL_ONCE.with(|flag| flag.replace(false)) {
        return Err("测试注入：招募失败".to_string());
    }
    let leader_conversation_id = leader.id.clone();
    let role = role.trim().to_string();
    if role.is_empty() {
        return Err("role 不能为空".to_string());
    }
    let duty = duty.trim().to_string();
    let agent_id = agent_id.trim().to_string();

    // 先占编号并登记占位条目：编号单调递增、失败也不回收，分配到的编号就此定死。
    let mut allocated_number: Option<u32> = None;
    let mut allocated_display_name: Option<String> = None;
    let recruited_at = now_iso();
    state_update_conversation_metadata_cached(state, &leader_conversation_id, |conversation| {
        let number = conversation.team.next_number_for_recruit();
        conversation.team.next_number = number + 1;
        let display_name = team_display_name_with_number(&role, number);
        conversation.team.members.push(TeamMemberEntry {
            number,
            display_name: display_name.clone(),
            agent_id: agent_id.clone(),
            conversation_id: String::new(),
            name: role.clone(),
            duty: duty.clone(),
            status: TEAM_MEMBER_STATUS_ACTIVE.to_string(),
            recruited_at: recruited_at.clone(),
            dismissed_at: None,
            worktree_path: String::new(),
            work_branch: String::new(),
        });
        allocated_number = Some(number);
        allocated_display_name = Some(display_name);
        Ok(())
    })?;
    let Some(number) = allocated_number else {
        return Err("招募失败：编号未能分配".to_string());
    };
    let display_name = allocated_display_name.unwrap_or_else(|| role.clone());

    // 建队员会话：不带上下文、也不带消息；队员身份由每轮注入的系统提示块承载，招募本身不激活队员。
    let mut member = match side_chat_build_record(state, &leader_conversation_id, leader, false) {
        Ok(record) => record,
        Err(err) => {
            rollback_team_member_entry(state, &leader_conversation_id, number, "");
            return Err(err);
        }
    };
    let member_conversation_id = member.id.clone();
    // 队员会话的标题留给自动标题去生成（与主会话同一套）：
    // 预填成角色名会让 `conversation_has_visible_title` 一直为真，自动标题永远不跑。
    // 标题已在 `side_chat_build_record` 按「不带上下文」留空，这里不再覆盖。
    // 队员名也不再挂在标题上——界面上需要名字的地方直接读会话绑定的 agent。

    // 队员会话模型：人格显式配置的模型优先，人格没配就跟随队长（沿父链向上）。
    // 不再走 conversation_preferred_model_repair_candidate —— 那条链在人格无模型时
    // 经 role:expert 哨兵落到专家模型，正是「队员新建即以专家模型工作」的根因。
    match load_runtime_organization_snapshot(state) {
        Ok(runtime_org) => {
            member.preferred_api_config_id = resolve_new_team_member_conversation_model(
                state,
                &runtime_org.config,
                &runtime_org.agents,
                &agent_id,
                &leader_conversation_id,
            );
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=解析队员会话模型 原因={err}"
            ));
        }
    }
    if !agent_id.is_empty() {
        member.agent_id = agent_id.clone();
    }
    member.team.membership = Some(TeamMembership {
        leader_conversation_id: leader_conversation_id.clone(),
        number,
        name: role.clone(),
        duty: duty.clone(),
        pending_report: false,
        pending_report_anchor: None,
    });
    member.updated_at = now_iso();
    member.last_user_at = Some(member.updated_at.clone());
    if let Err(err) = side_chat_persist_record(state, &leader_conversation_id, &member) {
        rollback_team_member_entry(state, &leader_conversation_id, number, &member_conversation_id);
        return Err(err);
    }

    // 回填占位条目的会话 id。
    let member_id_for_entry = member_conversation_id.clone();
    state_update_conversation_metadata_cached(state, &leader_conversation_id, |conversation| {
        if let Some(entry) = conversation.team.members.iter_mut().find(|entry| entry.number == number) {
            entry.conversation_id = member_id_for_entry.clone();
        }
        Ok(())
    })?;

    let _ = emit_unarchived_conversation_overview_item_updated_from_state(
        state,
        &leader_conversation_id,
    );
    let _ = emit_unarchived_conversation_overview_item_updated_from_state(
        state,
        &member_conversation_id,
    );
    runtime_log_info(format!(
        "[工具] 完成 任务=招募队员 主导会话={} 智能体={role}",
        leader.title
    ));
    Ok(TeamCreatedMember {
        role,
        display_name,
        conversation_id: member_conversation_id,
    })
}

/// 现场新建人格时使用的完整人格结构：与配置页手建共用 `SaveAgentsInput` + `save_agents_inner`
/// 这条落盘路径，所以建完就是一份普通人格，能在配置里看到、也能独立使用。
fn team_recruit_new_persona(name: &str, system_prompt: &str) -> AgentProfile {
    let now = now_iso();
    AgentProfile {
        id: format!("agent-{}", Uuid::new_v4()),
        name: name.trim().to_string(),
        system_prompt: system_prompt.to_string(),
        created_at: now.clone(),
        updated_at: now,
        ..Default::default()
    }
}

/// 新建人格并立刻落盘：锁内读最新名单、判重名、追加并写盘，避免并发招募时整份覆盖丢人格。
/// 招募失败由调用方按新建的 agent_id 只删除自己这一条。
async fn team_create_recruit_persona(
    state: &AppState,
    name: &str,
    system_prompt: &str,
) -> Result<String, String> {
    let trimmed_name = name.trim().to_string();
    let check_name = trimmed_name.clone();
    let new_agent = team_recruit_new_persona(&trimmed_name, system_prompt);
    let agent_id = new_agent.id.clone();
    let state = state.clone();
    let (duplicate, result) = tokio::task::spawn_blocking(move || {
        let mut duplicate = false;
        let result = mutate_agents_under_lock(&state, |previous_agents| {
            if previous_agents.iter().any(|agent| {
                agent.id.trim() == check_name || agent.name.trim() == check_name
            }) {
                duplicate = true;
                return Ok(None);
            }
            let mut next_agents = previous_agents.to_vec();
            next_agents.push(new_agent);
            Ok(Some(next_agents))
        });
        (duplicate, result)
    })
    .await
    .map_err(|err| format!("智能体保存任务失败（{err}）"))?;
    if duplicate {
        return Err(format!(
            "智能体「{trimmed_name}」已存在，不能用 persona 覆盖或重建已有智能体，本次没有创建任何东西；请去掉 persona 直接招募。"
        ));
    }
    result.map_err(|err| format!("新建智能体失败（{err}），本次没有创建任何东西。"))?;
    runtime_log_info(format!(
        "[工具] 完成 任务=新建人格 人格={trimmed_name} 智能体={agent_id}"
    ));
    Ok(agent_id)
}

/// 回滚现场新建的人格：按自己新建的 agent_id 从最新名单里删除，不动其它人格。
async fn team_rollback_recruit_persona(
    state: &AppState,
    name: &str,
    agent_id: &str,
) -> Result<(), String> {
    let name = name.trim().to_string();
    let agent_id = agent_id.trim().to_string();
    let target_id = agent_id.clone();
    let state = state.clone();
    let (found, result) = tokio::task::spawn_blocking(move || {
        let mut found = false;
        let result = mutate_agents_under_lock(&state, |previous_agents| {
            if !previous_agents
                .iter()
                .any(|agent| agent.id.trim() == target_id)
            {
                return Ok(None);
            }
            found = true;
            let next_agents = previous_agents
                .iter()
                .filter(|agent| agent.id.trim() != target_id)
                .cloned()
                .collect::<Vec<_>>();
            Ok(Some(next_agents))
        });
        (found, result)
    })
    .await
    .map_err(|err| format!("智能体保存任务失败（{err}）"))?;
    if !found {
        runtime_log_info(format!(
            "[工具] 跳过 任务=回滚新建人格 人格={name} 智能体={agent_id} 原因=人格已不存在"
        ));
        return Ok(());
    }
    match &result {
        Ok(_) => runtime_log_info(format!(
            "[工具] 完成 任务=回滚新建人格 人格={name} 智能体={agent_id}"
        )),
        Err(err) => runtime_log_error(format!(
            "[工具] 失败 任务=回滚新建人格 人格={name} 智能体={agent_id} 原因={err}"
        )),
    }
    result.map(|_| ())
}

/// 未精确命中时的相近候选回执：列出为什么给这份名单，并明说没有创建任何东西。
fn team_similar_candidates_error(
    role: &str,
    similar: &[(&AgentProfile, &'static str, u32)],
) -> String {
    const MAX_ITEMS: usize = 5;
    let mut lines = Vec::<String>::new();
    for (agent, kind, _) in similar.iter().take(MAX_ITEMS) {
        let duty = team_summary_first_sentence(&agent.summary);
        let duty = if duty.is_empty() {
            "配置中未填写职责".to_string()
        } else {
            duty
        };
        lines.push(format!(
            "- 「{}」（{kind}；职责：{duty}）",
            agent.name.trim()
        ));
    }
    let omitted = similar.len().saturating_sub(MAX_ITEMS);
    if omitted > 0 {
        lines.push(format!("- 另有 {omitted} 条相近候选未列出"));
    }
    format!(
        "没有精确命中「{role}」这个智能体，以下是最相近的候选（本次没有创建任何东西，也没有招募队员）：\n{}\n请先确认准确的名字（或智能体 id）再重发招募；若确实需要一个全新的智能体，请换一个与现有名字不相近的 role，再按需传入 persona。",
        lines.join("\n")
    )
}

async fn builtin_team_recruit(
    state: &AppState,
    session_id: &str,
    args: TeamRecruitToolArgs,
) -> Result<Value, String> {
    let leader = team_leader_session_meta(state, session_id)?;
    let runtime_org = load_runtime_organization_snapshot(state).map_err(|err| {
        format!("招募队员失败（{err}），未创建新队员，对用户无影响；请先用 team_info 核对可用智能体或调整参数后重试。")
    })?;
    let role = args.role.trim().to_string();
    if role.is_empty() {
        return Err("role 不能为空：填队员的智能体名".to_string());
    }
    let persona_text = args
        .persona
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let exact_exists = runtime_org
        .agents
        .iter()
        .any(|agent| agent.id.trim() == role || agent.name.trim() == role);

    // 三级匹配：精确命中 → 直接招；有相近候选 → 只回名单让调用方确认；
    // 连相近都没有 → 才允许现场新建，避免同一职责被反复造成名字相近的多个孤儿人格。
    let (persona_id, persona_name, created_agent_id) = if exact_exists {
        let persona = team_resolve_persona(&runtime_org, &role)?;
        if persona_text.is_some() {
            return Err(format!(
                "role「{role}」已存在对应智能体「{}」，不能用 persona 覆盖或重建已有智能体，本次没有创建任何东西、也没有招募队员；请去掉 persona 直接招募，或换一个不冲突的 role 名字新建。",
                persona.name.trim()
            ));
        }
        if persona.is_built_in_user || persona.is_built_in_system {
            return Err("目标对象为用户或系统智能体，不能作为队员，未创建新会话；请改选普通智能体或外部智能体。".to_string());
        }
        let persona_id = persona.id.trim().to_string();
        let persona_name = persona.name.trim().to_string();
        if persona_name.is_empty() {
            return Err(format!("智能体 {persona_id} 缺少名称，无法创建队员，对用户会话无影响；请先用配置工具补全名称后再招募。"));
        }
        (persona_id, persona_name, None)
    } else {
        let similar = team_similar_agents(&runtime_org, &role);
        if !similar.is_empty() {
            return Err(team_similar_candidates_error(&role, &similar));
        }
        // 没给 persona 时用预置的通用队员提示词：它只做缺省值，不与调用方给的内容混用。
        // 两条分支都在落盘前拼上名字，最终文本以 `You are {role}, ` 开头；不做语言判断。
        let persona_content = match persona_text {
            Some(text) => text.to_string(),
            None => TEAM_DEFAULT_PERSONA_MD.trim().to_string(),
        };
        let system_prompt = format!("You are {role}, {persona_content}");
        let agent_id = team_create_recruit_persona(state, &role, &system_prompt).await?;
        (agent_id.clone(), role.clone(), Some(agent_id))
    };

    let created_persona = created_agent_id.is_some();
    let recruit_result = match team_ensure_can_recruit(&leader, &persona_id, &persona_name) {
        Ok(()) => {
            team_create_member(
                state,
                &leader,
                &persona_name,
                args.duty.as_deref().unwrap_or_default(),
                &persona_id,
            )
            .await
        }
        Err(err) => Err(err),
    };
    let member = match recruit_result {
        Ok(member) => member,
        Err(err) => {
            let rollback = match created_agent_id.as_deref() {
                Some(agent_id) => {
                    team_rollback_recruit_persona(state, &persona_name, agent_id).await
                }
                None => Ok(()),
            };
            return match rollback {
                Ok(()) if created_persona => Err(format!(
                    "招募队员失败（{err}）；本次新建的智能体「{persona_name}」已回滚，没有留下孤儿智能体。"
                )),
                Ok(()) => Err(format!(
                    "招募队员失败（{err}），未创建新队员，对用户无影响；请先用 team_info 核对可用智能体或调整参数后重试。"
                )),
                Err(rollback_err) => Err(format!(
                    "招募队员失败（{err}）；同时回滚新建智能体失败（{rollback_err}），请到配置里手动删除「{persona_name}」，避免留下孤儿智能体。"
                )),
            };
        }
    };
    Ok(serde_json::json!({
        "role": member.role,
        "displayName": member.display_name,
        "agentId": persona_id,
        "conversationId": member.conversation_id,
        "note": "not activated yet, use team_send",
    }))
}

/// 首轮发言时按新建会话里预选的顺序，把队员一次性建出来；只做一次，建完清空预选列表。
async fn team_create_pending_members(
    state: &AppState,
    conversation_id: &str,
) -> Result<Vec<String>, String> {
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return Ok(Vec::new());
    }
    let meta = match conversation_service_v2().get_conversation_meta(state, conversation_id) {
        Ok(meta) => meta,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=预创建队员 原因=读取会话失败 错误={err}"
            ));
            return Ok(Vec::new());
        }
    };
    // 预选只在草稿阶段可写、建完立刻清空，本身就是一次性的。
    // 这里不能用 is_draft 判定：第一条用户消息落盘时草稿已经转正，等到调度开始时
    // is_draft 恒为 false，会把建员整个跳过。
    // 预选写入通道已随 set_conversation_team_mode 命令移除：本函数在 pending 恒空时
    // 自然跳过；如需恢复预选功能，见 git 历史。
    if meta.team.pending_member_agents.is_empty() {
        runtime_log_debug(format!(
            "[工具] 跳过 任务=预创建队员 会话={} 原因=没有预选队员",
            meta.title
        ));
        return Ok(Vec::new());
    }
    let pending = meta.team.pending_member_agents.clone();
    let pending_count = pending.len();
    // 先取人格快照再清预选：快照失败时预选还在，下次发言还能重试
    let runtime_org = match load_runtime_organization_snapshot(state) {
        Ok(snapshot) => snapshot,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=预创建队员 会话={} 原因=读取智能体失败 错误={err}",
                meta.title
            ));
            return Ok(Vec::new());
        }
    };
    // 清空预选，避免中途失败后下一轮重复建员
    state_update_conversation_metadata_cached(state, conversation_id, |conversation| {
        conversation.team.pending_member_agents.clear();
        Ok(())
    })?;
    let mut created = Vec::new();
    for agent_id in pending {
        let agent_id = agent_id.trim().to_string();
        let Some(agent) = runtime_org
            .agents
            .iter()
            .find(|item| item.id.trim() == agent_id.as_str())
        else {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=预创建队员 会话={} 原因=智能体不存在",
                meta.title
            ));
            continue;
        };
        let name = agent.name.trim().to_string();
        if name.is_empty() {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=预创建队员 会话={} 原因=智能体名为空",
                meta.title
            ));
            continue;
        }
        // 预选是旧功能，但仍要过招募前置校验（至少不能把队长自己招进来）。
        // meta 是循环外的快照，建出前一名队员后要重读，否则同一批里的重复人格会漏检。
        let current = match conversation_service_v2().get_conversation_meta(state, conversation_id) {
            Ok(current) => current,
            Err(err) => {
                runtime_log_warn(format!(
                    "[工具] 跳过 任务=预创建队员 会话={} 原因=读取会话失败 错误={err}",
                    meta.title
                ));
                continue;
            }
        };
        if let Err(err) = team_ensure_can_recruit(&current, &agent_id, &name) {
            runtime_log_warn(format!(
                "[工具] 跳过 任务=预创建队员 会话={} 原因=智能体已被占用 智能体={name} 错误={err}",
                current.title
            ));
            continue;
        }
        match team_create_member(state, &current, &name, "", &agent_id).await {
            Ok(member) => created.push(member.conversation_id),
            Err(err) => runtime_log_warn(format!(
                "[工具] 失败 任务=预创建队员 会话={} 智能体={name} 原因={err}",
                current.title
            )),
        }
    }
    if created.is_empty() {
        runtime_log_warn(format!(
            "[工具] 跳过 任务=预创建队员 会话={} 原因=没有建出任何队员 预选数={pending_count}",
            meta.title
        ));
    } else {
        runtime_log_info(format!(
            "[工具] 完成 任务=预创建队员 会话={} 创建数={} 预选数={pending_count}",
            meta.title,
            created.len()
        ));
    }
    Ok(created)
}

/// 招募失败回滚：撤掉名册条目，并顺手拆掉可能已经落盘的队员会话引用，
/// 避免留下「存在于会话列表、带成员身份、却不在名册里」的孤儿。
fn rollback_team_member_entry(
    state: &AppState,
    leader_conversation_id: &str,
    number: u32,
    member_conversation_id: &str,
) {
    let member_id = member_conversation_id.trim().to_string();
    let member_id_for_leader = member_id.clone();
    let _ = state_update_conversation_metadata_cached(state, leader_conversation_id, |conversation| {
        conversation.team.members.retain(|entry| entry.number != number);
        if !member_id_for_leader.is_empty() {
            conversation
                .child_conversation_ids
                .retain(|id| id != &member_id_for_leader);
        }
        Ok(())
    });
    if !member_id.is_empty() {
        let _ = state_update_conversation_metadata_cached(state, &member_id, |conversation| {
            conversation.team.membership = None;
            Ok(())
        });
    }
}

#[cfg(test)]
mod team_model_list_others_tests {
    use super::*;

    fn others_test_model(name: &str, short_id: u64, deprecated: bool) -> ApiModelConfig {
        ApiModelConfig {
            model: name.to_string(),
            short_id: Some(short_id),
            display_name: String::new(),
            deprecated,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            reasoning_efforts: vec![default_reasoning_effort()],
            temperature: 1.0,
            custom_temperature_enabled: false,
            context_window_tokens: 128_000,
            max_output_tokens: 4_096,
            custom_max_output_tokens_enabled: false,
        }
    }

    fn others_test_provider(
        id: &str,
        short_id: u64,
        name: &str,
        deprecated: bool,
        models: Vec<ApiModelConfig>,
    ) -> ApiProviderConfig {
        ApiProviderConfig {
            id: id.to_string(),
            short_id: Some(short_id),
            name: name.to_string(),
            deprecated,
            request_format: RequestFormat::OpenAI,
            allow_concurrent_requests: false,
            max_concurrent_requests: None,
            enable_text: true,
            enable_image: false,
            enable_audio: false,
            enable_video: false,
            enable_tools: true,
            base_url: "https://api.openai.com/v1".to_string(),
            login_provider: String::new(),
            codex_auth_mode: default_codex_auth_mode(),
            codex_local_auth_path: default_codex_local_auth_path(),
            codex_custom_url: None,
            codex_custom_api_key: None,
            codex_originator: default_codex_originator(),
            codex_residency_requirement: None,
            api_keys: vec!["k".to_string()],
            key_cursor: 0,
            cached_model_options: Vec::new(),
            models,
            failure_retry_count: 0,
            client_user_agent: None,
        }
    }

    /// 24 小时与 7 天都无记录、配置里有 2 个模型：近期段空，others 按配置顺序补齐两条，
    /// 无记录条目的成功率是 null 而不是编出来的 0.0，回执里也要能读到这两个模型名。
    #[test]
    fn team_model_list_should_fill_others_when_no_recent_records() {
        let mut config = AppConfig::default();
        config.api_providers = vec![others_test_provider(
            "provider-a",
            11,
            "某某供应商",
            false,
            vec![
                others_test_model("model-a", 7, false),
                others_test_model("model-b", 8, false),
            ],
        )];
        let rankings: &[ModelHealthRanking] = &[];
        let others = team_model_configured_others(&config, rankings);
        let result = team_model_build_list_result(
            &config,
            "empty",
            rankings,
            &std::collections::HashMap::new(),
            others,
        );

        assert_eq!(result["window"].as_str(), Some("empty"));
        assert!(
            result["models"].as_array().expect("models").is_empty(),
            "近期无记录，models 必须空：{result}"
        );
        let others = result["others"].as_array().expect("others");
        assert_eq!(others.len(), 2, "配置里两个模型都要补齐：{others:?}");
        assert_eq!(others[0]["modelName"].as_str(), Some("model-a"));
        assert_eq!(others[1]["modelName"].as_str(), Some("model-b"));
        assert_eq!(others[0]["providerShortId"].as_u64(), Some(11));
        assert_eq!(others[0]["modelShortId"].as_u64(), Some(7));
        assert!(
            others[0]["successRate"].is_null(),
            "无数据就是无数据，不许写 0.0：{:?}",
            others[0]
        );
        assert_eq!(others[0]["requests"].as_u64(), Some(0));
        assert_eq!(others[0]["tokens"].as_u64(), Some(0));
        assert_eq!(others[0]["pushable"].as_bool(), Some(true));

        let text = provider_tool_output_from_value("team_model", &result);
        assert!(text.contains("model-a"), "回执里要读得到 model-a：{text}");
        assert!(text.contains("model-b"), "回执里要读得到 model-b：{text}");
        assert!(
            text.contains("近期没有请求记录，以下是全部未停用的已配置模型 2 个（已停用的供应商与模型不列出）"),
            "无近期记录时首句要带未停用限定：{text}"
        );
        assert!(
            !text.contains("以下是全部已配置模型"),
            "不带限定的「全部已配置模型」说法不许再出现：{text}"
        );
    }

    /// others 只补「还没在近期段出现过」的模型：近期已有的跳过，已停用供应商 / 模型与
    /// 空模型名都不补，避免把早已下线的条目又推回名单。
    #[test]
    fn team_model_others_should_skip_recent_deprecated_and_empty() {
        let mut config = AppConfig::default();
        config.api_providers = vec![
            others_test_provider(
                "provider-a",
                11,
                "某某供应商",
                false,
                vec![
                    others_test_model("model-a", 7, false),
                    others_test_model("model-b", 8, false),
                    others_test_model("model-deprecated", 9, true),
                    others_test_model("   ", 10, false),
                ],
            ),
            others_test_provider(
                "provider-retired",
                12,
                "已停用供应商",
                true,
                vec![others_test_model("model-hidden", 13, false)],
            ),
        ];
        let rankings = vec![ModelHealthRanking {
            provider_key: "provider-a".to_string(),
            model_name: "model-a".to_string(),
            counters: ModelHealthCounters::default(),
        }];

        let others = team_model_configured_others(&config, &rankings);
        let names: Vec<&str> = others
            .iter()
            .map(|item| item["modelName"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(names, vec!["model-b"], "只补没近期记录且还在用的：{others:?}");
    }

    /// 去重键两侧都要 trim：供应商 id 带空格（手改 JSON）时，统计键已 trim 的那侧
    /// 与未 trim 的配置侧永不相交，同一模型会在近期段和 others 段各列一次。
    #[test]
    fn team_model_others_should_not_duplicate_when_provider_id_has_spaces() {
        let mut config = AppConfig::default();
        config.api_providers = vec![others_test_provider(
            "  provider-spaced  ",
            21,
            "空格供应商",
            false,
            vec![
                others_test_model("model-a", 7, false),
                others_test_model("model-b", 8, false),
            ],
        )];
        let rankings = vec![ModelHealthRanking {
            provider_key: "provider-spaced".to_string(),
            model_name: "model-a".to_string(),
            counters: ModelHealthCounters::default(),
        }];

        let others = team_model_configured_others(&config, &rankings);
        let names: Vec<&str> = others
            .iter()
            .map(|item| item["modelName"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(
            names,
            vec!["model-b"],
            "带空格的 provider id 也要与近期段对上，不重复列 model-a：{others:?}"
        );
    }

    fn info_test_api_config(id: &str, name: &str) -> ApiConfig {
        ApiConfig {
            id: id.to_string(),
            name: name.to_string(),
            allow_concurrent_requests: false,
            api_key: "k".to_string(),
            model: id.rsplit("::").next().unwrap_or(id).to_string(),
            failure_retry_count: 0,
            ..Default::default()
        }
    }

    fn info_test_config() -> AppConfig {
        let mut config = AppConfig::default();
        config.api_providers = vec![others_test_provider(
            "provider-a",
            11,
            "某某供应商",
            false,
            vec![
                others_test_model("model-a", 7, false),
                others_test_model("model-b", 8, false),
            ],
        )];
        config.api_configs = vec![
            info_test_api_config("provider-a::model-a", "model-a"),
            info_test_api_config("provider-a::model-b", "model-b"),
        ];
        config
    }

    /// team_info 的模型映射：显式设过的用自己的值且不标继承；没设过（队员）与队长
    /// 自己没设过都标继承并给生效值，不留空；存量已失效（模型被删）不假装显式。
    #[test]
    fn team_conversation_model_should_distinguish_explicit_from_inherited() {
        let config = info_test_config();

        let explicit = team_conversation_model_json(
            &config,
            Some("provider-a::model-b"),
            Some("provider-a::model-a"),
        );
        assert_eq!(explicit["inherited"].as_bool(), Some(false), "{explicit}");
        assert_eq!(explicit["apiConfigId"].as_str(), Some("provider-a::model-b"));
        assert_eq!(explicit["providerName"].as_str(), Some("某某供应商"));
        assert_eq!(explicit["modelName"].as_str(), Some("model-b"));

        // 队员没设过：值是队长生效值（调用方传入的那个），标继承。
        let inherited = team_conversation_model_json(
            &config,
            None,
            Some("provider-a::model-a"),
        );
        assert_eq!(inherited["inherited"].as_bool(), Some(true), "{inherited}");
        assert_eq!(inherited["apiConfigId"].as_str(), Some("provider-a::model-a"));
        assert_eq!(inherited["providerName"].as_str(), Some("某某供应商"));
        assert_eq!(inherited["modelName"].as_str(), Some("model-a"));

        // 队长自己没设过：同样标继承，值仍是生效链给的那个、不留空。
        let leader_unset = team_conversation_model_json(
            &config,
            Some("  "),
            Some("provider-a::model-a"),
        );
        assert_eq!(leader_unset["inherited"].as_bool(), Some(true), "{leader_unset}");
        assert_eq!(leader_unset["apiConfigId"].as_str(), Some("provider-a::model-a"));

        // 存量指向已被删的模型：回落继承值，不能标成显式在用一个不存在的模型。
        let stale = team_conversation_model_json(
            &config,
            Some("provider-a::gone"),
            Some("provider-a::model-a"),
        );
        assert_eq!(stale["inherited"].as_bool(), Some(true), "{stale}");
        assert_eq!(stale["apiConfigId"].as_str(), Some("provider-a::model-a"));
    }
}
