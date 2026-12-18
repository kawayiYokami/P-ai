// ==================== 队伍议题看板：业务编排 ====================
// 议题存在队长会话的元数据里，这里管「什么写入算合法」：
// 主会话身份、编号分配、状态值合法性、改状态与清空 note 都要求理由。
//
// 读改写都在一次会话元数据更新里完成：校验用副本，全部通过才写回。
// 因此不存在「改了一半失败」的中间态——失败时元数据一行都没动。

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KanbanUpsertResult {
    created: Vec<KanbanIssueView>,
    updated: Vec<KanbanIssueView>,
    /// 不阻断写入的提示：目前只有「区域与其它未完成议题重叠」一种。
    warnings: Vec<String>,
}

// ==================== 名册视角 ====================

/// 构造一块看板的成员视角：名册编号 ⇄ 对外显示名。
///
/// 议题里只存编号，收发边界上才翻译成名字，翻译必须带上名册。
/// 显示名按名册条目渲染（外部智能体 `worker #1` / `worker #2`，内置人格裸名），
/// 同一外部智能体的多个实例才不会在看板上互相覆盖。
/// 只给单条写入与看板页用；概览按编号直接比对，不走这条路径。
fn kanban_board_roster(
    state: &AppState,
    leader_conversation_id: &str,
) -> Result<KanbanBoardRoster, String> {
    let active = team_member_number_roles(state, leader_conversation_id, false)?;
    let all = team_member_number_roles(state, leader_conversation_id, true)?;
    Ok(KanbanBoardRoster::new(active, all))
}

// ==================== 读取 ====================

fn kanban_read_board(
    state: &AppState,
    leader_conversation_id: &str,
) -> Result<(Vec<KanbanIssueEntry>, u32), String> {
    let meta = conversation_service_v2().get_conversation_meta(state, leader_conversation_id)?;
    Ok((meta.issues.clone(), meta.issue_next_number))
}

/// 议题是否存在。只回布尔：给队伍派活那条硬约束用。
pub(crate) fn kanban_issue_exists(
    state: &AppState,
    leader_conversation_id: &str,
    number: u32,
) -> Result<bool, String> {
    let meta = conversation_service_v2().get_conversation_meta(state, leader_conversation_id)?;
    Ok(kanban_find_issue(meta.issues.as_slice(), number).is_some())
}

// ==================== 编号 ====================

fn kanban_find_issue(issues: &[KanbanIssueEntry], number: u32) -> Option<&KanbanIssueEntry> {
    issues.iter().find(|issue| issue.number == number)
}

fn kanban_max_number(issues: &[KanbanIssueEntry]) -> u32 {
    issues.iter().map(|issue| issue.number).max().unwrap_or(0)
}

/// 分配下一个编号。规则与问题共用 `conversation_allocate_number`：
/// 从游标取，游标没建过就以「当前最大 + 1」起步；分配即自增，删除不归还。
fn kanban_allocate_number(issues: &[KanbanIssueEntry], next_number: &mut u32) -> u32 {
    conversation_allocate_number(kanban_max_number(issues), next_number)
}

// ==================== 前台会话定位 ====================

/// 从工具 session_id 取 conversation_id。
/// 主会话的 session_id 也带 `agent::` 前缀，所以不能按「有没有 ::」判断归属，
/// 那会把队长自己一起拒掉；这里只负责取出会话 id，身份交给下面对会话本身判断。
fn kanban_session_conversation_id(session_id: &str) -> Result<String, String> {
    let trimmed = session_id.trim();
    if trimmed.is_empty() {
        return Err("kanban 工具缺少 conversation_id，无法定位当前会话".to_string());
    }
    match delegate_session_conversation_id(trimmed) {
        Some(conversation_id) => Ok(conversation_id),
        // 前端命令直接传的就是 conversation_id，没有 `agent::` 段
        None => Ok(trimmed.to_string()),
    }
}

