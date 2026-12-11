/// 工具循环的跨轮状态。
///
/// 现阶段只把散在 `run_genai_tool_loop` 里的跨轮变量搬进来，驱动仍是原来的
/// `for round_index` 循环：判据、日志字段、先后顺序一律不动。
///
/// 刻意不实现 `Clone` / `Default`：`messages` / `genai_tools` / `tool_assembly`
/// 要么体积大、要么必须唯一，用克隆或默认值兜底去绕借用冲突，会把「谁在改它」
/// 藏起来，接状态机时必然出事。借用冲突只能靠字段级分离解决。
struct ToolLoopState {
    // ---- 跨轮存活的三样重量级数据：只搬，不复制 ----
    /// 请求消息数组。两处上下文提示必须走 `insert_before_trailing_user_messages`
    /// 插入（工具结果、上下文耗尽提示），不能 `push`，否则会落到尾部用户消息之后。
    messages: Vec<genai::chat::ChatMessage>,
    /// 下一轮请求要带的工具定义；`tool_assembly_stale` 置位后重新装配。
    genai_tools: Vec<genai::chat::Tool>,
    tool_assembly: RuntimeToolAssembly,

    // ---- 每轮可能被覆盖的开关 ----
    /// get_tool 记录了新工具后置位：下一轮重新装配，把新工具的参数定义带进请求。
    tool_assembly_stale: bool,
    /// 本次调度内自动压缩是否已用过一次（只有 `false` 才允许再压）。
    auto_compaction_applied: bool,
    /// 上下文耗尽后禁用工具，改让模型只出报告。
    tools_disabled_for_context_exhaustion: bool,

    // ---- 进入循环前算一次的只读快照 ----
    system_prompt: Option<String>,
    /// (system_chars, tools_chars, message_chars)，用于上下文占用拆分上报。
    context_chars: (usize, usize, usize),
    /// 停止判据按本轮会话现取：取到的是「此刻在这条会话上跑着的那一轮」用过的号。
    /// 不逐层透传，各等待点自己取——新增等待点时不用改一圈签名。
    round_stop_ids: Vec<String>,

    // ---- 跨轮累积的产出 ----
    full_assistant_text: String,
    full_activity_reasoning_text: String,
    tool_history_events: Vec<Value>,
    pending_tool_group_result_persists:
        Vec<tauri::async_runtime::JoinHandle<Result<(), String>>>,
    trusted_input_tokens: Option<u64>,
    latest_usage: Option<Value>,
    final_assistant_provider_meta_override: Option<Value>,

    // ---- 循环自身 ----
    tool_repeat_guard: ToolRepeatGuard,
    tool_round_limit: usize,
    /// 本次调度内桌面操作提醒最多一次：随调度结束销毁，无全局状态。
    desktop_notice_sent: bool,
    /// 本次调度内「该建任务清单」的账本：同样是本轮内存态，随调度结束销毁。
    todo_reminder: TodoReminderGuard,
}

/// 本轮调度内的任务清单提醒账本。
///
/// 判据只看「工具被调了几次」，不看轮次号：一轮里模型可以并行发多个工具调用，
/// `next_round_index` 数的是轮次，两件事不能互相顶替。
///
/// 只用于决定「这一条回执末尾要不要追一句话」，不参与中断、闸门与压缩判定。
struct TodoReminderGuard {
    /// 本轮已执行的工具调用数；`update_todo` 自己那次不计。
    counted_tool_calls: u32,
    /// 本轮是否调用过 `update_todo`：调过就不提醒——它已经证明模型在维护清单。
    update_todo_called: bool,
    /// 已经追过一次就不再追：第 4 次、第 5 次绝不能重复刷同一句话。
    reminded_once: bool,
}
