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
    todos: Vec<TodoWireItem>,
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

#[cfg(test)]
fn todo_items_normalized_from_tool_args(
    tool_args: &str,
) -> Result<Vec<ConversationTodoItem>, String> {
    let request = serde_json::from_str::<TodoWriteRequest>(tool_args)
        .map_err(|err| format!("todo 参数不是合法 JSON：{err}"))?;
    todo_items_normalized(&request.todos)
}

fn todo_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        TODO_TOOL_NAME,
        "会话内内存态任务清单工具（不落盘，调度被打断自动清空）。\
         何时调用：凡是会修改文件、执行多条命令或多步骤协作的请求（实现并测试、先查后修、用户列出的多件事）都要建清单；仅单条命令即可答复或纯对话时不要调用。\
         并行铁律：永远不要单独为本工具发一条消息——必须与回合的第一个工具调用（哪怕只是读文件）或下一步工具调用在同一条消息里并行发出，不额外消耗往返。\
         格式与状态：每次传入完整 todos 列表全量覆盖旧清单；步骤数 3~7 步，用简短祈使短语（不编号）；工作时始终恰好 1 条 in_progress，其余 pending/completed，全部完成时 0 条 in_progress（全部 completed 后清单自动收起）。\
         计划变更或用户中途打断后，立即整份重发新列表，避免界面残留废弃计划。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "todos": {
                    "type": "array",
                    "description": "当前回合的完整任务清单。每次调用都会全量覆盖内存态旧列表；传入空数组或全部 completed 会清空并收起清单。",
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
                }
            },
            "required": ["todos"]
        }),
    )
}

fn todo_items_all_completed(items: &[ConversationTodoItem]) -> bool {
    !items.is_empty() && items.iter().all(|item| item.status == "completed")
}

fn todo_status_marker(status: &str) -> &'static str {
    match status.trim() {
        "completed" => "✓",
        "in_progress" => "→",
        _ => "○",
    }
}