/// 定位当前会话所属的看板。
/// 看板挂在本地普通会话（kind == chat）上。
/// 普通讨论会话没有独立看板、议题记在父主会话那块板上：经父会话定位到同一块板放行，
/// 判据与讨论提交工具共用 discussion_parent_from_meta 一份（父须为未归档主会话）。
/// 队员会话（带 membership）、秘书会话（父为远程联系人）、委托与远程会话一律不放行。
fn kanban_leader_conversation_id(state: &AppState, session_id: &str) -> Result<String, String> {
    let conversation_id = kanban_session_conversation_id(session_id)?;
    let meta = conversation_service_v2().get_conversation_meta(state, &conversation_id)?;
    if let Some(parent_id) = discussion_parent_from_meta(state, &meta) {
        return Ok(parent_id);
    }
    if meta.conversation_kind.trim() != CONVERSATION_KIND_CHAT
        || meta.is_delegate
        || meta.is_remote_im_contact
        || meta.team.membership.is_some()
    {
        return Err("kanban 只能在主会话使用：队员会话、秘书会话与远程会话没有独立看板，请让队长维护议题"
            .to_string());
    }
    Ok(meta.id.trim().to_string())
}

// ==================== 校验 ====================

/// 改状态的前置校验：状态值有没有变、变了就得说明理由。
///
/// 判据是**这次请求带没带 note**，不是最终存着什么。否则模型把旧值原样带上来
/// 就能过闸，「每次变更都留理由」会退化成「这条议题以前写过理由」。
///
/// 同状态重复写入不算变更，不要求理由；只改标题、只改负责人也走不到这里。
fn kanban_next_state_checked(
    number: u32,
    current_status: &str,
    next_status: &str,
    requested_note: Option<&str>,
) -> Result<(), String> {
    let from = current_status.trim();
    let to = next_status.trim();
    if from == to {
        return Ok(());
    }
    let reason = requested_note.map(str::trim).unwrap_or("");
    if reason.is_empty() {
        return Err(format!(
            "议题 #{number} 要改状态（{from} → {to}），请在 note 里写清这次为什么改：\
             推翻方向、审查打回、用户确认过、卡在什么上都算理由"
        ));
    }
    Ok(())
}

/// note 校验：任何时候都不能被清空。
///
/// 红豆的口径是「不能为空，任何时候」，所以这里不看状态：只要这次传了 note，
/// 它就得有实际内容。空值与纯空白一律拒，避免模型用「顺手带个空串」把上一条
/// 变更理由静默抹掉。不传 note（None）不在校验范围——那表示这次不改 note。
fn kanban_updated_note_checked(number: u32, note: &str) -> Result<String, String> {
    let trimmed = note.trim();
    if trimmed.is_empty() {
        return Err(format!(
            "议题 #{number} 的 note 不能清空：它是这条议题最近一次变更的理由，任何时候都不能为空"
        ));
    }
    Ok(trimmed.to_string())
}

/// blocked 是侧枝，不归任何人办：状态落在 blocked 时把负责人摘掉。
///
/// 与「已完成」同一口径：不摘的话，这条议题会一直占着那名队员的名下，
/// 而 blocked 的议题本来就不会再交给任何人推进。
fn kanban_apply_blocked_assignee_rule(issue: &mut KanbanIssueEntry) {
    if issue.status.trim() != KANBAN_STATUS_BLOCKED {
        return;
    }
    if issue.assignee.kind == KANBAN_ASSIGNEE_NONE {
        return;
    }
    issue.assignee = KanbanAssigneeRef {
        kind: KANBAN_ASSIGNEE_NONE.to_string(),
        member_number: None,
    };
}

/// 写之前核对：`member:<角色名>` 必须是名册里的在队队员。
///
/// 单独留一道预检而不是只在解析时判，是为了保住报错顺序：
/// 格式非法的那几条留给写入层统一报，这里只挑「已经能认出是队员指派」的条目，
/// 否则同一个入参会先报名册错、再报格式错。
fn kanban_validate_member_assignees(
    roster: &KanbanBoardRoster,
    items: &[KanbanIssueUpsertItem],
) -> Result<(), String> {
    let requested = items
        .iter()
        .filter_map(|item| item.assignee.as_deref())
        .filter_map(|raw| kanban_assignee_from_wire(raw).ok())
        .filter(|(kind, _)| kind == KANBAN_ASSIGNEE_MEMBER)
        .filter_map(|(_, role)| role)
        .collect::<Vec<_>>();
    if requested.is_empty() {
        return Ok(());
    }
    let known = roster.active_roles();
    let missing = requested
        .iter()
        .filter(|role| !known.iter().any(|value| value.trim() == role.trim()))
        .cloned()
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return Ok(());
    }
    // 报错要带上可选角色：模型只看到「不存在」，下一轮还会随便猜一个名字。
    let available = if known.is_empty() {
        "（当前没有在队队员）".to_string()
    } else {
        known.join(" / ")
    };
    Err(format!(
        "议题负责人不能指派给不在队的角色：{}；当前在队角色：{available}。不分配请用 none",
        missing.join("、")
    ))
}


