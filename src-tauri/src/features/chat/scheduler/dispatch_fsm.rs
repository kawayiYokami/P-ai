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
pub(crate) enum DispatchState {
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
pub(crate) enum HookOutcome {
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
pub(crate) type DispatchHookFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<HookOutcome, String>> + Send + 'a>,
>;

type DispatchHookFn = for<'a> fn(&'a mut DispatchRound) -> DispatchHookFuture<'a>;

/// 一条钩子：挂在哪个状态、什么优先级、谁跑。
pub(crate) struct DispatchHook {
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
pub(crate) struct DispatchRound {
    pub(crate) state: AppState,
    pub(crate) conversation_id: String,
    /// 本实例的标识：一次 `run_dispatch_fsm` 调用对应一个实例。
    ///
    /// 一轮调度被函数边界切成两个实例时（scheduler 侧跑 1~2、core 侧跑 3~6），
    /// 日志里会出现两个不同 id——这是断裂的可观测标记，靠人记着不如让日志说话。
    pub(crate) fsm_instance_id: String,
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
    pub(crate) batch_outcome: Result<bool, String>,
    /// 状态 3~6 的执行上下文。
    ///
    /// 批次入口（chat 外壳）只跑 1~3，这里为 None；核心执行器路径（chat 的 3~6、
    /// 委托、远程应答委托、无头 CLI、ACP）在进入状态 3 之前把它填上。
    pub(crate) core: Option<DispatchExec>,
}

impl DispatchRound {
    fn new(state: &AppState, conversation_id: &str, events: Vec<ChatPendingEvent>) -> Self {
        Self {
            state: state.clone(),
            conversation_id: conversation_id.to_string(),
            fsm_instance_id: new_fsm_instance_id(),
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
            core: None,
        }
    }

    /// 核心执行器路径用的上下文：没有队列事件，只有执行器。
    pub(crate) fn new_for_core(
        state: &AppState,
        conversation_id: &str,
        exec: DispatchExec,
    ) -> Self {
        Self {
            state: state.clone(),
            conversation_id: conversation_id.to_string(),
            fsm_instance_id: new_fsm_instance_id(),
            events: Vec::new(),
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
            core: Some(exec),
        }
    }

    /// 取出执行器：核心路径跑完 3~6 之后由调用方取回。
    pub(crate) fn take_core(&mut self) -> Option<DispatchExec> {
        self.core.take()
    }

    /// 重开调度时换一个新的实例标识，返回旧标识。
    ///
    /// 压缩不是状态边，是「结束本次调度 + 外层重开一次新调度」。重开是**新的 FSM 实例**，
    /// 所以 id 必须换：日志里先有「重开调度」、之后才出现第二个 id，才是正常重开；
    /// 没有那条日志却冒出第二个 id，就是断裂，测试按这条口径抓。
    ///
    /// 重开的起点固定是状态 3（准备上下文），不是状态 1——修饰激活词与写入已经完成，
    /// 重开只在「准备上下文及之后」这一截重新开始，重跑状态 1/2 会重复写入与召回。
    pub(crate) fn reopen_fsm_instance(&mut self) -> String {
        std::mem::replace(&mut self.fsm_instance_id, new_fsm_instance_id())
    }

    /// 把执行器装进外层轮次，让同一个实例从当前状态继续跑。
    ///
    /// 已有执行器说明调用方自己误用了两次（同一轮只允许一个执行器），直接报错，
    /// 不静默替换——静默替换会让上一份执行器的状态凭空消失。
    pub(crate) fn attach_core(&mut self, exec: DispatchExec) -> Result<(), String> {
        if self.core.is_some() {
            return Err("调度轮次已有执行器上下文，不能重复装入".to_string());
        }
        self.core = Some(exec);
        Ok(())
    }
}

/// 新的实例标识。取短哈希就够——它只用来在日志里区分「同一轮是不是跑了两个实例」。
fn new_fsm_instance_id() -> String {
    Uuid::new_v4().simple().to_string()[..8].to_string()
}

/// 打一条「重开调度」日志。
///
/// 压缩不是状态边，是「结束本次调度 + 外层重开一次新调度」。这条日志就是重开的标识：
/// 它必须出现在新实例启动之前，读者才分得清「正常重开」与「一轮里凭空冒出第二个实例」。
pub(crate) fn log_dispatch_reopen(conversation_id: &str, previous_instance: &str, next_instance: &str) {
    runtime_log_info(format!(
        "[调度状态机] 重开调度 原因=工具中途压缩 会话={conversation_id} 上一实例={previous_instance} 新实例={next_instance}"
    ));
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
/// 只跑 1~3，续调度检查归 worker 那一层；核心执行器入口只跑 3~4，发起流式与工具执行
/// 归调用方；worker 入口传 `None`，一路跑到结束调度。
pub(crate) async fn run_dispatch_fsm(
    round: &mut DispatchRound,
    stop_before: Option<DispatchState>,
) -> Result<(), String> {
    let mut current = if round.core.is_some() {
        // 核心执行器路径从状态 3 起：1、2 是 chat 外壳的活，与执行器无关。
        DispatchState::PrepareContext
    } else {
        DispatchState::RefineActivationWords
    };
    runtime_log_debug(format!(
        "[调度状态机] 实例启动 instance={} conversation_id={} 首状态={} 边界={}",
        round.fsm_instance_id,
        round.conversation_id,
        current.as_str(),
        stop_before.map(|s| s.as_str()).unwrap_or("无"),
    ));
    loop {
        let mut next_state = None;
        for hook in dispatch_hooks_for(current) {
            runtime_log_debug(format!(
                "[调度状态机] 执行钩子 instance={} 状态={} 钩子={} 优先级={}",
                round.fsm_instance_id,
                current.as_str(),
                hook.id,
                hook.priority,
            ));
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
                    runtime_log_debug(format!(
                        "[调度状态机] 实例交还控制权 instance={} 下一站={}",
                        round.fsm_instance_id,
                        next.as_str(),
                    ));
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
///
/// 状态 3 有两条：chat 外壳的「建轮次」排在前，核心执行器的「准备上下文」排在后。
/// 两条各自判自己适用不适用（看 `round.core`），不适用的那条直接让位。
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
        id: "core.prepare_context",
        state: DispatchState::PrepareContext,
        priority: 10,
        run: dispatch_hook_core_prepare_context,
    },
    DispatchHook {
        id: "core.compact_context",
        state: DispatchState::CompactContext,
        priority: 0,
        run: dispatch_hook_core_compact_context,
    },
    DispatchHook {
        id: "chat.check_continuation",
        state: DispatchState::CheckContinuation,
        priority: 0,
        run: dispatch_hook_chat_check_continuation,
    },
];
