/// 人格表（`config/agents/`）与聊天设置的写入门闩。
///
/// 这批 `_inner` 今天靠「同步命令在主线程串行执行」顺带获得互斥。命令壳一旦改成 async，
/// 「读整表 → 改一条 → 写整表」的几条路径就会互相覆盖：后写者手里是更旧的快照，会把先写者
/// 刚改的字段带回旧值。`state_write_agents_cached` 自己那把写锁只防写交错，不防这种丢写。
///
/// 锁序：本锁在外，`app_data_persist_write_lock` 在内（`state_write_agents_cached` 里取）；
/// 反向不存在——配置写者不会在持写锁时取本锁。
static AGENTS_MUTATION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_agents_mutation() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    AGENTS_MUTATION_LOCK.lock().map_err(|err| {
        named_lock_error(
            "AGENTS_MUTATION_LOCK",
            file!(),
            line!(),
            module_path!(),
            &err,
        )
    })
}

#[tauri::command]
async fn load_agents(state: State<'_, AppState>) -> Result<Vec<AgentProfile>, String> {
    let app_state = state.inner().clone();
    offload_blocking("load_agents", move || load_agents_inner(&app_state)).await
}

/// 人格文件最近一次读取的诊断信息（内置兜底、坏条被跳过）。
///
/// 界面用它给出「哪个文件、第几行、跳过了什么」的可见提示——内置兜底不能静默发生。
#[tauri::command]
async fn load_agents_diagnostics(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let app_state = state.inner().clone();
    // 诊断要扫人格目录并读文件，不能在消息循环线程上做。
    // 失败按空清单返回：这个命令原本就没有错误通道，界面只是少一条提示，不该变成 reject。
    Ok(offload_blocking("load_agents_diagnostics", move || {
        Ok(agents_load_diagnostics(&app_state.data_path))
    })
    .await
    .unwrap_or_default())
}

fn load_agents_inner(state: &AppState) -> Result<Vec<AgentProfile>, String> {
    let config = state_read_config_cached(&state)?;
    let agents = state_read_agents_cached(&state)?;
    build_runtime_organization_snapshot_from_parts(&config, &agents)
        .map(|snapshot| snapshot.agents)
}

#[tauri::command]
async fn save_agents(
    input: SaveAgentsInput,
    state: State<'_, AppState>,
) -> Result<Vec<AgentProfile>, String> {
    let app_state = state.inner().clone();
    offload_blocking("save_agents", move || {
        save_agents_inner(input, &app_state)
    })
    .await
}

/// 在 `AGENTS_MUTATION_LOCK` 内完成「读最新名单 → 闭包改写 → 落盘并更新缓存 → 释放锁 → 广播」。
///
/// 闭包返回 `Ok(Some(agents))` 时写回整份新名单；返回 `Ok(None)` 表示无需变更（不写盘、不广播）。
/// 锁内读的是最新名单，避免调用方在锁外取旧快照再整份写回时互相覆盖。
fn mutate_agents_under_lock<F>(
    state: &AppState,
    mutate: F,
) -> Result<Vec<AgentProfile>, String>
where
    F: FnOnce(&[AgentProfile]) -> Result<Option<Vec<AgentProfile>>, String>,
{
    let agents_guard = lock_agents_mutation()?;
    let previous_agents = state_read_agents_cached(state)?;
    let Some(desired_agents) = mutate(&previous_agents)? else {
        return Ok(previous_agents);
    };
    save_agents_locked(state, agents_guard, previous_agents, desired_agents)
}

fn save_agents_inner(
    input: SaveAgentsInput,
    state: &AppState,
) -> Result<Vec<AgentProfile>, String> {
    if input.agents.is_empty() {
        return Err("At least one agent is required.".to_string());
    }
    let desired_agents = input.agents;
    mutate_agents_under_lock(state, move |previous_agents| {
        let existing_user_persona = previous_agents
            .iter()
            .find(|a| a.id == USER_PERSONA_ID)
            .cloned();
        let existing_system_persona = previous_agents
            .iter()
            .find(|a| a.id == SYSTEM_PERSONA_ID)
            .cloned();
        let mut agents = desired_agents;
        for agent in &mut agents {
            agent.memory_recall_mode = normalize_agent_memory_recall_mode(&agent.memory_recall_mode);
        }
        if !agents.iter().any(|a| a.id == USER_PERSONA_ID) {
            if let Some(user_persona) = existing_user_persona {
                agents.push(user_persona);
            }
        }
        if !agents.iter().any(|a| a.id == SYSTEM_PERSONA_ID) {
            if let Some(system_persona) = existing_system_persona {
                agents.push(system_persona);
            }
        }
        Ok(Some(agents))
    })
}