// ==================== 写入 ====================

/// 一个队员同时只能绑定一条在办议题。
///
/// 多条会让「他现在做的是哪件」无从回答：传信自动置进行中、汇报回写、会话概览都只认
/// 一条，多出来的那条会永远停在旧状态上没人管。
///
/// 只查这一批里**被改指派**的成员：看板上早就有历史数据（同一人挂几条），若为了它们
/// 把整次写入判失败，谁都写不进去了。给他新绑一条时才报错并列出他名下全部在办编号，
/// 让队长先收口——这和父子链校验只查本批动过的议题是同一个口径。
fn kanban_validate_single_active_issue_per_member(
    issues: &[KanbanIssueEntry],
    reassigned_members: &[u32],
) -> Result<(), String> {
    for member_number in reassigned_members {
        let active = issues
            .iter()
            .filter(|issue| {
                issue.assignee.kind.trim() == KANBAN_ASSIGNEE_MEMBER
                    && issue.assignee.member_number == Some(*member_number)
                    && kanban_status_occupies_member(&issue.status)
            })
            .collect::<Vec<_>>();
        if active.len() <= 1 {
            continue;
        }
        let listed = active
            .iter()
            .map(|issue| format!("#{}「{}」", issue.number, issue.title.trim()))
            .collect::<Vec<_>>()
            .join("、");
        return Err(format!(
            "一个队员同时只能绑定一条在办议题：他名下现在还挂着 {listed}；请先把其中一条推到已完成或改派给别人，再把新的绑给他。"
        ));
    }
    Ok(())
}

