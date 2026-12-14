// ==================== 快捷短语 ====================
//
// 输入框里按 Tab 弹出的候选，存 `state.sqlite` 的 `runtime_state` 表，
// 键沿用该功能被删除前的 `instruction_presets`——历史短语因此不需要迁移。
// 写入是整表覆盖：增删改的最终数组由前端算好，后端只负责存取，
// 不在这里做去重、排序或字段校验（校验在唯一入口前端表单里做一次）。

#[tauri::command]
async fn get_quick_phrases(state: State<'_, AppState>) -> Result<Vec<QuickPhrase>, String> {
    let app_state = state.inner().clone();
    // 命中=rusqlite：读 runtime_state 一行。
    offload_blocking("get_quick_phrases", move || {
        state_service_get_instruction_presets(&app_state)
    })
    .await
}

#[tauri::command]
async fn save_quick_phrases(
    phrases: Vec<QuickPhrase>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let app_state = state.inner().clone();
    // 命中=rusqlite：写 runtime_state 一行。
    offload_blocking("save_quick_phrases", move || {
        state_service_set_instruction_presets(&app_state, &phrases)
    })
    .await
}

#[cfg(test)]
mod quick_phrase_tests {
    use super::*;

    fn phrase(id: &str, name: &str, prompt: &str) -> QuickPhrase {
        QuickPhrase {
            id: id.to_string(),
            name: name.to_string(),
            prompt: prompt.to_string(),
        }
    }

    #[test]
    fn quick_phrases_should_roundtrip_in_order() {
        let state = crate::tests::test_chat_runtime_state();
        let presets = vec![phrase("instruction-a", "甲", "第一条"), phrase("instruction-b", "乙", "第二条")];
        state_service_set_instruction_presets(&state, &presets).expect("写入快捷短语");
        assert_eq!(
            state_service_get_instruction_presets(&state).expect("读回快捷短语"),
            presets
        );
        // 清空后读回是空列表而不是报错，前端才能把「删掉最后一条」当成正常结果。
        state_service_set_instruction_presets(&state, &[]).expect("清空快捷短语");
        assert!(state_service_get_instruction_presets(&state)
            .expect("读回空列表")
            .is_empty());
    }

    #[test]
    fn quick_phrases_should_read_legacy_payload_without_extra_fields() {
        let state = crate::tests::test_chat_runtime_state();
        // 删除前写下的历史条目就是这个形状：只带 id/name/prompt 三个键。
        let legacy = r#"[{"id":"instruction-mpztys76-uf02ny","name":"11+2","prompt":"11+2"}]"#;
        state_service_set_kv(&state, "instruction_presets", legacy).expect("写入历史格式");
        let loaded = state_service_get_instruction_presets(&state).expect("读取历史格式");
        assert_eq!(loaded, vec![phrase("instruction-mpztys76-uf02ny", "11+2", "11+2")]);
    }
}
