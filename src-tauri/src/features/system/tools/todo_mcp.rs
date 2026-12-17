const TODO_TOOL_NAME: &str = "update_todo";
const WRAP_UP_TOOL_NAME: &str = "wrap_up";
const MARK_CHAPTER_TOOL_NAME: &str = "mark_chapter";
const MARK_CHAPTER_TITLE_MAX_CHARS: usize = 40;

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MarkChapterRequest {
    title: String,
    #[serde(default)]
    summary: Option<String>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WrapUpRequest {
    recap: String,
    #[serde(default)]
    ask: Option<String>,
    #[serde(default)]
    actions: Option<Vec<String>>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TodoWriteRequest {
    #[serde(default)]
    todos: Option<Vec<TodoWireItem>>,
    #[serde(default)]
    advance: Option<bool>,
    #[serde(default)]
    done: Option<Vec<usize>>,
    #[serde(default)]
    start: Option<usize>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TodoWireItem {
    content: String,
    status: String,
}

fn todo_status_normalized(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pending" => Some("pending"),
        "in_progress" => Some("in_progress"),
        "completed" => Some("completed"),
        _ => None,
    }
}

fn todo_items_normalized(items: &[TodoWireItem]) -> Result<Vec<ConversationTodoItem>, String> {
    let mut normalized = Vec::<ConversationTodoItem>::new();
    let mut in_progress_count = 0usize;
    for item in items {
        let content = item.content.trim();
        if content.is_empty() {
            return Err("todo.content 不能为空".to_string());
        }
        let status = todo_status_normalized(&item.status)
            .ok_or_else(|| format!("todo.status 非法：{}", item.status.trim()))?;
        if status == "in_progress" {
            in_progress_count += 1;
        }
        normalized.push(ConversationTodoItem {
            content: content.to_string(),
            status: status.to_string(),
        });
    }
    if in_progress_count > 1 {
        return Err("todo 同时只能有一个 in_progress".to_string());
    }
    Ok(normalized)
}

fn todo_apply_write_request(
    current: &[ConversationTodoItem],
    request: &TodoWriteRequest,
) -> Result<(Vec<ConversationTodoItem>, bool), String> {
    let has_todos = request.todos.is_some();
    let has_advance = request.advance == Some(true);
    let has_done_or_start = request.done.is_some() || request.start.is_some();

    if has_todos && (has_advance || has_done_or_start) {
        return Err(
            "update_todo 的 todos（全量建表/重设）不能与 advance/done/start 混用，请二选一"
                .to_string(),
        );
    }
    if has_advance && has_done_or_start {
        return Err("update_todo 的 advance=true 不能与 done/start 混用".to_string());
    }
    if !has_todos && !has_advance && !has_done_or_start {
        return Err(
            "update_todo 参数缺失：请传入 todos（建表/重设）、advance: true（推进下一步）或 done/start（按 1-based 序号跳步）"
                .to_string(),
        );
    }

    if let Some(raw_todos) = &request.todos {
        let normalized = todo_items_normalized(raw_todos)?;
        let is_initial_create = current.is_empty() && !normalized.is_empty();
        return Ok((normalized, is_initial_create));
    }

    if current.is_empty() {
        return Err("当前没有活动中的任务清单，请先传入 todos 创建完整清单。".to_string());
    }

    let mut next = current.to_vec();
    if has_advance {
        if let Some(active_idx) = next.iter().position(|item| item.status == "in_progress") {
            next[active_idx].status = "completed".to_string();
            let next_pending_idx = next
                .iter()
                .enumerate()
                .skip(active_idx + 1)
                .find(|(_, item)| item.status == "pending")
                .map(|(idx, _)| idx)
                .or_else(|| next.iter().position(|item| item.status == "pending"));
            if let Some(next_idx) = next_pending_idx {
                next[next_idx].status = "in_progress".to_string();
            }
        } else if let Some(next_idx) = next.iter().position(|item| item.status == "pending") {
            next[next_idx].status = "in_progress".to_string();
        }
        return Ok((next, false));
    }

    let total = next.len();
    let done_indices = request.done.as_deref().unwrap_or(&[]);
    for &idx in done_indices {
        if idx == 0 || idx > total {
            return Err(format!(
                "done 中的步骤序号 {idx} 超出范围（当前清单共 {total} 步，序号从 1 开始）"
            ));
        }
    }
    if let Some(start_idx) = request.start {
        if start_idx == 0 || start_idx > total {
            return Err(format!(
                "start 步骤序号 {start_idx} 超出范围（当前清单共 {total} 步，序号从 1 开始）"
            ));
        }
        if done_indices.contains(&start_idx) {
            return Err(format!("步骤 {start_idx} 不能同时出现在 done 和 start 中"));
        }
    } else if done_indices.is_empty() {
        return Err("update_todo 的 done 不能为空，或请同时指定 start".to_string());
    }

    for &idx in done_indices {
        next[idx - 1].status = "completed".to_string();
    }
    if let Some(start_idx) = request.start {
        for (idx, item) in next.iter_mut().enumerate() {
            if idx != start_idx - 1 && item.status == "in_progress" {
                item.status = "pending".to_string();
            }
        }
        next[start_idx - 1].status = "in_progress".to_string();
    }
    Ok((next, false))
}

#[cfg(test)]
fn todo_items_normalized_from_tool_args(
    tool_args: &str,
) -> Result<Vec<ConversationTodoItem>, String> {
    let request = serde_json::from_str::<TodoWriteRequest>(tool_args)
        .map_err(|err| format!("todo 参数不是合法 JSON：{err}"))?;
    let raw_todos = request
        .todos
        .as_deref()
        .ok_or_else(|| "缺少 todos 参数".to_string())?;
    todo_items_normalized(raw_todos)
}

fn todo_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        TODO_TOOL_NAME,
        "更新展示在用户最新消息下方的回合任务清单（纯内存态，仅在当前回合跟踪进度）。\n\
         - 首次建表：与本回合的**第一个**工具调用（哪怕只是读文件或列目录）在同一条消息里并行发出，传入完整 `todos` 数组（建议 3~7 步，简短祈使短语、不编号），正在开始的那步标为 `in_progress`，其余 `pending`。\n\
         - 顺序推进：每完成当前步骤并开始下一步时，传 `{\"advance\": true}`，与开始下一步的工具调用在同一条消息里并行发出（自动将当前 `in_progress` 标为 `completed`，并把下一条 `pending` 设为 `in_progress`；若已无 `pending` 则全部标记完成）。\n\
         - 乱序/跳步：传 `{\"done\": [2], \"start\": 4}`（1-based 序号），标记指定步骤完成并切换到目标步骤。\n\
         - 重设计划：仅当计划方向被推翻需要重排步骤时，再次传入完整 `todos` 覆盖旧清单。\n\
         - 状态约束：工作时始终保持**恰好 1 条** `in_progress`；全部完成时 **0 条** `in_progress`（最后一步通过 `advance`/`done` 或完整 `todos` 标为 `completed`；可用空数组清空清单，但通常无需这么做；若紧接着调用 `wrap_up` 收尾，则由 `wrap_up` 自动勾掉并收起，无需再补调本工具）。不要在回复正文里再写编号计划列表。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "todos": {
                    "type": "array",
                    "description": "完整任务清单（仅在首次建表或推翻重设计划时传入）。步骤应简短祈使（约 3~15 字，不编号），工作时恰好 1 条 in_progress，完成收尾时全部标为 completed；可用空数组清空清单，但通常无需这么做。",
                    "items": {
                        "type": "object",
                        "properties": {
                            "content": { "type": "string", "description": "简短祈使短语（不编号，约 3~15 字）" },
                            "status": {
                                "type": "string",
                                "enum": ["pending", "in_progress", "completed"],
                                "description": "步骤状态；同一时刻最多 1 条 in_progress"
                            }
                        },
                        "required": ["content", "status"]
                    }
                },
                "advance": {
                    "type": "boolean",
                    "description": "传 true 推进下一步：将当前 in_progress 标为 completed，并把下一条 pending 设为 in_progress；若已无 pending 则全部标为 completed 并收起。"
                },
                "done": {
                    "type": "array",
                    "description": "乱序完成指定步骤（1-based 序号列表，如 [1, 3]），将这些步骤标为 completed。",
                    "items": { "type": "integer", "minimum": 1 }
                },
                "start": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "乱序切换正在执行的步骤（1-based 序号），将该步骤设为 in_progress（可与 done 同传）。"
                }
            },
            "required": []
        }),
    )
}

