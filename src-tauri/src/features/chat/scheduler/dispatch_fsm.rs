// ==================== 调度状态机 ====================
//
// 一次调度 = 从「认领一批事件」到「本会话队列空」的完整过程。
//
// 框架只知道三件事：一个状态里有哪些钩子、钩子按优先级怎么排队、钩子离开状态时要去哪。
// 「要不要建轮次」「需不需要压缩」「这是不是委托」一律不出现在这里——那些判断
// 全部以钩子实现表达，框架不认识任何业务概念。
//
// 内置流程 = 优先级 0 的那批钩子。其他执行器（委托、无头 CLI、ACP）在同一个状态
// 挂自己的钩子，靠返回值决定是否让内置流程继续，骨架一个字都不用改。

/// 调度状态。每个状态只描述「这一步做什么」，不含分支。
///
/// 状态集合严格等于计划里的阶段表，不自行扩展；「结束调度」是终态，不是状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DispatchState {
    /// 1. 修饰激活词：消息进入正式历史之前的加工。
    RefineActivationWords,
    /// 2. 写入：整批消息一次提交进正式历史。
    CommitHistory,
    /// 3. 准备上下文。
    PrepareContext,
    /// 4. 压缩。
    CompactContext,
    /// 5. 发起流式。
    StartStream,
    /// 6. 工具执行。
    RunTools,
    /// 7. 续调度检查：本会话还有没有活。
    CheckContinuation,
}

impl DispatchState {
    fn as_str(self) -> &'static str {
        match self {
            DispatchState::RefineActivationWords => "修饰激活词",
            DispatchState::CommitHistory => "写入",
            DispatchState::PrepareContext => "准备上下文",
            DispatchState::CompactContext => "压缩",
            DispatchState::StartStream => "发起流式",
            DispatchState::RunTools => "工具执行",
            DispatchState::CheckContinuation => "续调度检查",
        }
    }
}

/// 钩子跑完之后给框架的交代。
///
/// 离开一个状态必须显式给出下一站：`Continue` 只表示「同一个状态下一条钩子」，
/// 不给下一站就是实现错误，框架直接报错，不猜。
enum HookOutcome {
    /// 本钩子做完，交给同一状态里优先级更高的下一条钩子。
    Continue,
    /// 离开本状态，去指定状态。
    Next(DispatchState),
    /// 结束本次调度。
    End,
}

/// 一条钩子的执行体。
///
/// 不用 `async fn` 指针是因为钩子要注册进静态表；这里用返回 boxed future 的形状，
/// 每个钩子写成一个普通函数再包一层 `Box::pin`。
type DispatchHookFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<HookOutcome, String>> + Send + 'a>,
>;

type DispatchHookFn = for<'a> fn(&'a mut DispatchRound) -> DispatchHookFuture<'a>;

/// 一条钩子：挂在哪个状态、什么优先级、谁跑。
struct DispatchHook {
    id: &'static str,
    state: DispatchState,
    /// 越小越先跑。内置流程固定为 0。
    priority: i32,
    run: DispatchHookFn,
}

/// 一次调度的上下文。
///
/// 只放「必须跨状态活着」的东西：本批事件、本轮登记、以及各状态之间真正共享的产物。
/// 能在状态内部算出来的临时量不进这里。
struct DispatchRound {
    state: AppState,
    conversation_id: String,
    /// 本批要处理的事件；由状态 1 第一次填。
    events: Vec<ChatPendingEvent>,
    event_ids: Vec<String>,
    /// 本轮登记用的执行器标识与请求号（状态 1 产生，状态 2 起一直要用）。
    round_agent_id: String,
    round_request_id: String,
    round_chat_key: String,
    /// 本轮自己的停止判据：本轮号（含压缩重启换掉的旧号）在不在待停列表里。
    round_stop_ids: Vec<String>,
    latest_user_text: String,
    /// 写入历史时用的统一时间，也是本轮开始时间。
    history_flush_time: String,
    oldest_queue_created_at: String,
    /// 状态 2 → 状态 3 的交接：这一批要不要激活、激活谁、按什么上下文激活。
    should_activate: bool,
    /// 远程 IM 未激活时给前端的决策标签（不激活收尾要用）。
    remote_im_skip_decision: Option<String>,
    activating_session_info: Option<ChatSessionInfo>,
    activating_runtime_context: Option<RuntimeContext>,
    activating_assistant_message_id: Option<String>,
    activations: Vec<QueuedChatActivation>,
    guided_event_ids: Vec<String>,
    activated_remote_im_sources: Vec<RemoteImActivationSource>,
    /// 认领这一批时带上来的执行器标识，收尾只用于「会话停了要不要汇报」的判断。
    batch_agent_id: Option<String>,
    /// 本批的执行结果。true = 真的跑完了一轮助理回复。
    batch_outcome: Result<bool, String>,
}

