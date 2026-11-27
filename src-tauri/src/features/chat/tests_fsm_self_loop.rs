// ==================== 状态 7 钩子出错不许原地自旋 ====================
//
// 驱动循环的统一语义是「钩子报错 → 记进 batch_outcome → 跳续调度检查收尾」。
// 但续调度检查（状态 7）自己报错时，这个回退目标就是它自己：状态不前进、
// 错误不变、循环永不结束。真实触发路径是状态 7 里那几个 `?`（认领引导 / 认领队列
// 事件）一旦失败——数据库忙、存储错误都算——会话就卡在无限重入。
//
// 这里用自定义钩子表把那个形状做出来：状态 1 跳到状态 7，状态 7 的钩子每跑一次
// 就报一次错。修复前它会被反复重入，直到测试钩子自己 panic 叫停。

use std::sync::atomic::{AtomicUsize, Ordering};

static CHECK_CONTINUATION_HOOK_CALLS: AtomicUsize = AtomicUsize::new(0);

/// 状态 7 的钩子：每次都报错；被重入到第 4 次就 panic，把「无限自旋」变成一条能读的失败。
fn hook_erroring_check_continuation<'a>(
    _round: &'a mut DispatchRound,
) -> DispatchHookFuture<'a> {
    Box::pin(async move {
        let calls = CHECK_CONTINUATION_HOOK_CALLS.fetch_add(1, Ordering::SeqCst);
        if calls >= 3 {
            panic!(
                "续调度检查钩子被反复重入（第 {} 次）：钩子出错必须把错误交回调用方，不许原地自旋",
                calls + 1
            );
        }
        Err("模拟续调度检查出错".to_string())
    })
}

/// 状态 1 的钩子：只为把状态机带进状态 7。
fn hook_jump_to_check_continuation<'a>(_round: &'a mut DispatchRound) -> DispatchHookFuture<'a> {
    Box::pin(async move { Ok(HookOutcome::Next(DispatchState::CheckContinuation)) })
}

static SPIN_DETECTING_HOOKS: &[DispatchHook] = &[
    DispatchHook {
        id: "test.refine_activation_words",
        state: DispatchState::RefineActivationWords,
        priority: 0,
        run: hook_jump_to_check_continuation,
    },
    DispatchHook {
        id: "test.check_continuation",
        state: DispatchState::CheckContinuation,
        priority: 0,
        run: hook_erroring_check_continuation,
    },
];

fn spin_detecting_hooks(state: DispatchState) -> Vec<&'static DispatchHook> {
    SPIN_DETECTING_HOOKS
        .iter()
        .filter(|hook| hook.state == state)
        .collect()
}

/// 续调度检查钩子报错时，必须把错误交回调用方，不许回到自己再跑一遍。
#[test]
fn check_continuation_hook_error_should_fail_instead_of_spinning() {
    std::thread::Builder::new()
        .stack_size(32 * 1024 * 1024)
        .spawn(|| {
            let state = test_chat_runtime_state();
            let mut round =
                DispatchRound::new(&state, "conversation-fsm-self-loop", Vec::new());
            let outcome = test_runtime().block_on(run_dispatch_fsm_with(
                &mut round,
                None,
                spin_detecting_hooks,
            ));
            let err = match outcome {
                Ok(()) => panic!("续调度检查钩子出错必须把错误交回调用方，实际却正常收口"),
                Err(err) => err,
            };
            assert!(
                err.contains("模拟续调度检查出错"),
                "交回调用方的必须是钩子原来那个错误，实际={err}"
            );
            assert_eq!(
                CHECK_CONTINUATION_HOOK_CALLS.load(Ordering::SeqCst),
                1,
                "续调度检查钩子出错后不许被重入第二次"
            );
        })
        .expect("spawn dispatch test thread")
        .join()
        .expect("dispatch test thread panicked");
}