fn todo_items_all_completed(items: &[ConversationTodoItem]) -> bool {
    !items.is_empty() && items.iter().all(|item| item.status == "completed")
}

fn todo_response_text(
    items: &[ConversationTodoItem],
    is_initial_create: bool,
    wrap_up_enabled: bool,
) -> String {
    if items.is_empty() {
        return "任务清单已收起。".to_string();
    }
    let total = items.len();
    let completed = items.iter().filter(|item| item.status == "completed").count();
    let active_idx = items.iter().position(|item| item.status == "in_progress");

    if todo_items_all_completed(items) {
        if wrap_up_enabled {
            return format!(
                "清单已全部完成（{completed}/{total}），界面已收起。若本回合工作已结束，请先调用 wrap_up 记录收尾状态，再输出最终回复。"
            );
        }
        return format!("清单已全部完成（{completed}/{total}），界面已收起。");
    }

    if is_initial_create {
        return match active_idx {
            Some(0) => format!("任务清单已展示（共 {total} 步）。"),
            Some(idx) => format!("任务清单已展示（共 {total} 步，第 {}/{total} 步进行中）。", idx + 1),
            None => format!(
                "任务清单已展示（共 {total} 步，当前无进行中步骤）。开始执行前请先将目标步骤标为 in_progress。"
            ),
        };
    }

    match active_idx {
        Some(idx) => format!(
            "清单已更新：第 {}/{total} 步进行中（已完成 {completed}/{total}）。",
            idx + 1
        ),
        None => format!(
            "清单已更新（已完成 {completed}/{total}，当前无进行中步骤）。开始下一步前请先传 {{\"advance\": true}} 或指定 in_progress。"
        ),
    }
}