/// 批量写入。编号不存在一律报错，绝不静默新建——
/// 队长以为在改旧题、实际悄悄新建了一条，比报错严重得多。
///
/// 在副本上做完全部校验与修改，最后一次性写回：任何一步失败，元数据一行都没动。
fn kanban_apply_upsert_in(
    issues: &mut Vec<KanbanIssueEntry>,
    next_number: &mut u32,
    roster: &KanbanBoardRoster,
    items: &[KanbanIssueUpsertItem],
) -> Result<KanbanUpsertResult, String> {
    if items.is_empty() {
        return Err("kanban upsert 至少要提供一条议题".to_string());
    }

    let mut draft = issues.clone();
    let mut draft_next_number = *next_number;

    // 编号预检：整批里只要有一个编号不存在，整批失败，不做部分成功。
    let missing = items
        .iter()
        .filter_map(|item| item.issue_number)
        .filter(|number| kanban_find_issue(draft.as_slice(), *number).is_none())
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(format!(
            "议题编号不存在：{}；编号不会自动新建，请先确认看板上现有的编号",
            missing
                .iter()
                .map(|number| format!("#{number}"))
                .collect::<Vec<_>>()
                .join("、")
        ));
    }

    let mut created = Vec::new();
    let mut updated = Vec::new();
    // 这一批动过的议题：父链与区域只在它们身上跑，旧数据里的断链不该让无关写入连带失败。
    let mut touched_numbers = Vec::<u32>::new();
    // 这一批里被改指派的成员：一人一条在办的校验只在他们身上跑。
    let mut reassigned_members = Vec::<u32>::new();

    for item in items {
        let now = now_utc_rfc3339();
        match item.issue_number {
            Some(number) => {
                let index = draft
                    .iter()
                    .position(|issue| issue.number == number)
                    .ok_or_else(|| format!("议题 #{number} 不存在"))?;

                if let Some(title) = item.title.as_deref() {
                    let title = title.trim();
                    if title.is_empty() {
                        return Err(format!("议题 #{number} 的标题不能为空"));
                    }
                    draft[index].title = title.to_string();
                }
                if let Some(status) = item.status.as_deref() {
                    let next_status = kanban_status_normalized(status).ok_or_else(|| {
                        format!(
                            "议题 #{number} 的状态非法：{}；可选 {}",
                            status.trim(),
                            KANBAN_STATUSES.join(" / ")
                        )
                    })?;
                    kanban_next_state_checked(
                        number,
                        &draft[index].status,
                        next_status,
                        item.note.as_deref(),
                    )?;
                    // 从已完成重开回在办，等于他又接了这条活——同样要受「一人一条在办」约束。
                    let was_occupying = kanban_status_occupies_member(&draft[index].status);
                    draft[index].status = next_status.to_string();
                    if !was_occupying
                        && kanban_status_occupies_member(&draft[index].status)
                        && draft[index].assignee.kind.trim() == KANBAN_ASSIGNEE_MEMBER
                    {
                        if let Some(member_number) = draft[index].assignee.member_number {
                            reassigned_members.push(member_number);
                        }
                    }
                }
                if let Some(assignee) = item.assignee.as_deref() {
                    let resolved = roster.resolve_assignee(assignee)?;
                    if let (Some(number), true) = (
                        resolved.member_number,
                        resolved.kind.trim() == KANBAN_ASSIGNEE_MEMBER,
                    ) {
                        if draft[index].assignee.member_number != Some(number) {
                            reassigned_members.push(number);
                        }
                    }
                    draft[index].assignee = resolved;
                }
                // note 任何时候都不能被清空：判据与状态无关，
                // 即使这次同时把状态写成同一格（kanban_next_state_checked 直接放行），
                // 也不能顺手把 note 抹成空串。
                if let Some(note) = item.note.as_deref() {
                    draft[index].note = kanban_updated_note_checked(number, note)?;
                }
                if let Some(parent) = item.parent_number {
                    draft[index].parent_number = Some(parent);
                }
                if let Some(worktree) = item.worktree.as_deref() {
                    draft[index].worktree = worktree.trim().to_string();
                }
                if let Some(scopes) = item.write_scopes.as_deref() {
                    draft[index].write_scopes = kanban_normalize_write_scopes(scopes);
                }
                kanban_apply_blocked_assignee_rule(&mut draft[index]);
                draft[index].updated_at = now.clone();
                draft[index].version += 1;
                touched_numbers.push(number);
                let view = kanban_issue_view(&draft[index], roster);
                updated.push(view);
            }
            None => {
                let title = item
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| "新建议题必须提供 title".to_string())?;
                // 新建可以指定状态：不传就落在待议。
                let status = match item
                    .status
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    Some(raw) => kanban_status_normalized(raw)
                        .ok_or_else(|| {
                            format!(
                                "kanban.status 非法：{raw}；可选 {}",
                                KANBAN_STATUSES.join(" / ")
                            )
                        })?
                        .to_string(),
                    None => KANBAN_STATUS_DISCUSSING.to_string(),
                };
                // 理由必填同样适用于新建：为什么把这件事记进看板得说清楚。
                let note = item
                    .note
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| {
                        "新建议题必须在 note 里写明理由：为什么要把这件事记进看板".to_string()
                    })?
                    .to_string();
                let assignee = match item.assignee.as_deref() {
                    Some(raw) => roster.resolve_assignee(raw)?,
                    // 没写负责人就是队长自己：新建出来没人认领的活，默认落回派活的人身上。
                    None => KanbanAssigneeRef {
                        kind: KANBAN_ASSIGNEE_LEADER.to_string(),
                        member_number: None,
                    },
                };
                if let Some(number) = assignee.member_number {
                    if assignee.kind.trim() == KANBAN_ASSIGNEE_MEMBER {
                        reassigned_members.push(number);
                    }
                }
                let number = kanban_allocate_number(draft.as_slice(), &mut draft_next_number);
                let mut issue = KanbanIssueEntry {
                    number,
                    title: title.to_string(),
                    status,
                    assignee,
                    note,
                    plan_path: String::new(),
                    parent_number: item.parent_number,
                    worktree: item
                        .worktree
                        .as_deref()
                        .map(|worktree| worktree.trim().to_string())
                        .unwrap_or_default(),
                    write_scopes: item
                        .write_scopes
                        .as_deref()
                        .map(kanban_normalize_write_scopes)
                        .unwrap_or_default(),
                    created_at: now.clone(),
                    updated_at: now,
                    version: 0,
                };
                kanban_apply_blocked_assignee_rule(&mut issue);
                touched_numbers.push(number);
                let view = kanban_issue_view(&issue, roster);
                draft.push(issue);
                created.push(view);
            }
        }
    }

    // 整批改完再统一校验父子关系：同一批里「先建父、后挂子」不该被逐条判成父议题不存在。
    kanban_validate_parent_links(draft.as_slice(), &touched_numbers)?;
    kanban_validate_done_children(draft.as_slice(), &touched_numbers)?;
    kanban_validate_single_active_issue_per_member(draft.as_slice(), &reassigned_members)?;
    let warnings = kanban_write_scope_overlap_warnings(draft.as_slice(), &touched_numbers);

    *issues = draft;
    *next_number = draft_next_number;
    Ok(KanbanUpsertResult {
        created,
        updated,
        warnings,
    })
}

