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
}