fn todo_markdown_block(items: &[ConversationTodoItem]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut lines = vec!["## Current Todo List".to_string(), String::new()];
    for item in items {
        lines.push(format!(
            "- [{}] {}",
            item.status.trim(),
            item.content.trim()
        ));
    }
    Some(lines.join("\n"))
}

fn build_todo_guide_block(wrap_up_enabled: bool) -> String {
    let mut lines = vec![
        "用户是通过应用界面固定展示在最新消息下方的任务清单来跟进进度的，**而不是靠读你的过程消息**，因此维护清单就是完成这项任务本身的一部分。".to_string(),
        "- **唯一进度通道**：`update_todo` 是界面唯一展示的任务清单。不要在回复正文里再把计划写成编号列表（固定显示的清单就是计划），也不要用过程消息口头播报做到第几步。".to_string(),
        "- **何时建清单**：凡是涉及修改文件、执行多条命令或多步骤协作的请求（实现并测试、先查后修、用户列出的多件事），都必须建清单；仅单条命令即可回答或纯对话时跳过。".to_string(),
        "- **首调并行铁律**：需要建清单的回合，**第一个工具调用（哪怕只是读一个文件或列目录）必须与 `update_todo` 在同一条消息里并行发出**并携带完整 `todos`。不要先查几轮再建清单，也永远不要单独为 `update_todo` 发一条消息。".to_string(),
        "- **增量推进并行**：每完成当前步骤并开始下一步时，传 `{\"advance\": true}`（或乱序用 `{\"done\": [2], \"start\": 4}`）**随同下一步的工具调用在同一条消息里并行发出**，不额外消耗往返。仅当计划方向推翻重排时，才重发完整 `todos` 覆盖旧清单。".to_string(),
    ];
    if wrap_up_enabled {
        lines.push(
            "- **状态与完成约束**：建议保持 3~7 步、简短祈使短语（不编号）；工作时始终保持**恰好 1 条** `in_progress`，全部完成时 **0 条** `in_progress`（最后一步通过 `advance`/`done` 或完整列表全部标为 `completed`；可用空数组清空清单，但通常无需这么做）。若工作已收尾并准备调用 `wrap_up`，直接调用 `wrap_up` 即可自动勾掉全部步骤并收起清单，无需再补调 `update_todo`。".to_string(),
        );
        lines.push(
            "- **变更与打断**：清单为内存态（调度被打断时系统会自动重置）。当方向被推翻或用户中途发来新指令时，立即用 `todos` 重发新的完整列表覆盖旧清单，绝不让界面残留已废弃的计划。".to_string(),
        );
        lines.push(
            "- **收尾调用 `wrap_up`**：每个维护过 `update_todo`、改过文件、跑过命令或完成过多步工作的回合，在本回合工作完成后、**输出任何收尾正文之前**调用一次 `wrap_up`；简短回答、纯对话或快速读一下就解释的回合跳过。".to_string(),
        );
        lines.push(
            "- **收尾时序铁律**：你的收尾正文必须是调用 `wrap_up` **之后**输出的普通文本，也是本回合你说的最后一句话——绝不要在调用 `wrap_up` 之前写出最终总结；若 `wrap_up` 绘制了下一步卡片，正文里不要重复提问或复述按钮选项。".to_string(),
        );
    } else {
        lines.push(
            "- **状态与完成约束**：建议保持 3~7 步、简短祈使短语（不编号）；工作时始终保持**恰好 1 条** `in_progress`，全部完成时 **0 条** `in_progress`（最后一步通过 `advance`/`done` 或完整列表全部标为 `completed` 后清单会自动收起；可用空数组清空清单，但通常无需这么做）。".to_string(),
        );
        lines.push(
            "- **变更与打断**：清单为内存态（调度被打断时系统会自动重置）。当方向被推翻或用户中途发来新指令时，立即用 `todos` 重发新的完整列表覆盖旧清单，绝不让界面残留已废弃的计划。".to_string(),
        );
    }
    prompt_xml_block("task_list_and_wrap_up", &lines.join("\n"))
}