/// 父议题链校验：必须存在、不能指向自己、不能成环。
///
/// 成环必须拦：环一旦成型，「子议题没完成就不许父议题 done」会永远解不开。
/// 只校验这一批动过的议题——旧数据里就算有一条断链，也不该让一次无关的写入连带失败。
fn kanban_validate_parent_links(
    issues: &[KanbanIssueEntry],
    numbers: &[u32],
) -> Result<(), String> {
    for number in numbers {
        let Some(issue) = kanban_find_issue(issues, *number) else {
            continue;
        };
        let Some(parent) = issue.parent_number else {
            continue;
        };
        if parent == *number {
            return Err(format!("议题 #{number} 不能把自己设成父议题"));
        }
        if kanban_find_issue(issues, parent).is_none() {
            return Err(format!(
                "议题 #{number} 的父议题 #{parent} 不存在；父议题必须是同一看板上已有的编号"
            ));
        }
        // 祖先链只沿父指针走：走回自己就是环。深度设上限，病态数据不能把遍历拖死。
        let mut cursor = Some(parent);
        let mut depth = 0usize;
        while let Some(current) = cursor {
            if current == *number {
                return Err(format!(
                    "议题 #{number} 的父议题链回到了自己（经过 #{parent}）；成环会让父子完成门槛永远解不开，请换一个父议题"
                ));
            }
            depth += 1;
            if depth > KANBAN_PARENT_CHAIN_DEPTH_LIMIT {
                return Err(format!(
                    "议题 #{number} 的父议题链超过 {KANBAN_PARENT_CHAIN_DEPTH_LIMIT} 层，疑似成环，请人工核对后再写"
                ));
            }
            cursor = kanban_find_issue(issues, current).and_then(|issue| issue.parent_number);
        }
    }
    Ok(())
}

/// 子议题还有没完成的，父议题不许 set done：直接拒绝，并点名是哪几条、当前什么状态。
///
/// 只看直接子议题，不递归：更深的那层会在它自己的父议题上被同一条规则拦住。
///
/// 校验范围是本批动过的议题：它自己变 done、或者它下面新挂了子议题。
/// 「新挂未完成子议题到已是 done 的父议题下」也必须被拦——那是同一不变量从另一头被打破。
fn kanban_validate_done_children(
    issues: &[KanbanIssueEntry],
    touched_numbers: &[u32],
) -> Result<(), String> {
    for issue in issues {
        if issue.status.trim() != KANBAN_STATUS_DONE {
            continue;
        }
        let self_touched = touched_numbers.contains(&issue.number);
        let child_touched = issues.iter().any(|child| {
            child.parent_number == Some(issue.number) && touched_numbers.contains(&child.number)
        });
        if !self_touched && !child_touched {
            continue;
        }
        let unfinished = kanban_unfinished_children(issues, issue.number);
        if unfinished.is_empty() {
            continue;
        }
        return Err(format!(
            "议题 #{} 还有未完成的子议题：{}；子议题全部完成之前不能把父议题设为 done，也不能往它下面挂新议题",
            issue.number,
            unfinished.join("、")
        ));
    }
    Ok(())
}