fn todo_response_text(items: &[ConversationTodoItem]) -> String {
    if items.is_empty() {
        return "任务清单已清空。".to_string();
    }
    let total = items.len();
    let completed = items.iter().filter(|item| item.status == "completed").count();
    let mut lines = Vec::<String>::new();
    for item in items {
        lines.push(format!(
            "{} {}",
            todo_status_marker(&item.status),
            item.content.trim()
        ));
    }
    lines.push(String::new());
    if todo_items_all_completed(items) {
        lines.push(format!(
            "清单已全部完成并收起（{completed}/{total}）。无需再调用 update_todo；若尚未调用 wrap_up，请先调用 wrap_up 再输出最终收尾正文。"
        ));
    } else if let Some((idx, active)) = items
        .iter()
        .enumerate()
        .find(|(_, item)| item.status == "in_progress")
    {
        lines.push(format!(
            "清单已更新（已完成 {completed}/{total}，当前进行中：第 {} 步「{}」）。界面已固定展示该清单，无需在正文重复列出计划；推进到下一步时请与其它工具调用并行更新。",
            idx + 1,
            active.content.trim()
        ));
    } else {
        lines.push(format!(
            "清单已更新（已完成 {completed}/{total}，当前无进行中步骤）。开始执行下一步前请先将其标为 in_progress。"
        ));
    }
    lines.join("\n")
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

fn build_todo_guide_block() -> String {
    prompt_xml_block(
        "task_list_and_wrap_up",
        "用户是通过应用界面固定展示的任务清单来跟进进度的，**而不是靠读你的过程消息**，所以维护清单就是完成这项任务本身的一部分。\n\
         - **何时建清单**：凡是涉及修改文件、执行多条命令或多步骤协作的请求（实现并测试、先查后修、用户列出的多件事），都必须建清单；仅单条命令即可回答或纯对话时跳过。\n\
         - **首调并行铁律**：需要建清单的回合，**第一个工具调用（哪怕只是读一个文件）必须与 `update_todo` 在同一条消息里并行发出**，并携带完整计划。永远不要单独为 `update_todo` 发一条消息，后续推进状态也尽量与其它工具调用并行发出，不额外消耗往返。\n\
         - **格式与状态约束**：步骤数保持在 3~7 步，用简短祈使短语（不编号）；工作时始终恰好有 1 步是 `in_progress`，其余为 `pending` 或 `completed`，全部完成时 0 步 `in_progress`。不要在回复正文里再把计划写成编号列表——界面固定显示的清单就是计划。\n\
         - **变更与打断**：清单为内存态（调度被打断时系统会自动清空）。当计划变更、方向被推翻或用户中途发来新指令时，立即用 `update_todo` 整份重发新的完整列表（或传空数组清空），绝不让界面残留已废弃的计划。\n\
         - **收尾调用 `wrap_up`**：每个维护过任务清单、改过文件、跑过命令或完成过多步工作的回合，在本回合工作完成后、**输出任何收尾正文之前**调用一次 `wrap_up`（它会自动收起任务清单，无需再补一次 `update_todo`）。简短回答、纯对话或快速读一下就解释的回合跳过。\n\
         - **收尾时序铁律**：你的收尾正文必须是调用 `wrap_up` **之后**的普通文本，也是本回合你说的最后一句话——绝不要在调用 `wrap_up` 之前写最终总结；若 `wrap_up` 绘制了下一步卡片，正文里不要重复提问或复述按钮选项。",
    )
}

fn wrap_up_provider_tool_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        WRAP_UP_TOOL_NAME,
        "回合收尾工具。每个维护过 update_todo、改过文件、跑过命令或完成过多步工作的回合，在本回合工作完成后、输出任何收尾正文之前调用一次（它同时会自动收起任务清单，无需再补一次 update_todo）；简短回答、纯对话或快速读一下就解释的回合跳过。\
         时序铁律：你的收尾正文必须是本次调用之后的普通文本（本回合最后一句话），绝不要在本次调用之前写出最终总结。\
         若存在需要用户拍板的下一步，传入 ask 和 actions（1~2 个按钮，推荐项放首位），界面会在消息末尾绘制操作卡片，用户点按钮即直接发送该文本作为消息；若无待决事项，只传 recap，界面不绘制卡片。",
        serde_json::json!({
            "type": "object",
            "properties": {
                "recap": {
                    "type": "string",
                    "description": "必须自成一体（会在脱离对话记录的地方被读到），绝不要指向对话里的其他内容（禁止“如上所述”“见下文”“前面提到的”）。把话说完整自然，不用需要共享语境才懂的黑话缩写。写清现在什么是真的或改了什么、目前处于什么状态（包括哪些没做完、哪些没验证）。2~3 句短句，上限 300 字，这里不放推荐意见。"
                },
                "ask": {
                    "type": "string",
                    "description": "可选。只问那一个需要用户拍板的决定，一句话（上限 100 字），绝不用“和”把两个问题连起来，不写理由或倾向，也不要复述按钮选项。"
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
        Ok("收尾卡片已展示，任务清单已自动收起。卡片已向用户展示状态摘要、下一步问题与快捷按钮——请紧接着输出简短的收尾正文（本回合最后一句话），不要在正文里重复提问或复述按钮选项。".to_string())
    } else {
        Ok("本轮收尾状态已记录，任务清单已自动收起（无待决事项，界面不绘制操作卡片）。请紧接着输出简短的收尾正文。".to_string())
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

fn builtin_todo(
    app_state: &AppState,
    session_id: &str,
    args: TodoWriteRequest,
) -> Result<String, String> {
    let conversation_id = todo_target_conversation_id(session_id)?;
    let normalized = todo_items_normalized(&args.todos)?;
    let response_text = todo_response_text(&normalized);
    update_conversation_todos_and_emit(app_state, &conversation_id, normalized)?;
    Ok(response_text)
}

#[cfg(test)]
fn conversation_todo_list(state: &AppState, conversation_id: &str) -> Result<Vec<ConversationTodoItem>, String> {
    if let Some(conversation) = delegate_runtime_thread_conversation_get(state, conversation_id)? {
        return Ok(conversation.current_todos);
    }
    get_conversation_runtime_todos(state, conversation_id.trim())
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