fn wrap_up_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        WRAP_UP_TOOL_NAME,
        "回合收尾工具。每个维护过 update_todo、改过文件、跑过命令或完成过多步工作的回合，在本回合工作完成后、输出任何收尾正文之前调用一次（它同时会自动将任务清单全部标记完成并收起，无需再补一次 update_todo）；简短回答、纯对话或快速读一下就解释的回合跳过。\n\
         - 时序铁律：你的收尾正文必须是本次调用**之后**输出的普通文本，也是本回合你说的最后一句话——绝不要在调用前写出最终总结。\n\
         - 无待决事项：只传 recap，界面不绘制操作卡片，recap 即作为本轮收尾状态。\n\
         - 有待决事项：传入 recap + ask + actions（1~2 个按钮，推荐项放首位），界面会在消息末尾绘制下一步操作卡片（用户点按钮即直接发送该文本作为消息），正文里不要再重复提问或复述按钮选项。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "recap": {
                    "type": "string",
                    "description": "必须自成一体（会在脱离对话记录的地方被读到），绝不要指向对话里的其他内容（禁止“如上所述”“见下文”“前面提到的”）。把话说完整自然，不用需要共享语境才懂的黑话缩写。写清现在什么是真的或改了什么、目前处于什么状态（包括哪些没做完、哪些没验证）。建议 2~3 句短句、不超过 300 字，这里不放推荐意见。"
                },
                "ask": {
                    "type": "string",
                    "description": "可选。只问那一个需要用户拍板的决定，一句话（建议不超过 100 字），绝不用“和”把两个问题连起来，不写理由或倾向，也不要复述按钮选项。"
                },
                "actions": {
                    "type": "array",
                    "description": "可选。1~2 个快捷按钮，推荐项放第一位（将作为主按钮）。按钮文字必须是用户自己会说的话（站在用户位置写对 ask 的直接回答），而不是你的动作说明或指令；点击后会直接作为用户消息发给你。仅当存在现实替代方案时才给第 2 个按钮。",
                    "items": { "type": "string" },
                    "maxItems": 2
                }
            },
            "required": ["recap"]
        }),
    )
}

fn builtin_wrap_up(
    app_state: &AppState,
    session_id: &str,
    args: WrapUpRequest,
) -> Result<String, String> {
    let conversation_id = todo_target_conversation_id(session_id)?;
    let meta = conversation_service_v2()
        .get_conversation_meta(app_state, &conversation_id)
        .map_err(|_| format!("wrap_up 工具无法定位会话：{conversation_id}"))?;
    if !conversation_kind_is_local_main_chat(&meta.conversation_kind) {
        return Err(format!(
            "wrap_up 工具仅在本地主会话中可用，当前会话类型为 {}",
            meta.conversation_kind.trim()
        ));
    }
    let recap = args.recap.trim();
    if recap.is_empty() {
        return Err("wrap_up.recap 不能为空".to_string());
    }
    let ask = args
        .ask
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let actions = args
        .actions
        .unwrap_or_default()
        .into_iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .take(2)
        .collect::<Vec<_>>();

    // 收尾时自动勾掉并收起内存态任务清单，模型无需再补一次 update_todo。
    update_conversation_todos_and_emit(app_state, &conversation_id, Vec::new())?;

    if ask.is_some() || !actions.is_empty() {
        Ok("已展示在下一步卡片中，任务清单已全部完成并收起。卡片已向用户呈现状态摘要、问题与按钮选项，不要在正文里重复提问或复述选项。你的收尾回复就是给用户的最终答复：现在作为本回合最后一段话写出它。".to_string())
    } else {
        Ok("无待决事项，界面不绘制下一步卡片；任务清单已全部完成并收起，recap 已记为本轮收尾状态。你的收尾回复就是给用户的最终答复：现在作为本回合最后一段话写出它。".to_string())
    }
}