/// 某条议题名下未完成的直接子议题，形如 `#2（todo）`。
fn kanban_unfinished_children(issues: &[KanbanIssueEntry], number: u32) -> Vec<String> {
    issues
        .iter()
        .filter(|issue| issue.parent_number == Some(number))
        .filter(|issue| issue.status.trim() != KANBAN_STATUS_DONE)
        .map(|issue| format!("#{}（{}）", issue.number, issue.status.trim()))
        .collect()
}

/// 区域与同一看板上其它未完成议题重叠时给一句提示——只提示，不影响写入。
///
/// 「未完成」= 状态不是 done，blocked 也算未完成。判据走路径分段，不走字符串前缀。
fn kanban_write_scope_overlap_warnings(
    issues: &[KanbanIssueEntry],
    numbers: &[u32],
) -> Vec<String> {
    let mut warnings = Vec::<String>::new();
    for number in numbers {
        let Some(issue) = kanban_find_issue(issues, *number) else {
            continue;
        };
        if issue.write_scopes.is_empty() {
            continue;
        }
        for other in issues {
            if other.number == *number || other.status.trim() == KANBAN_STATUS_DONE {
                continue;
            }
            let mut overlapping_scopes = Vec::<String>::new();
            for scope in &issue.write_scopes {
                let hits = other
                    .write_scopes
                    .iter()
                    .any(|other_scope| kanban_scopes_overlap(scope, other_scope));
                if hits && !overlapping_scopes.iter().any(|hit| hit == scope) {
                    overlapping_scopes.push(scope.clone());
                }
            }
            if overlapping_scopes.is_empty() {
                continue;
            }
            warnings.push(format!(
                "议题 #{number} 的区域与未完成议题 #{}（{}）重叠：{}；写入已生效，需要串行就自己协调",
                other.number,
                other.status.trim(),
                overlapping_scopes.join("、")
            ));
        }
    }
    warnings
}

pub(crate) fn kanban_apply_upsert(
    state: &AppState,
    leader_conversation_id: &str,
    items: &[KanbanIssueUpsertItem],
) -> Result<KanbanUpsertResult, String> {
    kanban_apply_upsert_with_plan_impl(state, leader_conversation_id, items, None)
}

/// 同一次写入里同时做议题变更与计划字段绑定：只提交一次、只广播一次。
pub(crate) fn kanban_apply_upsert_with_plan(
    state: &AppState,
    leader_conversation_id: &str,
    items: &[KanbanIssueUpsertItem],
    plan_update: Option<(u32, &str)>,
) -> Result<KanbanUpsertResult, String> {
    kanban_apply_upsert_with_plan_impl(state, leader_conversation_id, items, plan_update)
}

fn kanban_apply_upsert_with_plan_impl(
    state: &AppState,
    leader_conversation_id: &str,
    items: &[KanbanIssueUpsertItem],
    plan_update: Option<(u32, &str)>,
) -> Result<KanbanUpsertResult, String> {
    if items.is_empty() && plan_update.is_none() {
        return Err("kanban upsert 至少要提供一条议题".to_string());
    }
    let roster = kanban_board_roster(state, leader_conversation_id)?;
    kanban_validate_member_assignees(&roster, items)?;
    kanban_commit_with(state, leader_conversation_id, |issues, next_number| {
        let result = if items.is_empty() {
            KanbanUpsertResult {
                created: Vec::new(),
                updated: Vec::new(),
                warnings: Vec::new(),
            }
        } else {
            kanban_apply_upsert_in(issues, next_number, &roster, items)?
        };
        if let Some((number, plan_path)) = plan_update {
            kanban_set_plan_in(issues, number, plan_path)?;
        }
        Ok(result)
    })
}

/// 看板写入的唯一出口：读出议题与编号游标 → 在副本上做完全部变更与校验
/// → 统一按最终状态摘负责人 → 写回 → 广播一次。变更闭包返回 Err 时什么都不写、也不广播。
fn kanban_commit_with<T>(
    state: &AppState,
    leader_conversation_id: &str,
    mutate: impl FnOnce(&mut Vec<KanbanIssueEntry>, &mut u32) -> Result<T, String>,
) -> Result<T, String> {
    let mut outcome: Option<T> = None;
    state_update_conversation_metadata_cached(state, leader_conversation_id, |conversation| {
        let mut issues = conversation.issues.clone();
        let mut next_number = conversation.issue_next_number;
        let result = mutate(&mut issues, &mut next_number)?;
        kanban_enforce_terminal_assignee(&mut issues);
        conversation.issues = issues;
        conversation.issue_next_number = next_number;
        outcome = Some(result);
        Ok(())
    })?;
    let result = outcome.ok_or_else(|| "写入议题后未能取得结果".to_string())?;
    kanban_emit_updated(state, leader_conversation_id);
    Ok(result)
}

