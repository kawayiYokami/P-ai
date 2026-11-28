    fn unavailable_message_for(api: ApiConfig) -> String {
        let config = test_model_config(vec![api], "");
        dispatch_model_unavailable_message(&config, "provider-1::model-1")
    }

    fn chat_api(id: &str) -> ApiConfig {
        let mut api = ApiConfig::default();
        api.id = id.to_string();
        api
    }

    /// 三种成因必须各自说清，因为用户要修的地方不同：
    /// 未启用文本 → 去开供应商的文本能力；缺地址/鉴权 → 去补配置；被删 → 重选模型。
    /// 断言带上成因所在的括号片段，避免与句尾「没有可用的聊天模型…」里的同名词撞车。
    #[test]
    fn 模型不可用文案应区分未启用文本与配置不全() {
        let mut text_disabled = chat_api("provider-1::model-1");
        text_disabled.enable_text = false;
        let message = unavailable_message_for(text_disabled);
        assert!(
            message.contains("（所属供应商未启用文本聊天）"),
            "实际：{message}"
        );

        let mut no_base_url = chat_api("provider-1::model-1");
        no_base_url.base_url = String::new();
        no_base_url.api_key = "sk-test".to_string();
        let message = unavailable_message_for(no_base_url);
        assert!(
            message.contains("（所属供应商缺少接口地址）"),
            "实际：{message}"
        );

        let mut no_auth = chat_api("provider-1::model-1");
        no_auth.api_key = String::new();
        let message = unavailable_message_for(no_auth);
        assert!(message.contains("（所属供应商缺少鉴权）"), "实际：{message}");

        let mut no_model = chat_api("provider-1::model-1");
        no_model.model = String::new();
        no_model.api_key = "sk-test".to_string();
        let message = unavailable_message_for(no_model);
        assert!(
            message.contains("（所属供应商缺少模型名）"),
            "实际：{message}"
        );

        // 三档成因互不串味：都不能说成「已被删除」。
        for api in [
            {
                let mut api = chat_api("provider-1::model-1");
                api.enable_text = false;
                api
            },
            {
                let mut api = chat_api("provider-1::model-1");
                api.base_url = String::new();
                api
            },
        ] {
            let message = unavailable_message_for(api);
            assert!(!message.contains("该模型已被删除"), "实际：{message}");
        }
    }

    /// 不在派生视图里（模型被删 / 供应商被删 / 供应商整条弃用）沿用「已被删除」，
    /// 这是产品口径：对用户来说都是他自己删掉的东西。
    #[test]
    fn 模型不在派生视图时文案沿用已被删除() {
        let config = test_model_config(vec![chat_api("provider-1::model-1")], "");
        let message = dispatch_model_unavailable_message(&config, "provider-2::model-2");
        assert!(message.contains("（该模型已被删除）"), "实际：{message}");
        assert!(!message.contains("未启用文本聊天"), "实际：{message}");
    }