/// 已持有 `AGENTS_MUTATION_LOCK` 时的人格整表落盘与附带维护。
fn save_agents_locked(
    state: &AppState,
    agents_guard: std::sync::MutexGuard<'static, ()>,
    previous_agents: Vec<AgentProfile>,
    desired_agents: Vec<AgentProfile>,
) -> Result<Vec<AgentProfile>, String> {
    let mut data = AppData {
        agents: desired_agents.clone(),
        ..Default::default()
    };
    let next_ids = data
        .agents
        .iter()
        .map(|a| a.id.clone())
        .collect::<std::collections::HashSet<_>>();
    let previous_by_id = previous_agents
        .iter()
        .map(|a| (a.id.clone(), a))
        .collect::<std::collections::HashMap<_, _>>();
    let removed_agent_ids = previous_agents
        .iter()
        .filter(|a| !a.is_built_in_user && !a.is_built_in_system && a.id != USER_PERSONA_ID && a.id != SYSTEM_PERSONA_ID)
        .filter(|a| !next_ids.contains(&a.id))
        .map(|a| a.id.clone())
        .collect::<Vec<_>>();
    let disabled_private_memory_agent_ids = data
        .agents
        .iter()
        .filter(|a| !a.is_built_in_user && !a.is_built_in_system && a.id != USER_PERSONA_ID && a.id != SYSTEM_PERSONA_ID)
        .filter(|a| {
            previous_by_id
                .get(&a.id)
                .map(|old| old.private_memory_enabled && !a.private_memory_enabled)
                .unwrap_or(false)
        })
        .map(|a| a.id.clone())
        .collect::<Vec<_>>();

    for agent_id in &removed_agent_ids {
        let started_at = std::time::Instant::now();
        runtime_log_info(
            "[聊天] 开始 任务=导出并删除私有记忆 状态=开始 触发=agent_removed".to_string(),
        );
        let export = match memory_store_export_agent_private_memories(&state.data_path, agent_id) {
            Ok(export) => export,
            Err(error) => {
                let elapsed_ms = started_at.elapsed().as_millis();
                runtime_log_error(format!(
                    "[聊天] 失败 任务=导出并删除私有记忆 状态=失败 触发=agent_removed 阶段=export 耗时={} 错误={}",
                    elapsed_ms, error
                ));
                return Err(error);
            }
        };
        let deleted = match memory_store_delete_memories_by_owner_agent_id(&state.data_path, agent_id) {
            Ok(deleted) => deleted,
            Err(error) => {
                let elapsed_ms = started_at.elapsed().as_millis();
                runtime_log_error(format!(
                    "[聊天] 失败 任务=导出并删除私有记忆 状态=失败 触发=agent_removed 阶段=delete 耗时={} 错误={}",
                    elapsed_ms, error
                ));
                return Err(error);
            }
        };
        let elapsed_ms = started_at.elapsed().as_millis();
        runtime_log_info(format!(
            "[聊天] 完成 任务=导出并删除私有记忆 状态=完成 export.数量={}，export.文件={} 已删除={} 耗时={}",
            export.count,
            export.path,
            deleted,
            elapsed_ms
        ));
    }
    for agent_id in &disabled_private_memory_agent_ids {
        let started_at = std::time::Instant::now();
        runtime_log_info(
            "[聊天] 开始 任务=导出并删除私有记忆 状态=开始 触发=private_memory_disabled".to_string(),
        );
        let export = match memory_store_export_agent_private_memories(&state.data_path, agent_id) {
            Ok(export) => export,
            Err(error) => {
                let elapsed_ms = started_at.elapsed().as_millis();
                runtime_log_error(format!(
                    "[聊天] 失败 任务=导出并删除私有记忆 状态=失败 触发=private_memory_disabled 阶段=export 耗时={} 错误={}",
                    elapsed_ms, error
                ));
                return Err(error);
            }
        };
        let deleted = match memory_store_delete_memories_by_owner_agent_id(&state.data_path, agent_id) {
            Ok(deleted) => deleted,
            Err(error) => {
                let elapsed_ms = started_at.elapsed().as_millis();
                runtime_log_error(format!(
                    "[聊天] 失败 任务=导出并删除私有记忆 状态=失败 触发=private_memory_disabled 阶段=delete 耗时={} 错误={}",
                    elapsed_ms, error
                ));
                return Err(error);
            }
        };
        let elapsed_ms = started_at.elapsed().as_millis();
        runtime_log_info(format!(
            "[聊天] 完成 任务=导出并删除私有记忆 状态=完成 export.数量={}，export.文件={} 已删除={} 耗时={}",
            export.count,
            export.path,
            deleted,
            elapsed_ms
        ));
    }

    let affected_agent_ids = previous_agents
        .iter()
        .chain(data.agents.iter())
        .filter(|a| !a.is_built_in_user && !a.is_built_in_system && a.id != USER_PERSONA_ID && a.id != SYSTEM_PERSONA_ID)
        .map(|a| a.id.clone())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    // 短 ID：同 id 沿用旧号，只有真正的新人格才分配新号。
    // 前端回传的列表可能不带 shortId，不能按「进来是 None 就当新人格」处理。
    match inherit_or_assign_agent_short_ids(&state, &previous_agents, &mut data.agents) {
        Ok(0) => {}
        Ok(count) => runtime_log_info(format!("[短ID] 完成 任务=保存人格时分配短ID 新增={count}")),
        Err(err) => runtime_log_warn(format!("[短ID] 失败 任务=保存人格时分配短ID 原因={err}")),
    }
    state_write_agents_cached(&state, &data.agents)?;
    // 摘要重生成的目标按「落盘后实际生效的提示词」判断：内置子智能体的提示词被锁死，
    // 前端整份回传也不会误触发；只有真正变了的自定义智能体（含新增）才排任务。
    let summary_generation_targets = match state_read_agents_cached(state) {
        Ok(effective_agents) => {
            agent_summary_generation_targets(&effective_agents, &previous_agents)
        }
        Err(err) => {
            runtime_log_warn(format!(
                "[聊天] 失败 任务=检查智能体摘要重生成 原因={err}"
            ));
            Vec::new()
        }
    };
    if !affected_agent_ids.is_empty() {
        mark_prompt_cache_rebuild_for_system_sources_by_agents(&state, &affected_agent_ids);
    }
    // 保存成功后只给这次真正涉及的人格排队：新增的、或头像被清空的。
    // 不能按「谁没头像」排——前端提交的是全量列表，那样会把库里所有缺图老人格一起拉起来。
    for agent_id in agent_avatar_generation_pending_ids(desired_agents.iter(), &previous_by_id) {
        enqueue_agent_avatar_generation(state, &agent_id, AgentAvatarGenerationOrigin::Config);
    }
    // 广播必须在释放人格锁之后：接收方会回读人格表，持锁发等于让它们的回读排队等自己。
    drop(agents_guard);
    broadcast_sidebar_persona_changed();
    // 人格表已经写盘，通知应用内各窗口就地重拉，气泡署名才不会停在旧名字或 agent-id。
    broadcast_personas_updated(&state, "settings");
    // 摘要生成是纯后台任务：保存已经成功返回，模型失败也不影响这次保存。
    for (agent_id, system_prompt) in summary_generation_targets {
        schedule_agent_summary_generation(state, agent_id, system_prompt);
    }
    Ok(data.agents)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportAgentMemoriesInput {
    agent_id: String,
    memories: Vec<MemoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportAgentMemoriesResult {
    imported_count: usize,
    created_count: usize,
    merged_count: usize,
    total_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentPrivateMemoryCountInput {
    agent_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentPrivateMemoryCountResult {
    count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetAgentPrivateMemoryEnabledInput {
    agent_id: String,
    enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetAgentPrivateMemoryEnabledResult {
    agent_id: String,
    enabled: bool,
    exported_count: usize,
    deleted_count: usize,
    export_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetAgentMemoryRecallModeInput {
    agent_id: String,
    mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetAgentMemoryRecallModeResult {
    agent_id: String,
    mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportAgentPrivateMemoriesInput {
    agent_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportAgentPrivateMemoriesResult {
    count: usize,
    path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DisableAgentPrivateMemoryInput {
    agent_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DisableAgentPrivateMemoryResult {
    agent_id: String,
    enabled: bool,
    deleted_count: usize,
}

fn get_agent_private_memory_count_inner(
    input: AgentPrivateMemoryCountInput,
    state: &AppState,
) -> Result<AgentPrivateMemoryCountResult, String> {
    let agent_id = input.agent_id.trim();
    if agent_id.is_empty() {
        return Err("agentId is required".to_string());
    }
    Ok(AgentPrivateMemoryCountResult {
        count: memory_store_count_private_memories_by_agent(&state.data_path, agent_id)?,
    })
}

fn set_agent_memory_recall_mode_inner(
    input: SetAgentMemoryRecallModeInput,
    state: &AppState,
) -> Result<SetAgentMemoryRecallModeResult, String> {
    let agent_id = input.agent_id.trim();
    if agent_id.is_empty() {
        return Err("agentId is required".to_string());
    }
    let mode = match input.mode.trim().to_ascii_lowercase().as_str() {
        MEMORY_RECALL_MODE_AUTO => MEMORY_RECALL_MODE_AUTO.to_string(),
        MEMORY_RECALL_MODE_MANUAL => MEMORY_RECALL_MODE_MANUAL.to_string(),
        MEMORY_RECALL_MODE_OFF => MEMORY_RECALL_MODE_OFF.to_string(),
        _ => return Err("memoryRecallMode must be auto, manual, or off".to_string()),
    };

    let _agents_guard = lock_agents_mutation()?;
    let mut agents = state_read_agents_cached(&state)?;

    let agent_idx = agents
        .iter()
        .position(|a| a.id == agent_id && !a.is_built_in_user)
        .ok_or_else(|| format!("Agent '{}' not found.", agent_id))?;
    if normalize_agent_memory_recall_mode(&agents[agent_idx].memory_recall_mode) != mode {
        agents[agent_idx].memory_recall_mode = mode.clone();
        state_write_agents_cached(&state, &agents)?;
        runtime_log_info(format!(
            "[记忆] 完成 任务=切换人格回忆模式 模式={}",
            mode
        ));
    }
    Ok(SetAgentMemoryRecallModeResult {
        agent_id: agent_id.to_string(),
        mode,
    })
}

fn set_agent_private_memory_enabled_inner(
    input: SetAgentPrivateMemoryEnabledInput,
    state: &AppState,
) -> Result<SetAgentPrivateMemoryEnabledResult, String> {
    let agent_id = input.agent_id.trim();
    if agent_id.is_empty() {
        return Err("agentId is required".to_string());
    }

    let _agents_guard = lock_agents_mutation()?;
    let mut agents = state_read_agents_cached(&state)?;

    let agent_idx = agents
        .iter()
        .position(|a| a.id == agent_id && !a.is_built_in_user)
        .ok_or_else(|| format!("Agent '{}' not found.", agent_id))?;

    let current = agents[agent_idx].private_memory_enabled;
    if current == input.enabled {
        return Ok(SetAgentPrivateMemoryEnabledResult {
            agent_id: agent_id.to_string(),
            enabled: current,
            exported_count: 0,
            deleted_count: 0,
            export_path: None,
        });
    }

    if input.enabled {
        agents[agent_idx].private_memory_enabled = true;
        state_write_agents_cached(&state, &agents)?;
        return Ok(SetAgentPrivateMemoryEnabledResult {
            agent_id: agent_id.to_string(),
            enabled: true,
            exported_count: 0,
            deleted_count: 0,
            export_path: None,
        });
    }

    let export = memory_store_export_agent_private_memories(&state.data_path, agent_id)?;
    let deleted = memory_store_delete_memories_by_owner_agent_id(&state.data_path, agent_id)?;
    agents[agent_idx].private_memory_enabled = false;
    state_write_agents_cached(&state, &agents)?;

    Ok(SetAgentPrivateMemoryEnabledResult {
        agent_id: agent_id.to_string(),
        enabled: false,
        exported_count: export.count,
        deleted_count: deleted,
        export_path: Some(export.path),
    })
}

fn export_agent_private_memories_inner(
    input: ExportAgentPrivateMemoriesInput,
    state: &AppState,
) -> Result<ExportAgentPrivateMemoriesResult, String> {
    let agent_id = input.agent_id.trim();
    if agent_id.is_empty() {
        return Err("agentId is required".to_string());
    }
    let export = memory_store_export_agent_private_memories(&state.data_path, agent_id)?;
    Ok(ExportAgentPrivateMemoriesResult {
        count: export.count,
        path: export.path,
    })
}

fn disable_agent_private_memory_inner(
    input: DisableAgentPrivateMemoryInput,
    state: &AppState,
) -> Result<DisableAgentPrivateMemoryResult, String> {
    let agent_id = input.agent_id.trim();
    if agent_id.is_empty() {
        return Err("agentId is required".to_string());
    }

    let _agents_guard = lock_agents_mutation()?;
    let mut agents = state_read_agents_cached(&state)?;

    let agent_idx = agents
        .iter()
        .position(|a| a.id == agent_id && !a.is_built_in_user)
        .ok_or_else(|| format!("Agent '{}' not found.", agent_id))?;

    if !agents[agent_idx].private_memory_enabled {
        return Ok(DisableAgentPrivateMemoryResult {
            agent_id: agent_id.to_string(),
            enabled: false,
            deleted_count: 0,
        });
    }

    let deleted = memory_store_delete_memories_by_owner_agent_id(&state.data_path, agent_id)?;
    agents[agent_idx].private_memory_enabled = false;
    state_write_agents_cached(&state, &agents)?;

    Ok(DisableAgentPrivateMemoryResult {
        agent_id: agent_id.to_string(),
        enabled: false,
        deleted_count: deleted,
    })
}

#[tauri::command]
async fn get_agent_private_memory_count(
    input: AgentPrivateMemoryCountInput,
    state: State<'_, AppState>,
) -> Result<AgentPrivateMemoryCountResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("get_agent_private_memory_count", move || {
        get_agent_private_memory_count_inner(input, &app_state)
    })
    .await
}

#[tauri::command]
async fn set_agent_memory_recall_mode(
    input: SetAgentMemoryRecallModeInput,
    state: State<'_, AppState>,
) -> Result<SetAgentMemoryRecallModeResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("set_agent_memory_recall_mode", move || {
        set_agent_memory_recall_mode_inner(input, &app_state)
    })
    .await
}

#[tauri::command]
async fn set_agent_private_memory_enabled(
    input: SetAgentPrivateMemoryEnabledInput,
    state: State<'_, AppState>,
) -> Result<SetAgentPrivateMemoryEnabledResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("set_agent_private_memory_enabled", move || {
        set_agent_private_memory_enabled_inner(input, &app_state)
    })
    .await
}

#[tauri::command]
async fn export_agent_private_memories(
    input: ExportAgentPrivateMemoriesInput,
    state: State<'_, AppState>,
) -> Result<ExportAgentPrivateMemoriesResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("export_agent_private_memories", move || {
        export_agent_private_memories_inner(input, &app_state)
    })
    .await
}

#[tauri::command]
async fn disable_agent_private_memory(
    input: DisableAgentPrivateMemoryInput,
    state: State<'_, AppState>,
) -> Result<DisableAgentPrivateMemoryResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("disable_agent_private_memory", move || {
        disable_agent_private_memory_inner(input, &app_state)
    })
    .await
}

#[tauri::command]
async fn import_agent_memories(
    input: ImportAgentMemoriesInput,
    state: State<'_, AppState>,
) -> Result<ImportAgentMemoriesResult, String> {
    let app_state = state.inner().clone();
    offload_blocking("import_agent_memories", move || {
        import_agent_memories_inner(input, &app_state)
    })
    .await
}

fn import_agent_memories_inner(
    input: ImportAgentMemoriesInput,
    state: &AppState,
) -> Result<ImportAgentMemoriesResult, String> {
    let agent_id = input.agent_id.trim();
    if agent_id.is_empty() {
        return Err("agentId is required".to_string());
    }

    let _agents_guard = lock_agents_mutation()?;
    let agents = state_read_agents_cached(state)?;
    if !agents
        .iter()
        .any(|a| a.id == agent_id && !a.is_built_in_user)
    {
        return Err(format!("Agent '{}' not found.", agent_id));
    }

    let stats = memory_store_import_memories_for_agent(&state.data_path, &input.memories, agent_id)?;
    Ok(ImportAgentMemoriesResult {
        imported_count: stats.imported_count,
        created_count: stats.created_count,
        merged_count: stats.merged_count,
        total_count: stats.total_count,
    })
}

#[tauri::command]
async fn load_chat_settings(state: State<'_, AppState>) -> Result<ChatSettings, String> {
    let app_state = state.inner().clone();
    offload_blocking("load_chat_settings", move || {
        load_chat_settings_inner(&app_state)
    })
    .await
}

fn load_chat_settings_inner(state: &AppState) -> Result<ChatSettings, String> {
    // 与写侧同一把锁：聊天设置 = 配置 + 人格表拼出来的视图，读到半更新会给出旧名字或旧开关。
    let _agents_guard = lock_agents_mutation()?;
    let config = read_config(&state.config_path)?;
    let agents = state_read_agents_cached(state)?;
    let runtime_snapshot =
        build_runtime_organization_snapshot_from_parts(&config, &agents)?;
    let runtime_agents = runtime_snapshot.agents;
    let runtime_data = AppData {
        agents: runtime_agents.clone(),
        ..Default::default()
    };

    Ok(ChatSettings {
        assistant_agent_id: state_service_get_assistant_agent_id(state)?,
        user_alias: user_persona_name(&runtime_data),
        pdf_read_mode: state_service_get_pdf_read_mode(state)?,
        background_voice_screenshot_keywords:
            state_service_get_background_voice_screenshot_keywords(state)?,
        background_voice_screenshot_mode: state_service_get_background_voice_screenshot_mode(state)?,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ChatSettingsPatch {
    #[serde(default)]
    assistant_agent_id: Option<String>,
    #[serde(default)]
    user_alias: Option<String>,
    #[serde(default)]
    pdf_read_mode: Option<String>,
    #[serde(default)]
    background_voice_screenshot_keywords: Option<String>,
    #[serde(default)]
    background_voice_screenshot_mode: Option<String>,
}

fn build_chat_settings_payload(state: &AppState, agents: &[AgentProfile], config: &AppConfig) -> Result<ChatSettings, String> {
    let runtime_snapshot =
        build_runtime_organization_snapshot_from_parts(config, agents)?;
    let runtime_data = AppData {
        agents: runtime_snapshot.agents,
        ..Default::default()
    };
    Ok(ChatSettings {
        assistant_agent_id: state_service_get_assistant_agent_id(state)?,
        user_alias: user_persona_name(&runtime_data),
        pdf_read_mode: state_service_get_pdf_read_mode(state)?,
        background_voice_screenshot_keywords: state_service_get_background_voice_screenshot_keywords(
            state,
        )?,
        background_voice_screenshot_mode: state_service_get_background_voice_screenshot_mode(state)?,
    })
}

fn apply_chat_settings_patch(
    state: &AppState,
    agents: &mut Vec<AgentProfile>,
    config: &AppConfig,
    input: ChatSettingsPatch,
) -> Result<ChatSettings, String> {
    let mut agents_changed = false;
    // assistant_agent_id 恒为内置的 default-agent，这里不再接受外部改写，也不再写入 kv。
    if let Some(pdf_read_mode) = input.pdf_read_mode {
        let next = normalize_pdf_read_mode(&pdf_read_mode);
        if state_service_get_pdf_read_mode(state)? != next {
            state_service_set_pdf_read_mode(state, &next)?;
        }
    }
    if let Some(background_voice_screenshot_keywords) = input.background_voice_screenshot_keywords {
        let next = background_voice_screenshot_keywords.trim().to_string();
        if state_service_get_background_voice_screenshot_keywords(state)? != next {
            state_service_set_background_voice_screenshot_keywords(state, &next)?;
        }
    }
    if let Some(background_voice_screenshot_mode) = input.background_voice_screenshot_mode {
        let next = normalize_background_voice_screenshot_mode(&background_voice_screenshot_mode);
        if state_service_get_background_voice_screenshot_mode(state)? != next {
            state_service_set_background_voice_screenshot_mode(state, &next)?;
        }
    }
    if let Some(user_alias) = input.user_alias {
        let trimmed = user_alias.trim();
        if !trimmed.is_empty() {
            if let Some(user_persona) = agents.iter_mut().find(|a| a.id == USER_PERSONA_ID) {
                user_persona.name = trimmed.to_string();
                user_persona.updated_at = now_iso();
                agents_changed = true;
            }
        }
    }
    if agents_changed {
        state_write_agents_cached(state, agents)?;
    }
    build_chat_settings_payload(state, agents, config)
}

#[tauri::command]
async fn save_chat_settings(
    input: ChatSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ChatSettings, String> {
    let patch = ChatSettingsPatch {
        assistant_agent_id: Some(input.assistant_agent_id),
        user_alias: Some(input.user_alias),
        pdf_read_mode: Some(input.pdf_read_mode),
        background_voice_screenshot_keywords: Some(input.background_voice_screenshot_keywords),
        background_voice_screenshot_mode: Some(input.background_voice_screenshot_mode),
    };
    let app_state = state.inner().clone();
    offload_blocking("save_chat_settings", move || {
        patch_chat_settings_inner(patch, &app, &app_state)
    })
    .await
}

#[tauri::command]
async fn patch_chat_settings(
    input: ChatSettingsPatch,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ChatSettings, String> {
    let app_state = state.inner().clone();
    offload_blocking("patch_chat_settings", move || {
        patch_chat_settings_inner(input, &app, &app_state)
    })
    .await
}

fn patch_chat_settings_inner(
    input: ChatSettingsPatch,
    app: &AppHandle,
    state: &AppState,
) -> Result<ChatSettings, String> {
    let payload = {
        let _agents_guard = lock_agents_mutation()?;
        let mut agents = state_read_agents_cached(state)?;
        let config = read_config(&state.config_path)?;
        apply_chat_settings_patch(state, &mut agents, &config, input)?
    };

    // 事件在锁外发：前端收到后会立刻回读设置，持锁发等于让它的回读排队等自己。
    // 三窗口各有一份设置视图（archives 用它更新 userAlias），都要收
    window_event_routing::emit_to_audience(&app, "easy-call:chat-settings-updated", &payload);
    ide_chat_broadcast_notification("chat.settingsUpdated", serde_json::json!(payload));
    broadcast_sidebar_persona_changed();

    Ok(payload)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveAgentAvatarInput {
    agent_id: String,
    mime: String,
    bytes_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClearAgentAvatarInput {
    agent_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AvatarDataPathInput {
    path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncTrayIconInput {
    #[serde(default)]
    agent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AvatarMeta {
    path: String,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AvatarDataUrlOutput {
    data_url: String,
}

fn avatar_storage_dir(state: &AppState) -> Result<PathBuf, String> {
    Ok(app_root_from_data_path(&state.data_path).join("avatars"))
}

fn sanitize_avatar_key(value: &str) -> String {
    let trimmed = value.trim();
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let normalized = out.trim_matches('_');
    if normalized.is_empty() {
        "unknown".to_string()
    } else {
        normalized.to_string()
    }
}

fn normalize_avatar_bytes_to_webp(raw: &[u8]) -> Result<Vec<u8>, String> {
    let image = image::load_from_memory(raw)
        .map_err(|err| format!("Decode avatar image failed: {err}"))?;
    let resized = image.resize_to_fill(256, 256, image::imageops::FilterType::Lanczos3);
    let mut out = Vec::<u8>::new();
    let mut cursor = Cursor::new(&mut out);
    resized
        .write_to(&mut cursor, ImageFormat::WebP)
        .map_err(|err| format!("Encode avatar as webp failed: {err}"))?;
    Ok(out)
}

#[tauri::command]
async fn save_agent_avatar(
    input: SaveAgentAvatarInput,
    state: State<'_, AppState>,
) -> Result<AvatarMeta, String> {
    let app_state = state.inner().clone();
    offload_blocking("save_agent_avatar", move || {
        save_agent_avatar_inner(input, &app_state)
    })
    .await
}

fn save_agent_avatar_inner(
    input: SaveAgentAvatarInput,
    state: &AppState,
) -> Result<AvatarMeta, String> {
    if input.agent_id.trim().is_empty() {
        return Err("agentId is required".to_string());
    }
    if input.bytes_base64.trim().is_empty() {
        return Err("avatar payload is empty".to_string());
    }
    if !input.mime.trim().starts_with("image/") {
        return Err("avatar mime must be image/*".to_string());
    }

    let _agents_guard = lock_agents_mutation()?;
    let mut agents = state_read_agents_cached(&state)?;
    let raw = B64
        .decode(input.bytes_base64.trim())
        .map_err(|err| format!("Decode avatar base64 failed: {err}"))?;
    let webp = normalize_avatar_bytes_to_webp(&raw)?;

    let dir = avatar_storage_dir(&state)?;
    fs::create_dir_all(&dir).map_err(|err| format!("Create avatar directory failed: {err}"))?;
    let safe_id = sanitize_avatar_key(&input.agent_id);
    let file_name = format!("agent-{safe_id}.webp");
    let path = dir.join(&file_name);
    fs::write(&path, webp).map_err(|err| format!("Write avatar file failed: {err}"))?;

    let now = now_iso();
    // 存相对数据根的路径，数据根整体搬迁后仍可解析。
    let avatar_path = avatar_relative_path(&file_name);
    let idx = agents
        .iter()
        .position(|a| a.id == input.agent_id)
        .ok_or_else(|| "Agent not found".to_string())?;
    agents[idx].avatar_path = Some(avatar_path.clone());
    agents[idx].avatar_updated_at = Some(now.clone());
    agents[idx].updated_at = now.clone();
    state_write_agents_cached(&state, &agents)?;

    Ok(AvatarMeta {
        path: avatar_path,
        updated_at: now,
    })
}

#[tauri::command]
async fn clear_agent_avatar(
    input: ClearAgentAvatarInput,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let app_state = state.inner().clone();
    offload_blocking("clear_agent_avatar", move || {
        clear_agent_avatar_inner(input, &app_state)
    })
    .await
}

fn clear_agent_avatar_inner(
    input: ClearAgentAvatarInput,
    state: &AppState,
) -> Result<(), String> {
    if input.agent_id.trim().is_empty() {
        return Err("agentId is required".to_string());
    }

    let _agents_guard = lock_agents_mutation()?;
    let mut agents = state_read_agents_cached(&state)?;
    let target = agents
        .iter()
        .find(|a| a.id == input.agent_id)
        .ok_or_else(|| "Agent not found".to_string())?;

    if let Some(path) = target.avatar_path.as_deref() {
        let p = avatar_path_to_absolute(&state.data_path, path);
        if p.exists() {
            let _ = fs::remove_file(p);
        }
    }
    let now = now_iso();
    let idx = agents
        .iter()
        .position(|a| a.id == input.agent_id)
        .ok_or_else(|| "Agent not found".to_string())?;
    agents[idx].avatar_path = None;
    agents[idx].avatar_updated_at = None;
    agents[idx].updated_at = now;
    state_write_agents_cached(&state, &agents)?;
    Ok(())
}

#[tauri::command]
async fn read_avatar_data_url(
    input: AvatarDataPathInput,
    state: State<'_, AppState>,
) -> Result<AvatarDataUrlOutput, String> {
    let app_state = state.inner().clone();
    offload_blocking("read_avatar_data_url", move || {
        read_avatar_data_url_inner(input, &app_state)
    })
    .await
}

fn read_avatar_data_url_inner(
    input: AvatarDataPathInput,
    state: &AppState,
) -> Result<AvatarDataUrlOutput, String> {
    if input.path.trim().is_empty() {
        // 未设置头像时，返回内置品牌图标作为默认头像。
        let bytes: &[u8] = include_bytes!("../../../../../icons/128x128.png");
        let base64 = B64.encode(bytes);
        return Ok(AvatarDataUrlOutput {
            data_url: format!("data:image/png;base64,{base64}"),
        });
    }
    let avatars_dir = avatar_storage_dir(&state)?;
    let root = fs::canonicalize(&avatars_dir).map_err(|err| {
        format!(
            "Resolve avatar root failed ({}): {err}",
            avatars_dir.to_string_lossy()
        )
    })?;
    let raw_avatar_path = input.path.trim();
    // 相对路径拼当前数据根；绝对路径（历史数据）若指向别的数据根，按文件名到当前 avatars 目录回退。
    let primary = avatar_path_to_absolute(&state.data_path, raw_avatar_path);
    let target = fs::canonicalize(&primary)
        .or_else(|_| {
            let file_name = Path::new(raw_avatar_path)
                .file_name()
                .and_then(|v| v.to_str())
                .unwrap_or_default();
            if file_name.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "avatar file name is empty",
                ));
            }
            fs::canonicalize(avatars_dir.join(file_name))
        })
        .map_err(|err| format!("Resolve avatar path failed ({raw_avatar_path}): {err}"))?;
    if !target.starts_with(&root) {
        return Err("Avatar path is outside allowed avatar directory.".to_string());
    }
    let metadata = fs::metadata(&target)
        .map_err(|err| format!("Read avatar metadata failed: {err}"))?;
    if !metadata.is_file() {
        return Err("Avatar path must be a regular file.".to_string());
    }
    let ext = target
        .extension()
        .and_then(|v| v.to_str())
        .map(|v| v.to_ascii_lowercase())
        .unwrap_or_default();
    // SVG 只按原始字节转 data URL：image crate 不解 SVG，不需要也不允许走解码缩放。
    let mime = match ext.as_str() {
        "webp" => "image/webp",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => return Err("Avatar file type is not allowed (only .webp/.png/.svg).".to_string()),
    };
    let bytes = fs::read(&target)
        .map_err(|err| format!("Read avatar file failed: {err}"))?;
    let base64 = B64.encode(bytes);
    Ok(AvatarDataUrlOutput {
        data_url: format!("data:{mime};base64,{base64}"),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatImageDataUrlInput {
    media_ref: String,
    mime: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatImageDataUrlOutput {
    data_url: String,
}

#[tauri::command]
async fn read_chat_image_data_url(
    input: ChatImageDataUrlInput,
    state: State<'_, AppState>,
) -> Result<ChatImageDataUrlOutput, String> {
    let app_state = state.inner().clone();
    offload_blocking("read_chat_image_data_url", move || {
        read_chat_image_data_url_inner(input, &app_state)
    })
    .await
}

fn read_chat_image_data_url_inner(
    input: ChatImageDataUrlInput,
    state: &AppState,
) -> Result<ChatImageDataUrlOutput, String> {
    let media_ref = input.media_ref.trim();
    if media_ref.is_empty() {
        return Ok(ChatImageDataUrlOutput {
            data_url: String::new(),
        });
    }
    if stored_binary_ref_from_marker(media_ref).is_none() {
        return Err("Chat image mediaRef is invalid.".to_string());
    }
    let mime = input.mime.trim().to_ascii_lowercase();
    if !mime.starts_with("image/") {
        return Err("Chat image mime is invalid.".to_string());
    }
    let base64 = resolve_stored_binary_base64(&state.data_path, media_ref)?;
    Ok(ChatImageDataUrlOutput {
        data_url: format!("data:{mime};base64,{base64}"),
    })
}

#[tauri::command]
fn sync_tray_icon(
    _input: SyncTrayIconInput,
    app: AppHandle,
    _state: State<'_, AppState>,
) -> Result<(), String> {
    sync_default_tray_icon(&app)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ConversationApiSettingsPatch {
    #[serde(default)]
    expert_api_config_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable_string_patch")]
    vision_api_config_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_nullable_string_patch")]
    tool_review_api_config_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_nullable_string_patch")]
    stt_api_config_id: Option<Option<String>>,
    #[serde(default)]
    stt_auto_send: Option<bool>,
}

fn deserialize_nullable_string_patch<'de, D>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    match value {
        None | Some(serde_json::Value::Null) => Ok(Some(None)),
        Some(serde_json::Value::String(text)) => Ok(Some(Some(text))),
        Some(other) => Err(serde::de::Error::custom(format!(
            "expected string or null, got {other}"
        ))),
    }
}

#[cfg(test)]
mod conversation_api_settings_patch_tests {
    use super::*;

    #[test]
    fn conversation_api_settings_patch_distinguishes_missing_null_and_string() {
        let missing: ConversationApiSettingsPatch =
            serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(missing.vision_api_config_id, None);
        assert_eq!(missing.tool_review_api_config_id, None);
        assert_eq!(missing.stt_api_config_id, None);

        let cleared: ConversationApiSettingsPatch = serde_json::from_value(serde_json::json!({
            "visionApiConfigId": null,
            "toolReviewApiConfigId": null,
            "sttApiConfigId": null
        }))
        .unwrap();
        assert_eq!(cleared.vision_api_config_id, Some(None));
        assert_eq!(cleared.tool_review_api_config_id, Some(None));
        assert_eq!(cleared.stt_api_config_id, Some(None));

        let selected: ConversationApiSettingsPatch = serde_json::from_value(serde_json::json!({
            "visionApiConfigId": "vision-api",
            "toolReviewApiConfigId": "review-api",
            "sttApiConfigId": "stt-api"
        }))
        .unwrap();
        assert_eq!(
            selected.vision_api_config_id,
            Some(Some("vision-api".to_string()))
        );
        assert_eq!(
            selected.tool_review_api_config_id,
            Some(Some("review-api".to_string()))
        );
        assert_eq!(
            selected.stt_api_config_id,
            Some(Some("stt-api".to_string()))
        );
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetAgentPrimaryApiConfigInput {
    agent_id: String,
    api_config_id: String,
}

fn build_conversation_api_settings_payload(config: &AppConfig) -> ConversationApiSettings {
    ConversationApiSettings {
        expert_api_config_id: config.expert_api_config_id.clone(),
        vision_api_config_id: config.vision_api_config_id.clone(),
        tool_review_api_config_id: config.tool_review_api_config_id.clone(),
        stt_api_config_id: config.stt_api_config_id.clone(),
        stt_auto_send: config.stt_auto_send,
    }
}

fn apply_conversation_api_settings_patch(config: &mut AppConfig, input: ConversationApiSettingsPatch) {
    if let Some(expert_api_config_id) = input.expert_api_config_id {
        config.expert_api_config_id = expert_api_config_id;
    }
    if let Some(vision_api_config_id) = input.vision_api_config_id {
        config.vision_api_config_id = vision_api_config_id;
    }
    if let Some(tool_review_api_config_id) = input.tool_review_api_config_id {
        config.tool_review_api_config_id = tool_review_api_config_id;
    }
    if let Some(stt_api_config_id) = input.stt_api_config_id {
        config.stt_api_config_id = stt_api_config_id;
    }
    if let Some(stt_auto_send) = input.stt_auto_send {
        config.stt_auto_send = stt_auto_send;
    }
}

#[tauri::command]
async fn save_conversation_api_settings(
    input: ConversationApiSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ConversationApiSettings, String> {
    let patch = ConversationApiSettingsPatch {
        expert_api_config_id: Some(input.expert_api_config_id),
        vision_api_config_id: Some(input.vision_api_config_id),
        tool_review_api_config_id: Some(input.tool_review_api_config_id),
        stt_api_config_id: Some(input.stt_api_config_id),
        stt_auto_send: Some(input.stt_auto_send),
    };
    let app_state = state.inner().clone();
    offload_blocking("save_conversation_api_settings", move || {
        patch_conversation_api_settings_inner(patch, &app, &app_state)
    })
    .await
}

#[tauri::command]
async fn patch_conversation_api_settings(
    input: ConversationApiSettingsPatch,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ConversationApiSettings, String> {
    let app_state = state.inner().clone();
    offload_blocking("patch_conversation_api_settings", move || {
        patch_conversation_api_settings_inner(input, &app, &app_state)
    })
    .await
}

fn patch_conversation_api_settings_inner(
    input: ConversationApiSettingsPatch,
    app: &AppHandle,
    state: &AppState,
) -> Result<ConversationApiSettings, String> {
    let mut payload_slot: Option<ConversationApiSettings> = None;
    // 字段级 mutate：锁内读原文再改，防止与其它配置 setter 并发时互相覆盖。
    state_mutate_config_cached(state, |config| {
        apply_conversation_api_settings_patch(config, input);
        normalize_app_config(config);
        payload_slot = Some(build_conversation_api_settings_payload(config));
        Ok(())
    })?;
    let payload = payload_slot
        .ok_or_else(|| "保存对话模型设置失败：配置未读取".to_string())?;

    // 会话接口设置：只有 config 与 chat 各有一份视图
    window_event_routing::emit_to_audience(&app, "easy-call:conversation-api-updated", &payload);
    ide_chat_broadcast_notification("conversation.apiUpdated", serde_json::json!(payload));
    broadcast_sidebar_provider_changed();

    Ok(payload)
}

#[tauri::command]
async fn set_agent_primary_api_config(
    input: SetAgentPrimaryApiConfigInput,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let app_state = state.inner().clone();
    offload_blocking("set_agent_primary_api_config", move || {
        set_agent_primary_api_config_inner(input, &app, &app_state)
    })
    .await
}

fn set_agent_primary_api_config_inner(
    input: SetAgentPrimaryApiConfigInput,
    app: &AppHandle,
    state: &AppState,
) -> Result<AppConfig, String> {
    let agent_id = input.agent_id.trim();
    if agent_id.is_empty() {
        return Err("Agent ID is required.".to_string());
    }
    let api_config_id = input.api_config_id.trim();
    if api_config_id.is_empty() {
        return Err("API config ID is required.".to_string());
    }

    let _agents_guard = lock_agents_mutation()?;
    let config = state_read_config_cached(state)?;
    let selected_api = config
        .api_configs
        .iter()
        .find(|item| item.id.trim() == api_config_id)
        .ok_or_else(|| format!("API config '{api_config_id}' not found."))?;
    if !selected_api.enable_text {
        return Err(format!("API config '{api_config_id}' does not support chat text."));
    }

    let mut agents = state_read_agents_cached(state)?;
    {
        let Some(target_agent) = agents
            .iter_mut()
            .find(|item| item.id.trim() == agent_id)
        else {
            return Err(format!("Agent '{agent_id}' not found."));
        };
        if !target_agent.is_subagent {
            return Err(format!(
                "Agent '{agent_id}' does not accept a delegate model; only subagents read apiConfigIds."
            ));
        }

        let mut next_ids = target_agent.api_config_ids.clone();
        if next_ids.first().map(|item| item.trim()) == Some(api_config_id) {
            // 顺序已正确，保持不动。
        } else {
            next_ids.retain(|item| !item.trim().eq_ignore_ascii_case(api_config_id));
            if next_ids.is_empty() {
                next_ids.push(api_config_id.to_string());
            } else {
                next_ids[0] = api_config_id.to_string();
            }
        }

        let mut seen = std::collections::HashSet::<String>::new();
        target_agent.api_config_ids = next_ids
            .into_iter()
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .filter(|item| seen.insert(item.to_ascii_lowercase()))
            .collect::<Vec<_>>();
        // 旧单值字段已停用：读取只认 apiConfigIds，写回时顺手清空。
        target_agent.api_config_id.clear();
        target_agent.updated_at = now_iso();
    }
    // 配置本体没动过，不写盘：全局端点字段删除后 config 已是只读原样，
    // 再写一次等于空转。agents 写盘是真实变更，
    // 下面的 config-updated 广播沿用旧契约（调用方刷新用），不跟着删。
    state_write_agents_cached(state, &agents)?;
    let runtime_config = runtime_config_for_transport(&config);

    // 广播必须在释放人格锁之后：接收方会回读人格表，持锁发等于让它们的回读排队等自己。
    drop(_agents_guard);
    // 全局配置变更：archives 按 uiFont / uiSizeScale 调整自身排版，三个常驻窗口都要收
    window_event_routing::emit_to_audience(&app, "easy-call:config-updated", &runtime_config);
    broadcast_sidebar_persona_changed();
    broadcast_sidebar_provider_changed();

    Ok(config)
}

// ==================== 外部智能体：启用 / 停用 ====================

/// 启用 / 停用外部智能体时的失败分类。
///
/// 第一类需要展示给用户（找不到外部智能体），第二类是内部缺陷：读写人格配置失败。
/// 不用 `String` 承载，是因为调用方要按类别决定提示文案与能否重试，而不是解析文本。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
enum ExternalAgentToggleError {
    /// 找不到这个外部智能体：名字在 PATH 上解析不到，也不是一个存在的绝对路径。
    CliNotFound { backend: String, program: String },
    /// 读写人格配置失败（内部缺陷）。
    Storage { message: String },
}

impl std::fmt::Display for ExternalAgentToggleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CliNotFound { backend, program } => {
                write!(f, "找不到外部智能体：backend={backend} program={program}")
            }
            Self::Storage { message } => write!(f, "读写人格配置失败：{message}"),
        }
    }
}

/// 人格配置读写的既有失败都是 `String`，统一归到内部缺陷那一类。
impl From<String> for ExternalAgentToggleError {
    fn from(message: String) -> Self {
        Self::Storage { message }
    }
}

/// 启用 / 停用的回执：启用时带回对应人格 id，前端后续改模型直接用它，不必等重扫。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ExternalAgentToggleOutcome {
    agent_id: Option<String>,
}

/// 启用 / 停用外部智能体的入参。
///
/// 桌面端按命令参数逐个传，Web 端（JSON-RPC）把整个 `input` 对象传进来，两边共用这一份形状，
/// 免得两处各写一遍字段名。
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetExternalAgentEnabledInput {
    backend: String,
    program: String,
    display_name: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    thinking_level: Option<String>,
    enabled: bool,
}

/// 启用或停用一条外部智能体对应的外部智能体。
///
/// 外部智能体就是一个智能体：启用＝往 `config/external_agents/` 写一份 `external` 有值的
/// `AgentProfile`，停用＝删掉那份。认人靠 `external.backend + external.program`，
/// 不靠显示名——用户改了名字不该变成两条。
#[tauri::command]
async fn set_external_agent_enabled(
    backend: String,
    program: String,
    display_name: String,
    model: Option<String>,
    thinking_level: Option<String>,
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<ExternalAgentToggleOutcome, ExternalAgentToggleError> {
    set_external_agent_enabled_inner(
        &state,
        &backend,
        &program,
        &display_name,
        model.as_deref(),
        thinking_level.as_deref(),
        enabled,
    )
}

fn set_external_agent_enabled_inner(
    state: &AppState,
    backend: &str,
    program: &str,
    display_name: &str,
    model: Option<&str>,
    thinking_level: Option<&str>,
    enabled: bool,
) -> Result<ExternalAgentToggleOutcome, ExternalAgentToggleError> {
    let backend = backend.trim().to_ascii_lowercase();
    let program = program.trim().to_string();
    let display_name = display_name.trim().to_string();
    let model = model
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    // `None` 是「不覆盖」，不是某个默认档：空字符串也只当没写，不归一成档位名。
    let thinking_level = thinking_level
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let _agents_guard = lock_agents_mutation()?;
    let mut agents = state_read_agents_cached(state)?;
    // 认人只有一套实现：扫描回填与启用命令都走 find_enabled_external_agent_id，
    // 口径（backend 忽略大小写、program 比文件名主干）收敛在那一处。
    let existing = find_enabled_external_agent_id(&agents, &backend, &program)
        .and_then(|agent_id| agents.iter().position(|agent| agent.id == agent_id));

    if enabled {
        match existing {
            // 已经在用：更新 model、思考档位与 program。名字与其它字段属于用户的编辑成果，不改。
            Some(index) => {
                let Some(spec) = agents[index].external.as_mut() else {
                    return Err(ExternalAgentToggleError::Storage {
                        message: format!("人格 {} 命中身份却没有 external", agents[index].id),
                    });
                };
                spec.model = model;
                spec.thinking_level = thinking_level;
                // 认人比的是文件名主干，所以同一个外部智能体的两份安装（`…/npm/codex.cmd` 与
                // `C:\tools\codex\codex.cmd`）会被认成同一条。若不把 program 换成这次传入的
                // 那个，启用第二份时会报成功而实际一直拉起第一份。
                if !program.is_empty() {
                    spec.program = Some(program.clone());
                }
                state_write_agents_cached(state, &agents)?;
                let agent_id = agents[index].id.trim().to_string();
                Ok(ExternalAgentToggleOutcome {
                    agent_id: Some(agent_id),
                })
            }
            None => {
                // 只有新建才需要确认这个外部智能体真能跑。已经在用的那份往往只把可执行文件名
                // 记在 `program` 上（甚至没记），改个模型不该因为解析不到路径就失败——
                // 那样界面点了保存什么都不会变，而且看不出为什么。
                if resolve_program_path(&program).is_none() {
                    return Err(ExternalAgentToggleError::CliNotFound {
                        backend: backend.clone(),
                        program: program.clone(),
                    });
                }
                let previous_agents = agents.clone();
                let new_agent = build_external_agent(
                    &display_name,
                    &backend,
                    &program,
                    model,
                    thinking_level,
                )?;
                let new_agent_id = new_agent.id.clone();
                agents.push(new_agent);
                // 短 ID 与保存人格那条路径同一套分配：列表里要显示号，不等下次保存再补。
                match inherit_or_assign_agent_short_ids(state, &previous_agents, &mut agents) {
                    Ok(0) => {}
                    Ok(count) => runtime_log_info(format!(
                        "[短ID] 完成 任务=启用外部智能体时分配短ID 新增={count} agent={new_agent_id}"
                    )),
                    Err(err) => runtime_log_warn(format!(
                        "[短ID] 失败 任务=启用外部智能体时分配短ID 原因={err}"
                    )),
                }
                state_write_agents_cached(state, &agents)?;
                runtime_log_info(format!(
                    "[外部智能体] 完成 任务=启用 状态=完成 backend={backend} program={program} agent={new_agent_id}"
                ));
                Ok(ExternalAgentToggleOutcome {
                    agent_id: Some(new_agent_id),
                })
            }
        }
    } else {
        let Some(index) = existing else {
            // 本来就没有：停用是幂等的。
            return Ok(ExternalAgentToggleOutcome { agent_id: None });
        };
        let agent_id = agents[index].id.trim().to_string();
        // 停用不拦：仍有会话挂在这个智能体下时，会话端会自己显示「接管人不可用」并给出换人入口。
        // 拦住停用只会把人卡进死结——会话删不掉，智能体也就永远停不掉。这里只留痕备查。
        match conversations_using_agent(state, &agent_id) {
            Ok(in_use) if !in_use.is_empty() => runtime_log_warn(format!(
                "[外部智能体] 完成 任务=停用 状态=仍有会话挂在该智能体下 数量={} agent={agent_id}",
                in_use.len()
            )),
            Ok(_) => {}
            Err(err) => runtime_log_warn(format!(
                "[外部智能体] 失败 任务=停用前统计占用 原因={err} agent={agent_id}"
            )),
        }
        agents.remove(index);
        // 落盘走既有路径：write_agents_dir 会把这个 id 的文件一起清掉。
        state_write_agents_cached(state, &agents)?;
        runtime_log_info(format!(
            "[外部智能体] 完成 任务=停用 状态=完成 backend={backend} program={program} agent={agent_id}"
        ));
        Ok(ExternalAgentToggleOutcome { agent_id: None })
    }
}

/// 有哪些会话正挂在这个人格上。
///
/// 只读会话元数据的 `agent_id` 列，不整读会话（列表用 metadata）。
fn conversations_using_agent(
    state: &AppState,
    agent_id: &str,
) -> Result<Vec<String>, ExternalAgentToggleError> {
    let agent_id = agent_id.trim();
    if agent_id.is_empty() {
        return Ok(Vec::new());
    }
    let conversations =
        message_store::chat_metadata_store_list_search_conversations(&state.data_path)?;
    Ok(conversations
        .into_iter()
        .filter(|conversation| conversation.agent_id.trim() == agent_id)
        .map(|conversation| conversation.conversation_id)
        .collect())
}

/// 造一份新的外部智能体人格。
///
/// 用文件形状（serde）构造，而不是逐字段列二十几个默认值：外部人格在盘上就是这份 JSON，
/// 走同一条路径才不会出现「命令行造出来的」和「手写文件读进来的」两套默认。
fn build_external_agent(
    display_name: &str,
    backend: &str,
    program: &str,
    model: Option<String>,
    thinking_level: Option<String>,
) -> Result<AgentProfile, ExternalAgentToggleError> {
    let value = serde_json::json!({
        "id": format!("agent-{}", uuid::Uuid::new_v4()),
        "name": display_name,
        // 外部智能体自带提示词体系，这里不塞东西。
        "systemPrompt": "",
        "external": {
            "backend": backend,
            "program": program,
            "model": model,
            "thinkingLevel": thinking_level,
        },
    });
    let mut agent = serde_json::from_value::<AgentProfile>(value).map_err(|err| {
        ExternalAgentToggleError::Storage {
            message: format!("构造外部智能体人格失败: {err}"),
        }
    })?;
    // 与读盘路径同一套补齐：时间戳、id 兜底。
    normalize_agent(&mut agent);
    apply_default_agent_name(&mut agent);
    Ok(agent)
}