/// 阻塞与已完成都不归任何人办：统一出口按最终状态摘掉负责人。
/// 历史里残留负责人的旧数据也顺手清掉（不动版本号与更新时间）。
fn kanban_enforce_terminal_assignee(issues: &mut [KanbanIssueEntry]) {
    for issue in issues {
        let status = issue.status.trim();
        if status != KANBAN_STATUS_BLOCKED && status != KANBAN_STATUS_DONE {
            continue;
        }
        if issue.assignee.kind.trim() == KANBAN_ASSIGNEE_NONE && issue.assignee.member_number.is_none() {
            continue;
        }
        issue.assignee = KanbanAssigneeRef {
            kind: KANBAN_ASSIGNEE_NONE.to_string(),
            member_number: None,
        };
    }
}

/// 回执里的待办提醒：看板当前处于待办的议题（编号 + 标题，按编号升序）。
/// 看板没有待办时返回 None，整段不输出。
pub(crate) fn kanban_pending_todo_reminder(
    state: &AppState,
    leader_conversation_id: &str,
) -> Option<String> {
    let (issues, _) = kanban_read_board(state, leader_conversation_id).ok()?;
    let mut pending = issues
        .iter()
        .filter(|issue| issue.status.trim() == KANBAN_STATUS_TODO)
        .collect::<Vec<_>>();
    pending.sort_by_key(|issue| issue.number);
    if pending.is_empty() {
        return None;
    }
    let listed = pending
        .iter()
        .map(|issue| format!("#{} {}", issue.number, issue.title.trim()))
        .collect::<Vec<_>>()
        .join("；");
    Some(format!("待办还挂着：{listed}。请及时安排。"))
}

/// 用户在看板上点「通过」：把待审查推进到已完成。
/// 只在当前状态是待审时才推进，和队长工具调用撞车时先到先得；
/// 后到的一侧拿到「状态不符」而不是覆盖。
fn kanban_apply_approve(
    state: &AppState,
    leader_conversation_id: &str,
    number: u32,
    note: &str,
) -> Result<KanbanIssueView, String> {
    let roster = kanban_board_roster(state, leader_conversation_id)?;
    kanban_commit_with(state, leader_conversation_id, |issues, _next_number| {
        kanban_approve_in(issues, &roster, number, note)
    })
}

fn kanban_approve_in(
    issues: &mut [KanbanIssueEntry],
    roster: &KanbanBoardRoster,
    number: u32,
    note: &str,
) -> Result<KanbanIssueView, String> {
    let now = now_utc_rfc3339();
    let note = note.trim();
    let note = if note.is_empty() {
        "用户在队伍议题看板上确认通过"
    } else {
        note
    };
    // 同一条不变量在这一侧也要守：子议题没全部完成，用户点通过同样不能推成 done。
    let unfinished = kanban_unfinished_children(issues, number);
    if !unfinished.is_empty() {
        return Err(format!(
            "议题 #{number} 还有未完成的子议题：{}；子议题全部完成之前不能通过成 done",
            unfinished.join("、")
        ));
    }
    let issue = issues
        .iter_mut()
        .find(|issue| issue.number == number)
        .ok_or_else(|| format!("议题 #{number} 不存在"))?;
    if issue.status.trim() != KANBAN_STATUS_IN_REVIEW {
        let current = issue.status.trim().to_string();
        return Err(format!(
            "议题 #{number} 当前状态是「{current}」，只有「待审查」才能点通过"
        ));
    }
    issue.status = KANBAN_STATUS_DONE.to_string();
    issue.note = note.to_string();
    issue.updated_at = now;
    issue.version += 1;
    // 已完成不归任何人办：用户点通过也要把人摘下来，否则这条议题会一直占着那名队员。
    issue.assignee = KanbanAssigneeRef {
        kind: KANBAN_ASSIGNEE_NONE.to_string(),
        member_number: None,
    };
    Ok(kanban_issue_view(issue, roster))
}