fn mark_chapter_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        MARK_CHAPTER_TOOL_NAME,
        "Call this when the work shifts to a meaningfully different phase — e.g. after finishing exploration and starting implementation, after a fix lands and you move to verification, or when the user pivots to an unrelated request. The user sees a divider in the transcript and a floating table of contents for jumping between chapters.\n\
         Use sparingly: a chapter should cover a coherent stretch of work, not every tool call. A typical session has 3–8 chapters. Do not mark a chapter for the very first message — the session start is implicit.\n\
         The title is a short noun phrase (\"Codebase exploration\", \"Auth bug fix\", \"Test verification\"), not a sentence.",
        serde_json::json!({
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "maxLength": MARK_CHAPTER_TITLE_MAX_CHARS,
                    "description": "短名词短语（≤40 字符），用于转录分隔条与浮动目录标题，不要写成完整句子。"
                },
                "summary": {
                    "type": "string",
                    "description": "可选的一句话摘要，用于目录悬停提示与时间线概览展示。"
                }
            },
            "required": ["title"]
        }),
    )
}

fn builtin_mark_chapter(
    app_state: &AppState,
    session_id: &str,
    args: MarkChapterRequest,
) -> Result<String, String> {
    let conversation_id = todo_target_conversation_id(session_id)?;
    let meta = conversation_service_v2()
        .get_conversation_meta(app_state, &conversation_id)
        .map_err(|_| format!("mark_chapter 工具无法定位会话：{conversation_id}"))?;
    if !conversation_kind_is_local_main_chat(&meta.conversation_kind) {
        return Err(format!(
            "mark_chapter 工具仅在本地主会话中可用，当前会话类型为 {}",
            meta.conversation_kind.trim()
        ));
    }
    let title = args.title.trim();
    if title.is_empty() {
        return Err("mark_chapter.title 不能为空".to_string());
    }
    if title.chars().count() > MARK_CHAPTER_TITLE_MAX_CHARS {
        return Err(format!(
            "mark_chapter.title 不能超过 {MARK_CHAPTER_TITLE_MAX_CHARS} 个字符"
        ));
    }
    Ok("ok".to_string())
}

fn todo_target_conversation_id(session_id: &str) -> Result<String, String> {
    delegate_session_conversation_id(session_id)
        .ok_or_else(|| "todo 工具缺少 conversation_id，无法定位当前会话".to_string())
}

fn todo_read_current_items(
    state: &AppState,
    conversation_id: &str,
) -> Result<Vec<ConversationTodoItem>, String> {
    if let Some(conversation) = delegate_runtime_thread_conversation_get(state, conversation_id)? {
        return Ok(conversation.current_todos);
    }
    get_conversation_runtime_todos(state, conversation_id.trim())
}

fn builtin_todo(
    app_state: &AppState,
    session_id: &str,
    args: TodoWriteRequest,
) -> Result<String, String> {
    let conversation_id = todo_target_conversation_id(session_id)?;
    let current = todo_read_current_items(app_state, &conversation_id)?;
    let (next_items, is_initial_create) = todo_apply_write_request(&current, &args)?;
    let wrap_up_enabled = runtime_tool_policy_from_session(Some(app_state), session_id, false)
        .tool_unavailable_reason("wrap_up")
        .is_none();
    let response_text =
        todo_response_text(&next_items, is_initial_create, wrap_up_enabled);
    update_conversation_todos_and_emit(app_state, &conversation_id, next_items)?;
    Ok(response_text)
}

#[cfg(test)]
fn conversation_todo_list(state: &AppState, conversation_id: &str) -> Result<Vec<ConversationTodoItem>, String> {
    todo_read_current_items(state, conversation_id)
}

#[cfg(test)]
fn conversation_todo_replace(
    state: &AppState,
    conversation_id: &str,
    todos: Vec<ConversationTodoItem>,
) -> Result<Vec<ConversationTodoItem>, String> {
    let stored = if todo_items_all_completed(&todos) {
        Vec::new()
    } else {
        todos
    };

    if let Some(mut conversation) = delegate_runtime_thread_conversation_get(state, conversation_id)? {
        conversation.current_todos = stored.clone();
        conversation.updated_at = now_iso();
        delegate_runtime_thread_conversation_update(state, conversation_id, conversation)?;
        return Ok(stored);
    }

    set_conversation_runtime_todos(state, conversation_id.trim(), stored.clone())?;
    Ok(stored)
}