impl DispatchRound {
    fn new(state: &AppState, conversation_id: &str, events: Vec<ChatPendingEvent>) -> Self {
        Self {
            state: state.clone(),
            conversation_id: conversation_id.to_string(),
            events,
            event_ids: Vec::new(),
            round_agent_id: String::new(),
            round_request_id: String::new(),
            round_chat_key: String::new(),
            round_stop_ids: Vec::new(),
            latest_user_text: String::new(),
            history_flush_time: String::new(),
            oldest_queue_created_at: String::new(),
            should_activate: false,
            remote_im_skip_decision: None,
            activating_session_info: None,
            activating_runtime_context: None,
            activating_assistant_message_id: None,
            activations: Vec::new(),
            guided_event_ids: Vec::new(),
            activated_remote_im_sources: Vec::new(),
            batch_agent_id: None,
            batch_outcome: Ok(false),
        }
    }
}

/// 当前状态下要跑的钩子，按优先级升序。
fn dispatch_hooks_for(state: DispatchState) -> Vec<&'static DispatchHook> {
    let mut hooks = DISPATCH_HOOKS
        .iter()
        .filter(|hook| hook.state == state)
        .collect::<Vec<_>>();
    hooks.sort_by_key(|hook| hook.priority);
    hooks
}

/// 状态机主循环。
///
/// 只做四件事：取钩子、按优先级跑、读下一站、去下一个状态。没有兜底、没有重试。
///
/// `stop_before` 是「到这里就交还控制权」的边界：批处理入口（`process_conversation_batch`）
/// 只跑 1~3，续调度检查归 worker 那一层；worker 入口传 `None`，一路跑到结束调度。
async fn run_dispatch_fsm(
    round: &mut DispatchRound,
    stop_before: Option<DispatchState>,
) -> Result<(), String> {
    let mut current = DispatchState::RefineActivationWords;
    loop {
        let mut next_state = None;
        for hook in dispatch_hooks_for(current) {
            // 某个状态失败不等于整个调度结束：错误记进上下文，交给续调度状态统一收尾。
            // 这是调度的通用语义，不涉及任何业务判断。
            let outcome = match (hook.run)(round).await {
                Ok(outcome) => outcome,
                Err(err) => {
                    round.batch_outcome = Err(err);
                    HookOutcome::Next(DispatchState::CheckContinuation)
                }
            };
            match outcome {
                HookOutcome::Continue => {}
                HookOutcome::Next(next) => {
                    next_state = Some(next);
                    break;
                }
                HookOutcome::End => return Ok(()),
            }
        }
        match next_state {
            Some(next) => {
                if Some(next) == stop_before {
                    return Ok(());
                }
                current = next;
            }
            None => {
                return Err(format!(
                    "调度状态「{}」没有给出下一站（钩子 {} 条）",
                    current.as_str(),
                    dispatch_hooks_for(current).len()
                ))
            }
        }
    }
}

/// 内置流程的钩子表。
///
/// 优先级 0 = 内置流程本体。同一状态里的钩子按 priority 升序跑；
/// 表里只登记「谁在哪个状态做什么」，不含任何分支。
static DISPATCH_HOOKS: &[DispatchHook] = &[
    DispatchHook {
        id: "chat.refine_activation_words",
        state: DispatchState::RefineActivationWords,
        priority: 0,
        run: dispatch_hook_chat_refine_words,
    },
    DispatchHook {
        id: "chat.commit_history",
        state: DispatchState::CommitHistory,
        priority: 0,
        run: dispatch_hook_chat_commit_history,
    },
    DispatchHook {
        id: "chat.activate_round",
        state: DispatchState::PrepareContext,
        priority: 0,
        run: dispatch_hook_chat_activate_round,
    },
    DispatchHook {
        id: "chat.check_continuation",
        state: DispatchState::CheckContinuation,
        priority: 0,
        run: dispatch_hook_chat_check_continuation,
    },
];
