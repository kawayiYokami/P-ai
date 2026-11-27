    // ==================== 共享 trusted usage 的播种 ====================

    /// 播种必须发生在第一次压缩闸门之前：状态 3/4 的准备阶段把本轮用量交给共享槽，
    /// 状态 5（续调前）与状态 6（即时）两个闸门才读得到它。
    ///
    /// 端到端复现这条差异不可行：普通聊天轮里最新一组助手消息是流式占位消息（没有
    /// provider_meta），播种值本来就是估算，与「不播种」在闸门上看不出区别。所以这条
    /// 钉的是播种规则本身——写到共享槽、但绝不覆盖已有真实值。
    #[test]
    fn seed_shared_trusted_prompt_usage_should_fill_slot_and_never_overwrite_real_value() {
        let shared = std::sync::Mutex::new(None);
        let mut runtime_context = RuntimeContext::default();
        runtime_context.trusted_prompt_usage = Some(TrustedPromptUsage {
            effective_prompt_tokens: 4_500,
            context_usage_ratio: 0.1,
            estimated: false,
        });
        conversation_prompt_service()
            .seed_shared_trusted_prompt_usage(&shared, &runtime_context);
        let seeded = (*cache_lock_recover("trusted_prompt_usage", &shared))
            .expect("播种后共享槽必须有值");
        assert_eq!(seeded.effective_prompt_tokens, 4_500);
        assert!(!seeded.estimated);

        // 真实值已经在槽里：本轮播种的估算值不许把它盖掉。
        let mut estimate_context = RuntimeContext::default();
        estimate_context.trusted_prompt_usage = Some(TrustedPromptUsage {
            effective_prompt_tokens: 15_000,
            context_usage_ratio: 0.33,
            estimated: true,
        });
        conversation_prompt_service()
            .seed_shared_trusted_prompt_usage(&shared, &estimate_context);
        let kept = (*cache_lock_recover("trusted_prompt_usage", &shared))
            .expect("已有真实值不许被清空");
        assert_eq!(
            kept.effective_prompt_tokens, 4_500,
            "已有真实值必须保留，实际={kept:?}"
        );
        assert!(!kept.estimated);

        // 槽里只有估算值：允许用本轮的真实值升级它。
        let estimate_slot = std::sync::Mutex::new(Some(TrustedPromptUsage {
            effective_prompt_tokens: 15_000,
            context_usage_ratio: 0.33,
            estimated: true,
        }));
        let mut real_context = RuntimeContext::default();
        real_context.trusted_prompt_usage = Some(TrustedPromptUsage {
            effective_prompt_tokens: 12_000,
            context_usage_ratio: 0.27,
            estimated: false,
        });
        conversation_prompt_service()
            .seed_shared_trusted_prompt_usage(&estimate_slot, &real_context);
        let upgraded = (*cache_lock_recover("trusted_prompt_usage", &estimate_slot))
            .expect("槽里必须有值");
        assert_eq!(upgraded.effective_prompt_tokens, 12_000);
        assert!(!upgraded.estimated);

        // 本轮没有任何用量：槽保持原样，不许被清成 None。
        let empty_context = RuntimeContext::default();
        conversation_prompt_service()
            .seed_shared_trusted_prompt_usage(&shared, &empty_context);
        let untouched = (*cache_lock_recover("trusted_prompt_usage", &shared))
            .expect("空播种不许清空已有值");
        assert_eq!(untouched.effective_prompt_tokens, 4_500);
    }
