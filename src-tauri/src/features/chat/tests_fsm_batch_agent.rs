    // ==================== 续调度换事件：执行者标识必须一起换 ====================

    /// 续调度（状态 7）把下一批引导/队列事件交给状态 1 时，`batch_agent_id` 必须跟着换。
    ///
    /// 它只用于「会话停了要不要以谁的名义发起兜底汇报」：会话元数据里没有正式助理时，
    /// 收尾兜底就靠它。只跟第一批事件定一次的话，续调度之后它指向上一批的执行者——
    /// 汇报会落到一个已经不在这一批里的人身上。
    #[test]
    fn replace_events_should_refresh_batch_agent_id() {
        let state = test_chat_runtime_state();
        let conversation_id = "conversation-fsm-batch-agent";
        let mut first = test_pending_event(conversation_id);
        first.session_info.agent_id = "agent-first".to_string();
        let mut round = DispatchRound::new(&state, conversation_id, vec![first]);
        assert_eq!(
            round.batch_agent_id.as_deref(),
            Some("agent-first"),
            "初始批次必须取第一个事件里的执行者"
        );

        let mut second = test_pending_event(conversation_id);
        second.session_info.agent_id = "agent-second".to_string();
        round.replace_events(vec![second]);
        assert_eq!(
            round.batch_agent_id.as_deref(),
            Some("agent-second"),
            "续调度换事件后执行者标识必须跟着换"
        );

        // 空批次（核心执行器路径）没有执行者，不许沿用上一批的值。
        round.replace_events(Vec::new());
        assert_eq!(
            round.batch_agent_id, None,
            "空批次必须清掉执行者标识，不许沿用上一批"
        );
    }