// ==================== 对外查询 ====================

/// 看板页与工具 list 用。
/// `assignee_role` 按角色名过滤，内部翻成名册编号再比——外部认名字，内部认编号。
fn kanban_board_list(
    state: &AppState,
    leader_conversation_id: &str,
    statuses: &[&str],
    assignee_kind: Option<&str>,
    assignee_role: Option<&str>,
) -> Result<Vec<KanbanIssueView>, String> {
    let (issues, _) = kanban_read_board(state, leader_conversation_id)?;
    let roster = kanban_board_roster(state, leader_conversation_id)?;
    Ok(kanban_board_list_in(
        &issues,
        &roster,
        statuses,
        assignee_kind,
        assignee_role,
    ))
}

fn kanban_board_list_in(
    issues: &[KanbanIssueEntry],
    roster: &KanbanBoardRoster,
    statuses: &[&str],
    assignee_kind: Option<&str>,
    assignee_role: Option<&str>,
) -> Vec<KanbanIssueView> {
    let requested_role = assignee_role
        .map(str::trim)
        .filter(|role| !role.is_empty());
    let wanted_number = match requested_role {
        Some(role) => match roster.member_number_of_role(role) {
            Some(number) => Some(number),
            // 给了角色却查不到编号，说明这个人不在在队名册里：过滤成空，
            // 不能退化成「这个维度不生效」把整块板漏出去。
            None => return Vec::new(),
        },
        None => None,
    };
    let mut views = Vec::new();
    for issue in issues {
        if !statuses.is_empty()
            && !statuses
                .iter()
                .any(|wanted| issue.status.trim() == wanted.trim())
        {
            continue;
        }
        if let Some(kind) = assignee_kind {
            if issue.assignee.kind.trim() != kind.trim() {
                continue;
            }
        }
        if let Some(number) = wanted_number {
            if issue.assignee.member_number != Some(number) {
                continue;
            }
        }
        views.push(kanban_issue_view(issue, roster));
    }
    views
}

/// 一块看板的读取缓存：整批概览里同一块板只读一次会话元数据。
///
/// 概览按名册编号直接比对，不构造角色名——那需要为每名队员各读一次会话，
/// 而首页是高频路径，不该为显示一个议题标题付出这个代价。
pub(crate) struct KanbanSession {
    boards: std::collections::HashMap<String, Vec<KanbanIssueEntry>>,
}

impl KanbanSession {
    pub(crate) fn new() -> Self {
        Self {
            boards: std::collections::HashMap::new(),
        }
    }

    fn board(&mut self, state: &AppState, leader_conversation_id: &str) -> &[KanbanIssueEntry] {
        let leader = leader_conversation_id.trim();
        if !self.boards.contains_key(leader) {
            let issues = match kanban_read_board(state, leader) {
                Ok((issues, _)) => issues,
                Err(err) => {
                    runtime_log_warn(format!(
                        "[系统] 看板 跳过 任务=读取在办议题 错误={err}"
                    ));
                    Vec::new()
                }
            };
            self.boards.insert(leader.to_string(), issues);
        }
        self.boards
            .get(leader)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// 某名队员名下的在办议题。一个人可以同时挂多条在办，
    /// 这里取编号最小那条：选择要确定，不随读顺序变，也不擅自改板。
    pub(crate) fn active_issue_for_member(
        &mut self,
        state: &AppState,
        leader_conversation_id: &str,
        member_number: u32,
    ) -> Option<KanbanActiveIssueSummary> {
        let issues = self.board(state, leader_conversation_id);
        issues
            .iter()
            .filter(|issue| {
                issue.assignee.kind.trim() == KANBAN_ASSIGNEE_MEMBER
                    && issue.assignee.member_number == Some(member_number)
                    && kanban_status_occupies_member(&issue.status)
            })
            .min_by_key(|issue| issue.number)
            .map(|issue| KanbanActiveIssueSummary {
                number: issue.number,
                title: issue.title.clone(),
                status: issue.status.clone(),
            })
    }
}
