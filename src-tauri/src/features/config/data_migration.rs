const LAYOUT_FILE_AGENTS: &str = "agents.json";

/// 旧单文件人格库的结构：`{"agents": [...]}`。只在本模块读写。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AgentsFile {
    #[serde(default)]
    agents: Vec<AgentProfile>,
}

fn app_layout_agents_path(path: &PathBuf) -> PathBuf {
    app_layout_config_dir(path).join(LAYOUT_FILE_AGENTS)
}

fn build_agents_file(agents: &[AgentProfile]) -> AgentsFile {
    AgentsFile {
        agents: agents.to_vec(),
    }
}

// ==================== 人格文件：内置打底 + 文件覆盖，逐条容错 ====================






#[cfg(test)]
fn read_agents_shard(path: &PathBuf) -> Result<Vec<AgentProfile>, String> {
    read_agents_shard_outcome(path)
}

/// 读旧单文件人格库：只读，不修复、不备份、不写回。
///
/// 读不到或解析不了就返回 Err，由各步迁移入口记日志并跳过这一步——
/// 迁移不允许失败，但也不需要假装读到了东西。
fn read_agents_shard_outcome(path: &PathBuf) -> Result<Vec<AgentProfile>, String> {
    let agents_path = app_layout_agents_path(path);
    if !agents_path.exists() {
        return Ok(built_in_agents());
    }
    let content = fs::read_to_string(&agents_path)
        .map_err(|err| format!("读取旧人格文件失败（{}）：{err}", agents_path.display()))?;
    let parsed = parse_agents_jsonc(&content, &agents_jsonc_options()).map_err(|err| {
        format!(
            "旧人格文件 JSON 无效（{}）：{}",
            agents_path.display(),
            err.detail
        )
    })?;
    let items = agents_items_from_value(&parsed).unwrap_or_default();
    let (file_agents, _skipped, _normalized) = parse_agents_items(&items);
    let mut merged = merge_agents_with_built_in(file_agents);
    for agent in merged.iter_mut() {
        apply_default_agent_name(agent);
    }
    Ok(merged)
}




fn write_agents_shard(path: &PathBuf, agents: &[AgentProfile]) -> Result<bool, String> {
    let agents_path = app_layout_agents_path(path);
    fs::create_dir_all(app_layout_config_dir(path))
        .map_err(|err| format!("Create config layout dir failed: {err}"))?;
    write_json_file_atomic_if_changed(
        &agents_path,
        &build_agents_file(&agents_to_persist(agents)),
        "agents file",
    )
}

struct DataMigrationContext<'a> {
    state: &'a AppState,
    config: &'a AppConfig,
}

/// V6 迁移步骤：把 `agents.json` 里的绝对头像路径归一为相对数据根的相对路径。
/// - 已是相对路径：跳过（幂等）。
/// - 绝对路径且当前 avatars 目录存在同名文件：改写为 `avatars/<文件名>`。
/// - 找不到同名文件：保留原值并告警，不做无声抹除。
/// 迁移入口：迁移不允许失败——任何数据问题都只记日志并当作「这一步没改动」，
/// 版本照常推进，绝不让用户每次启动都撞同一堵墙。
fn migrate_v5_to_v6(context: &DataMigrationContext<'_>) -> bool {
    match migrate_v5_to_v6_inner(context) {
        Ok(changed) => changed,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v6头像相对路径 原因=这一步无法完成 错误={err}"
            ));
            false
        }
    }
}

fn migrate_v5_to_v6_inner(context: &DataMigrationContext<'_>) -> Result<bool, String> {
    let mut agents = read_agents_shard_outcome(&context.state.data_path)?;
    let avatars_dir = avatar_storage_dir(context.state)?;
    let mut changed = false;
    let mut rewritten = 0usize;
    let mut kept = 0usize;
    for agent in agents.iter_mut() {
        let Some(raw) = agent
            .avatar_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        let candidate = PathBuf::from(raw);
        if !candidate.is_absolute() {
            continue;
        }
        let file_name = candidate
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        if !file_name.is_empty() && avatars_dir.join(file_name).is_file() {
            agent.avatar_path = Some(avatar_relative_path(file_name));
            changed = true;
            rewritten += 1;
        } else {
            kept += 1;
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 头像路径无法归一 任务=v6头像相对路径 原值={} 原因=当前头像目录未找到同名文件",
                raw
            ));
        }
    }
    if changed {
        write_agents_shard(&context.state.data_path, &agents)?;
    }
    runtime_log_info(format!(
        "[存储] 应用数据迁移 头像路径迁移完成 任务=v6头像相对路径 改写={rewritten} 保留={kept}"
    ));
    Ok(changed)
}

/// V7 迁移步骤：移除已废弃的 HR 人格，并从各人格的下级列表里摘除对它的引用。
/// HR 机制已整体下线，但历史数据里可能已经落下一个 `hr` 人格节点，且主助理的下级列表里含 `hr`。
/// 幂等：既无 `hr` 节点、也无对它的引用时不写盘。
/// 迁移入口：迁移不允许失败——任何数据问题都只记日志并当作「这一步没改动」，
/// 版本照常推进，绝不让用户每次启动都撞同一堵墙。
fn migrate_v6_to_v7(context: &DataMigrationContext<'_>) -> bool {
    match migrate_v6_to_v7_inner(context) {
        Ok(changed) => changed,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v7移除HR人格 原因=这一步无法完成 错误={err}"
            ));
            false
        }
    }
}

fn migrate_v6_to_v7_inner(context: &DataMigrationContext<'_>) -> Result<bool, String> {
    /// 已废弃的 HR 人格 id；仅本迁移使用，业务代码不再感知。
    const LEGACY_HR_AGENT_ID: &str = "hr";
    let mut agents = read_agents_shard_outcome(&context.state.data_path)?;
    let mut pruned_refs = 0usize;
    for agent in agents.iter_mut() {
        let before = agent.child_agent_ids.len();
        agent
            .child_agent_ids
            .retain(|child| child.trim() != LEGACY_HR_AGENT_ID);
        pruned_refs += before - agent.child_agent_ids.len();
    }
    let removed_nodes = agents
        .iter()
        .filter(|agent| agent.id == LEGACY_HR_AGENT_ID)
        .count();
    agents.retain(|agent| agent.id != LEGACY_HR_AGENT_ID);
    let changed = removed_nodes > 0 || pruned_refs > 0;
    if changed {
        write_agents_shard(&context.state.data_path, &agents)?;
        runtime_log_info(format!(
            "[存储] 应用数据迁移 HR 人格清理完成 任务=v7移除HR人格 删除节点={removed_nodes} 摘除下级引用={pruned_refs}"
        ));
    }
    Ok(changed)
}

/// V8 迁移步骤：把内置副手人格的 `is_built_in_system` 从 true 纠正为 false。
/// 副手是内置组织成员，不是「只做系统播报、不在选择器出现」的系统人格。
/// 幂等：副手已是 false 时不写盘。
/// 迁移入口：迁移不允许失败——任何数据问题都只记日志并当作「这一步没改动」，
/// 版本照常推进，绝不让用户每次启动都撞同一堵墙。
fn migrate_v7_to_v8(context: &DataMigrationContext<'_>) -> bool {
    match migrate_v7_to_v8_inner(context) {
        Ok(changed) => changed,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v8副手非系统 原因=这一步无法完成 错误={err}"
            ));
            false
        }
    }
}

fn migrate_v7_to_v8_inner(context: &DataMigrationContext<'_>) -> Result<bool, String> {
    let mut agents = read_agents_shard_outcome(&context.state.data_path)?;
    let mut corrected = 0usize;
    for agent in agents.iter_mut() {
        if agent.id.trim() == DEPUTY_AGENT_ID && agent.is_built_in_system {
            agent.is_built_in_system = false;
            corrected += 1;
        }
    }
    let changed = corrected > 0;
    if changed {
        write_agents_shard(&context.state.data_path, &agents)?;
        runtime_log_info(format!(
            "[存储] 应用数据迁移 副手人格标记纠正完成 任务=v8副手非系统 内置系统=true→false 纠正节点={corrected}"
        ));
    }
    Ok(changed)
}

/// V9：人格从单文件 `config/agents.json` 拆成 `config/agents/<id>.json`，一人格一文件。
///
/// 只做拆分：旧文件读一次（只读，不写、不删、不改名），在 `Value` 层按 `id` 原样落盘，
/// 不反序列化成人格、不校验字段、不读回比对、不备份、不修复。目录里已有同名文件就跳过。
/// 迁移入口：迁移不允许失败——任何数据问题都只记日志并当作「这一步没改动」，
/// 版本照常推进，绝不让用户每次启动都撞同一堵墙。
fn migrate_v8_to_v9(context: &DataMigrationContext<'_>) -> bool {
    match migrate_v8_to_v9_inner(context) {
        Ok(changed) => changed,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v9人格按文件拆分 原因=这一步无法完成 错误={err}"
            ));
            false
        }
    }
}

fn migrate_v8_to_v9_inner(context: &DataMigrationContext<'_>) -> Result<bool, String> {
    let legacy_path = app_layout_agents_path(&context.state.data_path);
    if !legacy_path.exists() {
        // 从来没有过单文件人格库：没有要拆的东西，这一步直接算完成。
        return Ok(false);
    }
    let content = fs::read_to_string(&legacy_path)
        .map_err(|err| format!("读取旧人格文件失败（{}）：{err}", legacy_path.display()))?;
    let parsed = parse_agents_jsonc(&content, &agents_jsonc_options())
        .map_err(|err| format!("旧人格文件 JSON 无效（{}）：{}", legacy_path.display(), err.detail))?;
    let items = agents_items_from_value(&parsed).unwrap_or_default();
    let agents_dir = app_layout_agents_dir(&context.state.data_path);
    fs::create_dir_all(&agents_dir)
        .map_err(|err| format!("Create agents layout dir failed: {err}"))?;
    let mut written = 0usize;
    let mut skipped = 0usize;
    for (index, mut item) in items.into_iter().enumerate() {
        // 非对象条目（字符串、数字、数组）写不出人格，也不能去碰它的键：
        // `item["id"] = ...` 对非对象会直接 panic，而 panic 不是 Err，
        // 迁移入口的兜底抓不到，启动期加载配置就崩。
        if !item.is_object() {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v9人格按文件拆分，第 {} 条不是人格对象 值={}",
                index + 1,
                item
            ));
            continue;
        }
        let existing_id = item
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        // 缺 id 的条目要就地补一个，再写文件：只换文件名不写 id 的话，每次读取都会
        // 生成一个新 uuid，人格身份在重启之间漂移，组织边和会话上记的 agent id 全部指空。
        //
        // 补的 id 由「条目内容 + 位置」派生，不是随机 uuid：版本写回失败导致这一步
        // 重跑时，同一份旧数据要拆出同一批 id，否则会凭空多出一批重复人格。
        let id = if existing_id.is_empty() {
            let generated = format!(
                "agent-{:08x}-{}",
                short_id_hash(&format!("{index}:{item}")),
                index + 1
            );
            item["id"] = Value::String(generated.clone());
            generated
        } else {
            existing_id
        };
        let file_path = app_layout_agent_file_path(&context.state.data_path, &id);
        if file_path.exists() {
            // 目录里已经有这一份：不覆盖，已经写好的就是当前值。
            skipped += 1;
            continue;
        }
        write_json_file_atomic_if_changed(&file_path, &item, "agent file")?;
        written += 1;
    }
    runtime_log_info(format!(
        "[存储] 应用数据迁移 人格按文件拆分完成 任务=v9人格按文件拆分 写入={written} 已存在跳过={skipped}"
    ));
    Ok(written > 0)
}

/// V2：空壳工作区补齐为 assistant 工作区。
/// 迁移入口：迁移不允许失败——任何数据问题都只记日志并当作「这一步没改动」，
/// 版本照常推进，绝不让用户每次启动都撞同一堵墙。
fn migrate_v1_to_v2(context: &DataMigrationContext<'_>) -> bool {
    match migrate_v1_to_v2_inner(context) {
        Ok(changed) => changed,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v2补齐会话工作区 原因=这一步无法完成 错误={err}"
            ));
            false
        }
    }
}

fn migrate_v1_to_v2_inner(context: &DataMigrationContext<'_>) -> Result<bool, String> {
    let db_path = app_layout_chat_dir(&context.state.data_path).join("chat_metadata.sqlite");
    if !db_path.exists() {
        // 还没有会话元数据库：没有要补的会话。
        return Ok(false);
    }
    let conn = rusqlite::Connection::open(&db_path)
        .map_err(|err| format!("打开会话元数据库失败: {err}"))?;
    let rows = {
        let mut statement = conn
            .prepare(
                "SELECT conversation_id, metadata_json, status, conversation_kind
                   FROM conversation_metadata",
            )
            .map_err(|err| format!("准备会话元数据查询失败: {err}"))?;
        let mapped = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(|err| format!("查询会话元数据失败: {err}"))?;
        mapped.filter_map(Result::ok).collect::<Vec<_>>()
    };
    let mut conversation_writes = 0usize;
    for (conversation_id, raw, column_status, column_kind) in rows {
        let Ok(mut value) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(shell_workspaces) =
            migration_empty_workspace_fill(context, &value, &column_status, &column_kind)
        else {
            continue;
        };
        value["shellWorkspaces"] = serde_json::to_value(&shell_workspaces)
            .map_err(|err| format!("序列化工作区失败: {err}"))?;
        value["shellWorkspacePath"] = Value::Null;
        let updated = serde_json::to_string(&value)
            .map_err(|err| format!("序列化会话元数据失败: {err}"))?;
        conn.execute(
            "UPDATE conversation_metadata SET metadata_json=?1 WHERE conversation_id=?2",
            rusqlite::params![updated, conversation_id],
        )
        .map_err(|err| format!("写回会话元数据失败: {err}"))?;
        conversation_writes += 1;
    }
    if conversation_writes > 0 {
        runtime_log_info(format!(
            "[存储] 应用数据迁移 工作区补齐完成 任务=v2补齐会话工作区 写入会话={conversation_writes}"
        ));
    }
    Ok(conversation_writes > 0)
}

/// 空壳会话要补的工作区；不需要补就返回 `None`。
///
/// 判定全部落在元数据字段上，不构造完整会话快照：可见性、本地普通会话、未归档
/// 这三条本来只读 `conversationKind` / `id` / `status` / `archivedAt`。
fn migration_empty_workspace_fill(
    context: &DataMigrationContext<'_>,
    value: &Value,
    column_status: &str,
    column_kind: &str,
) -> Option<Vec<ShellWorkspaceConfig>> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").trim();
    // 骨以 SQL 列为权威；列还没被 V5 填过的老库（空串）回退读 JSON 老键。
    let kind = if column_kind.trim().is_empty() {
        text("conversationKind")
    } else {
        column_kind.trim()
    };
    let status = if column_status.trim().is_empty() {
        text("status")
    } else {
        column_status.trim()
    };
    // 追问、委托、远程联系人都不在会话前台列表里，也就不该被补工作区。
    if matches!(
        kind,
        CONVERSATION_KIND_DELEGATE | CONVERSATION_KIND_REMOTE_IM_CONTACT | CONVERSATION_KIND_SIDE_CHAT
    ) {
        return None;
    }
    if kind != CONVERSATION_KIND_CHAT {
        return None;
    }
    if text("id") == SYSTEM_NOTIFICATION_CONVERSATION_ID
        || kind == CONVERSATION_KIND_SYSTEM_NOTIFICATION
    {
        return None;
    }
    if status == "archived" || !text("archivedAt").is_empty() {
        return None;
    }
    if value
        .get("shellWorkspaces")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            // 原逻辑判的是「规范化后还剩几项」，而规范化只看路径能不能解析出候选，
            // 候选解析的唯一条件是 path 非空——所以「有没有一项 path 非空」就是等价判据。
            items.iter().any(|item| {
                item.get("path")
                    .and_then(Value::as_str)
                    .is_some_and(|path| !path.trim().is_empty())
            })
        })
    {
        return None;
    }
    // 旧字段里有主工作区路径就沿用它，但和原来一样要求目录真实存在，否则退回 assistant 工作区。
    let legacy_path = text("shellWorkspacePath");
    if !legacy_path.is_empty() && std::path::Path::new(legacy_path).is_dir() {
        return Some(vec![migration_main_workspace(
            legacy_path.to_string(),
            legacy_path.to_string(),
        )]);
    }
    let (path, name) = migration_assistant_workspace_source(context);
    Some(vec![migration_main_workspace(path, name)])
}

fn migration_main_workspace(path: String, name: String) -> ShellWorkspaceConfig {
    ShellWorkspaceConfig {
        id: "assistant-main-workspace".to_string(),
        name,
        path,
        level: SHELL_WORKSPACE_LEVEL_MAIN.to_string(),
        access: SHELL_WORKSPACE_ACCESS_FULL_ACCESS.to_string(),
        built_in: false,
    }
}

/// assistant 主工作区的路径与显示名：取配置里 system 级工作区，没有就用 llm workspace 根。
///
/// 相对路径按 llm workspace 根解析，与原逻辑的候选解析一致。
fn migration_assistant_workspace_source(context: &DataMigrationContext<'_>) -> (String, String) {
    let system_workspace = context
        .config
        .shell_workspaces
        .iter()
        .find(|workspace| workspace.level.trim() == SHELL_WORKSPACE_LEVEL_SYSTEM);
    let raw_path = system_workspace
        .map(|workspace| workspace.path.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            context
                .state
                .llm_workspace_path
                .to_string_lossy()
                .to_string()
        });
    let resolved = std::path::PathBuf::from(&raw_path);
    let path = if resolved.is_absolute() {
        raw_path
    } else {
        context
            .state
            .llm_workspace_path
            .join(resolved)
            .to_string_lossy()
            .to_string()
    };
    let name = system_workspace
        .map(|workspace| workspace.name.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| path.clone());
    (path, name)
}

/// 迁移模块内的临时文件路径：同目录、带 pid 与自增序号，避免并发写撞名。
///
/// 复制自业务写盘那份（`config_toml_write::next_config_tmp_path`），不调用业务层——
/// 迁移必须在业务层尚未就绪时也能独立工作。
fn migration_tmp_path(path: &PathBuf) -> Result<PathBuf, String> {
    static MIGRATION_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "无效的配置文件路径".to_string())?;
    let seq = MIGRATION_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Ok(path.with_file_name(format!(
        "{file_name}.{}.{seq}.mig.tmp",
        std::process::id()
    )))
}

/// 迁移模块内的原子落盘：同目录临时文件 + rename 覆盖。
///
/// 中途失败只会留下一份临时文件，目标文件要么是旧内容、要么是新内容，不存在写了一半的配置。
fn migration_write_bytes_atomic(path: &PathBuf, bytes: &[u8]) -> Result<(), String> {
    let tmp = migration_tmp_path(path)?;
    if let Err(err) = fs::write(&tmp, bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("写临时文件失败：{err}"));
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("替换目标文件失败：{err}"));
    }
    Ok(())
}

/// 迁移的输入：TOML 时代的现行名 `app_config.toml` 优先，其次是更旧的 `config.toml`。
///
/// 迁移直接读这两个名字之一，不做 `config.toml → app_config.toml` 的中间跳。
///
/// 两者同时存在时现行名优先：那通常是早就搬过、旧文件一直留着没删的用户，拿陈年旧
/// 文件盖掉当前配置是灾难性的。也不做「新文件里 `apiProviders` 为空就仍该搬」这种启发式
/// 判定：自己发明约定去兜一个还没发生的场景，一旦误判后果比「少搬一次」严重得多。
fn find_legacy_toml_config(config_path: &PathBuf) -> Option<PathBuf> {
    let current = config_path.with_file_name("app_config.toml");
    if current.exists() {
        return Some(current);
    }
    let legacy = config_path.with_file_name("config.toml");
    if legacy.exists() {
        return Some(legacy);
    }
    None
}

/// 应用数据迁移入口：按版本逐级推进，每升一级立刻把版本写回。
///
/// 某一步读不到数据就记一条日志跳过，版本照常推进——迁移不允许失败，
/// 所以这里没有「版本停在它之前、下次重来」这回事。
fn run_app_data_migrations_with_state(
    state: &AppState,
    config: &AppConfig,
) -> bool {
    let version_before = match state_service_get_data_migration_version(state) {
        Ok(version) => version,
        Err(err) => {
            runtime_log_error(format!(
                "[存储] 应用数据迁移 跳过整轮 原因=读取迁移版本失败 错误={err}"
            ));
            return false;
        }
    };
    // 消息存储先行：它没迁完，配置迁移读到的会话数据也不可信。
    if let Err(err) = require_message_store_migration_completed_for_runtime(state, "执行应用数据迁移") {
        runtime_log_warn(format!(
            "[存储] 应用数据迁移 跳过整轮 原因=消息存储迁移未完成 错误={err}"
        ));
        return false;
    }
    let mut version = version_before;
    let mut changed = false;
    loop {
        if version >= DATA_MIGRATION_CURRENT_VERSION {
            break;
        }
        let context = DataMigrationContext { state, config };
        let started = std::time::Instant::now();
        // 迁移只能从 A 到 B：起点版本精确匹配，不在表里就直接退出，不做任何猜测。
        // 版本 0（全新安装）等价于「还没走过任何一步」，从 v1_to_v2 起走。
        let step_version = if version == 0 { 1 } else { version };
        let (name, next_version, step_changed) = match step_version {
            1 => (
                "v1_to_v2",
                DATA_MIGRATION_VERSION_V2_ASSISTANT_WORKSPACE_FOR_EMPTY_SHELL_WORKSPACES,
                migrate_v1_to_v2(&context),
            ),
            2 => (
                "v2_to_v5",
                DATA_MIGRATION_VERSION_V5_DEPARTMENTS_TO_AGENT_ORGANIZATION,
                migrate_v2_to_v5(&context),
            ),
            5 => (
                "v5_to_v6",
                DATA_MIGRATION_VERSION_V6_AVATAR_PATH_RELATIVE,
                migrate_v5_to_v6(&context),
            ),
            6 => (
                "v6_to_v7",
                DATA_MIGRATION_VERSION_V7_REMOVE_HR_PERSONA,
                migrate_v6_to_v7(&context),
            ),
            7 => (
                "v7_to_v8",
                DATA_MIGRATION_VERSION_V8_DEPUTY_NOT_SYSTEM,
                migrate_v7_to_v8(&context),
            ),
            8 => (
                "v8_to_v9",
                DATA_MIGRATION_VERSION_V9_AGENTS_PER_FILE,
                migrate_v8_to_v9(&context),
            ),
            9 => (
                "v9_to_v10",
                DATA_MIGRATION_VERSION_V10_TASK_TO_TIMER,
                migrate_v9_to_v10(&context),
            ),
            10 => {
                // V11：配置从单份 TOML 改成 JSON 多文件，同一号里把存量模型 id 引用改成
                // 三段式端点 id，只占一个版本号。
                // 这一步不返回错误：读不出来就跳过，版本照常推进（见 `pai迁移规范`）。
                (
                    "v10_to_v11",
                    DATA_MIGRATION_VERSION_V11_CONFIG_IMPLICIT_MIGRATIONS,
                    migrate_v10_to_v11(&context),
                )
            }
            11 => (
                "v11_to_v12",
                DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES,
                migrate_v11_to_v12(&context),
            ),
            12 => (
                "v12_to_v13",
                DATA_MIGRATION_VERSION_V13_QQ_SCENES,
                migrate_v12_to_v13(&context),
            ),
            // 不在表里的版本＝数据异常，直接退出，不做任何猜测。
            _ => break,
        };
        version = next_version;
        // 每升一级立刻落盘；写不进去只记日志，不阻断启动。
        if let Err(err) = state_service_set_data_migration_version(state, version) {
            runtime_log_error(format!(
                "[存储] 应用数据迁移 版本写回失败 任务={name} 迁移版本={version} 错误={err}"
            ));
        }
        changed |= step_changed;
        runtime_log_info(format!(
            "[存储] 应用数据迁移 完成 任务={name} 迁移后版本={version} 数据变更={step_changed} 耗时={}",
            started.elapsed().as_millis()
        ));
    }
    changed || version_before != version
}

// ==================== 组织迁移：部门 → 人格 ====================
// V5：把「部门」承载的权责（模型 / 权限 / 提示词 / 下级）迁到人格身上，部门这一中间实体退场。
//
// 铁律：
//   - 旧结构 `AppConfig.departments` **只在本模块被读取**；迁移完成后业务代码不再感知「部门」。
//   - 本模块自带旧结构定义（`LegacyDepartment*`），不依赖业务运行态、不依赖会话；
//     只通过迁移上下文 `DataMigrationContext` 读取配置文件与人格分片的磁盘路径，**可 100% 独立工作**。
//   - 幂等：重复调用时，人格已有值不被覆盖，下级集合去重追加。
//   - 落盘前排掉无效下级边（自环、指向不存在人格、成环），保证产物可直接用于组织树遍历。
//
// 迁移规则（对应计划第四节的已确认结论）：
//   - 内置 7 部门 → 内置人格（身份映射见 `legacy_built_in_department_agent_id`）；
//     其提示词走 preset skill，本模块不生成。
//   - 自定义部门 → **溶解**进其成员人格：提示词转普通 skill，模型/权限并入人格；
//     一个人格来自多部门时，权限逐条合并、多 skill 同时常驻、模型取第一个。
//   - 层级**上提**：自定义部门的成员人格挂到其「最近的实体祖先」（内置人格或主助理根）下。
//   - 部门无所属人时，其模型与权限弃用。

/// 旧内置部门 id：仅用于迁移时把 `department_id` 映射到对应内置人格。
/// 这些字符串只在本模块内出现，业务运行态不再感知。
const ASSISTANT_DEPARTMENT_ID: &str = "assistant-department";
const DEPUTY_DEPARTMENT_ID: &str = "deputy-department";
const REVIEWER_DEPARTMENT_ID: &str = "reviewer-department";
const SADDLER_DEPARTMENT_ID: &str = "saddler-department";
const REMOTE_CUSTOMER_SERVICE_DEPARTMENT_ID: &str = "remote-customer-service-department";

/// 旧部门权限控制（仅迁移模块内使用）。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyDepartmentPermissionControl {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "legacy_department_permission_default_mode")]
    mode: String,
    #[serde(default)]
    builtin_tool_names: Vec<String>,
    #[serde(default)]
    skill_names: Vec<String>,
    #[serde(default)]
    mcp_tool_names: Vec<String>,
}

fn legacy_department_permission_default_mode() -> String {
    "blacklist".to_string()
}

fn legacy_normalize_permission_mode(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "whitelist" => "whitelist".to_string(),
        _ => "blacklist".to_string(),
    }
}

impl Default for LegacyDepartmentPermissionControl {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: legacy_department_permission_default_mode(),
            builtin_tool_names: Vec::new(),
            skill_names: Vec::new(),
            mcp_tool_names: Vec::new(),
        }
    }
}

/// 旧部门结构（仅迁移模块内使用）。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyDepartment {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    guide: String,
    #[serde(default)]
    api_config_ids: Vec<String>,
    #[serde(default)]
    api_config_id: String,
    #[serde(default)]
    model_failure_fallback_enabled: bool,
    #[serde(default)]
    agent_ids: Vec<String>,
    #[serde(default)]
    child_department_ids: Vec<String>,
    #[serde(default)]
    permission_control: LegacyDepartmentPermissionControl,
}

/// 只取 `departments` 的旧配置视图（仅迁移模块内使用）。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyDepartmentsFile {
    #[serde(default)]
    departments: Vec<LegacyDepartment>,
    /// 旧「专家模型」配置键。部门退场后该键改名为 `expertApiConfigId`，
    /// 这里读出旧值并搬到新键，避免升级后用户已选的专家模型被重置。
    #[serde(default)]
    assistant_department_api_config_id: Option<String>,
}

/// 只取旧「专家模型」键的最小视图：不解析 `departments`，避免旧部门结构不兼容时连这个键一起丢掉。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyExpertModelKeyView {
    #[serde(default)]
    assistant_department_api_config_id: Option<String>,
}

/// 把旧配置里的 `assistantDepartmentApiConfigId` 搬到新键 `expertApiConfigId`。
/// 只在旧键有值且新键为空时改写，幂等。
/// V5 与 V11 两步都用它：V5 处理部门退场时的搬迁，V11 兜住「升级到 V5 之后旧键仍在磁盘
/// 上」的用户。
///
/// 改法必须走 `toml_edit`，不能 `toml::from_str` 再 `toml::to_string` 整份重写：`toml` 的
/// Map 是 BTreeMap，那一步会删掉用户全部注释、把键按字母序重排，而迁移只该改一个键。
fn carry_legacy_expert_model_key(config_path: &PathBuf, legacy_value: &str) -> Result<bool, String> {
    let legacy_value = legacy_value.trim();
    if legacy_value.is_empty() {
        return Ok(false);
    }
    let raw = fs::read_to_string(config_path)
        .map_err(|err| format!("读取配置失败 ({}): {err}", config_path.display()))?;
    let mut document = raw
        .parse::<toml_edit::DocumentMut>()
        .map_err(|err| format!("解析配置失败 ({}): {err}", config_path.display()))?;
    let already_migrated = document
        .get("expertApiConfigId")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .is_some_and(|item| !item.is_empty());
    if already_migrated {
        return Ok(false);
    }
    document.remove("assistantDepartmentApiConfigId");
    document["expertApiConfigId"] = toml_edit::value(legacy_value);
    migration_write_bytes_atomic(config_path, document.to_string().as_bytes())
        .map_err(|err| format!("写入配置失败 ({}): {err}", config_path.display()))?;
    Ok(true)
}

/// 内置部门 → 内置人格 id。返回 `None` 表示该部门是自定义部门。
/// 注意：`assistants`/`explorer` 是显示名，其人格 id 分别是 `default-agent`/`deputy-agent`。
fn legacy_built_in_department_agent_id(department_id: &str) -> Option<&'static str> {
    match department_id.trim() {
        ASSISTANT_DEPARTMENT_ID => Some(DEFAULT_AGENT_ID),
        DEPUTY_DEPARTMENT_ID => Some(DEPUTY_AGENT_ID),
        REVIEWER_DEPARTMENT_ID => Some(REVIEWER_AGENT_ID),
        SADDLER_DEPARTMENT_ID => Some(SADDLER_AGENT_ID),
        REMOTE_CUSTOMER_SERVICE_DEPARTMENT_ID => Some(SUPPORT_AGENT_ID),
        _ => None,
    }
}

/// 一个人格在迁移中要接收的增量。
#[derive(Debug, Clone, Default)]
struct AgentOrgIncrement {
    summary: String,
    resident_skill_names: Vec<String>,
    api_config_ids: Vec<String>,
    model_failure_fallback_enabled: bool,
    permission_control: AgentPermissionControl,
}

/// 迁移计划：人格 id → 增量，以及人格 id → 下级人格 id 集合。
#[derive(Debug, Clone, Default)]
struct AgentOrgMigrationPlan {
    increments: std::collections::BTreeMap<String, AgentOrgIncrement>,
    child_agent_ids: std::collections::BTreeMap<String, Vec<String>>,
    /// 需要写出的自定义部门 skill：skill 名 → (description, 正文)
    custom_skills: std::collections::BTreeMap<String, (String, String)>,
    /// 迁移告警（如权限模式冲突导致的名单丢弃），供落盘时一次性上报。
    warnings: Vec<String>,
}

fn legacy_push_unique(target: &mut Vec<String>, value: &str) {
    let value = value.trim();
    if value.is_empty() || target.iter().any(|item| item == value) {
        return;
    }
    target.push(value.to_string());
}

/// 部门在组织树里的直接代表人格集合（人格 id）。
/// 内置部门 → 其内置人格；自定义部门 → 其成员人格；纯目录部门（无成员）→ 空。
fn legacy_department_representative_agent_ids(
    department: &LegacyDepartment,
) -> Vec<String> {
    if let Some(agent_id) = legacy_built_in_department_agent_id(&department.id) {
        return vec![agent_id.to_string()];
    }
    let mut out = Vec::<String>::new();
    for agent_id in &department.agent_ids {
        legacy_push_unique(&mut out, agent_id);
    }
    out
}

/// 一个部门的「上级锚点人格」：沿父链**按层**（BFS）上溯，取第一个「代表人格非空」的层级上的全部代表人格。
/// - 用 BFS 逐层推进：多父图下祖先距离不同，必须取最近的层，而非 DFS 先碰到的那个。
/// - 跨过纯目录部门：中间层无成员时继续上溯，使 `P(有成员) → C(空目录) → C2(有成员)` 的层级不丢边。
/// - 到顶都没有可映射祖先时，兜底为主助理根 `default-agent`。
fn legacy_ancestor_anchors_of_department(
    department_id: &str,
    departments_by_id: &std::collections::HashMap<String, &LegacyDepartment>,
) -> Vec<String> {
    let parents_of = |child_id: &str| -> Vec<String> {
        let mut out = Vec::<String>::new();
        for department in departments_by_id.values() {
            if department
                .child_department_ids
                .iter()
                .any(|item| item.trim() == child_id)
            {
                legacy_push_unique(&mut out, &department.id);
            }
        }
        out
    };

    let mut frontier = parents_of(department_id.trim());
    let mut seen = std::collections::HashSet::<String>::new();
    while !frontier.is_empty() {
        let mut next = Vec::<String>::new();
        let mut anchors = Vec::<String>::new();
        for id in frontier {
            if !seen.insert(id.clone()) {
                continue;
            }
            if let Some(parent) = departments_by_id.get(&id) {
                for agent_id in legacy_department_representative_agent_ids(parent) {
                    legacy_push_unique(&mut anchors, &agent_id);
                }
            }
            for grand_parent in parents_of(&id) {
                next.push(grand_parent);
            }
        }
        if !anchors.is_empty() {
            return anchors;
        }
        frontier = next;
    }
    vec![DEFAULT_AGENT_ID.to_string()]
}

/// 合并一个来源部门的权限到人格权限。
/// 语义：**第一个启用权限的部门的模式为准**；后续部门若模式不同，其名单整体丢弃并返回 `Some(mode)` 供调用方告警，
/// 因为人格上只有一个权限对象，白名单与黑名单无法共存，逐条并入会让「禁止」的名字变成「允许」。
fn legacy_merge_permission_control(
    current: &mut AgentPermissionControl,
    incoming: &LegacyDepartmentPermissionControl,
) -> Option<String> {
    if !incoming.enabled {
        return None;
    }
    let incoming_mode = legacy_normalize_permission_mode(&incoming.mode);
    if !current.enabled {
        current.enabled = true;
        current.mode = incoming_mode;
    } else if legacy_normalize_permission_mode(&current.mode) != incoming_mode {
        // 模式冲突：丢弃该部门的名单，交由调用方告警。
        return Some(incoming_mode);
    }
    for name in &incoming.builtin_tool_names {
        legacy_push_unique(&mut current.builtin_tool_names, name);
    }
    for name in &incoming.skill_names {
        legacy_push_unique(&mut current.skill_names, name);
    }
    for name in &incoming.mcp_tool_names {
        legacy_push_unique(&mut current.mcp_tool_names, name);
    }
    None
}

/// 自定义部门转出的 skill 名。
/// 必须与落盘目录名一致（都走 `sanitize_skill_dir_name`），否则人格引用的 skill 名找不到对应目录。
fn legacy_custom_department_skill_name(department: &LegacyDepartment) -> String {
    let raw = {
        let name = department.name.trim();
        if !name.is_empty() {
            name.to_string()
        } else {
            department.id.trim().to_string()
        }
    };
    sanitize_skill_dir_name(&raw)
}

/// 计算迁移计划（纯函数，不触碰磁盘，便于独立测试）。
fn plan_agent_org_migration(departments: &[LegacyDepartment]) -> AgentOrgMigrationPlan {
    let mut plan = AgentOrgMigrationPlan::default();
    let mut departments_by_id = std::collections::HashMap::<String, &LegacyDepartment>::new();
    for department in departments {
        let id = department.id.trim();
        if !id.is_empty() {
            departments_by_id.insert(id.to_string(), department);
        }
    }

    // 1) 部门层级 → 人格组织边。
    // 对每个「有直接代表人格」的部门 C：其代表人格的直接上级 = C 的最近可映射祖先的代表人格。
    // 纯目录部门（无成员）自己不对应人格，由子孙跨过它继续上溯，保证 P(有成员)→C(空)→C2(有成员) 不断链。
    // 内置人格之间的上下级由代码预设定义（`built_in_organization_child_edges`），这里一律跳过：
    // 原内置部门是多根，且 leader 反过来指向助理，若照搬会与预设的「根→leader」互指成环。
    for department in departments {
        let targets = legacy_department_representative_agent_ids(department);
        if targets.is_empty() {
            continue;
        }
        let anchors = legacy_ancestor_anchors_of_department(&department.id, &departments_by_id);
        for anchor in &anchors {
            for target in &targets {
                // 跳过自环：顶层内置部门（如助理部门即主助理）无需自己指向自己。
                if anchor == target {
                    continue;
                }
                // 跳过内置↔内置边：这类层级由代码预设，不由迁移推导。
                if is_built_in_organization_agent_id(anchor)
                    && is_built_in_organization_agent_id(target)
                {
                    continue;
                }
                let slot = plan.child_agent_ids.entry(anchor.clone()).or_default();
                legacy_push_unique(slot, target);
            }
        }
    }

    // 2) 自定义部门：成员人格溶解 + 权责并入。
    for department in departments {
        let department_id = department.id.trim();
        if department_id.is_empty()
            || legacy_built_in_department_agent_id(department_id).is_some()
        {
            continue;
        }
        let mut member_agent_ids = Vec::<String>::new();
        for agent_id in &department.agent_ids {
            legacy_push_unique(&mut member_agent_ids, agent_id);
        }
        if member_agent_ids.is_empty() {
            // 部门无所属人：模型与权限弃用，不产生任何人格增量。
            continue;
        }

        let skill_name = legacy_custom_department_skill_name(department);
        if !skill_name.is_empty() {
            plan.custom_skills
                .entry(skill_name.clone())
                .or_insert_with(|| (department.summary.trim().to_string(), department.guide.to_string()));
        }

        for agent_id in &member_agent_ids {
            let increment = plan.increments.entry(agent_id.clone()).or_default();
            if increment.summary.trim().is_empty() && !department.summary.trim().is_empty() {
                increment.summary = department.summary.trim().to_string();
            }
            legacy_push_unique(&mut increment.resident_skill_names, &skill_name);
            if increment.api_config_ids.is_empty() {
                let mut api_config_ids = Vec::<String>::new();
                for id in &department.api_config_ids {
                    legacy_push_unique(&mut api_config_ids, id);
                }
                if api_config_ids.is_empty() {
                    legacy_push_unique(&mut api_config_ids, &department.api_config_id);
                }
                if !api_config_ids.is_empty() {
                    increment.api_config_ids = api_config_ids;
                    increment.model_failure_fallback_enabled =
                        department.model_failure_fallback_enabled;
                }
            }
            if let Some(conflict_mode) =
                legacy_merge_permission_control(
                    &mut increment.permission_control,
                    &department.permission_control,
                )
            {
                plan.warnings.push(format!(
                    "[存储] 应用数据迁移 权限模式冲突，部门={department_id}，该部门模式={conflict_mode}，已保留先到模式与名单，丢弃该部门权限名单"
                ));
            }
        }
    }

    plan
}

/// 把计划应用到人格集合。返回是否有数据变化。
/// 幂等策略：人格已有值不覆盖，下级集合去重追加；
/// **并只追加指向现存人格的边**——指向未创建人格的边（如后续阶段才建的内置人格）在写入前就被丢弃，
/// 否则每次运行都会重复添加、再被剪枝删掉，破坏幂等。
fn apply_agent_org_migration_plan(
    agents: &mut [AgentProfile],
    plan: &AgentOrgMigrationPlan,
) -> bool {
    let valid_ids = agents
        .iter()
        .map(|agent| agent.id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect::<std::collections::HashSet<_>>();
    let mut changed = false;
    for agent in agents.iter_mut() {
        let agent_id = agent.id.trim().to_string();
        if let Some(increment) = plan.increments.get(&agent_id) {
            if agent.summary.trim().is_empty() && !increment.summary.trim().is_empty() {
                agent.summary = increment.summary.clone();
                changed = true;
            }
            for skill_name in &increment.resident_skill_names {
                if !agent.resident_skill_names.iter().any(|item| item == skill_name) {
                    agent.resident_skill_names.push(skill_name.clone());
                    changed = true;
                }
            }
            if agent.api_config_ids.is_empty() && !increment.api_config_ids.is_empty() {
                agent.api_config_ids = increment.api_config_ids.clone();
                agent.model_failure_fallback_enabled = increment.model_failure_fallback_enabled;
                changed = true;
            }
            if !agent.permission_control.enabled && increment.permission_control.enabled {
                agent.permission_control = increment.permission_control.clone();
                changed = true;
            }
        }
        if let Some(children) = plan.child_agent_ids.get(&agent_id) {
            for child in children {
                // 自环与指向不存在人格的边直接丢弃，不落盘也不计变化。
                if child.trim() == agent_id || !valid_ids.contains(child.as_str()) {
                    continue;
                }
                if !agent.child_agent_ids.iter().any(|item| item == child) {
                    agent.child_agent_ids.push(child.clone());
                    changed = true;
                }
            }
        }
    }
    if changed {
        let removed = legacy_prune_agent_child_edges(agents);
        if !removed.is_empty() {
            let edges = removed
                .iter()
                .map(|(parent, child)| format!("{parent}->{child}"))
                .collect::<Vec<_>>()
                .join(", ");
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 组织迁移剔除无效下级边 数量={} 边={}（成环）",
                removed.len(),
                edges
            ));
        }
    }
    changed
}

/// 剔除人格组织图中的无效下级边：自环、指向不存在人格的边、以及成环边。
/// 返回被剔除的边列表，供迁移日志告警。
/// 内置人格之间的上下级由代码预设且不会成环；此处主要用于兜住自定义部门迁移可能产生的悬空/成环边。
fn legacy_prune_agent_child_edges(agents: &mut [AgentProfile]) -> Vec<(String, String)> {
    let valid_ids = agents
        .iter()
        .map(|agent| agent.id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect::<std::collections::HashSet<_>>();
    let mut adjacency = agents
        .iter()
        .map(|agent| {
            let id = agent.id.trim().to_string();
            let mut children = Vec::<String>::new();
            for child in &agent.child_agent_ids {
                let child = child.trim();
                if child.is_empty() || child == id {
                    continue;
                }
                legacy_push_unique(&mut children, child);
            }
            (id, children)
        })
        .filter(|(id, _)| !id.is_empty())
        .collect::<std::collections::BTreeMap<_, _>>();

    let mut removed = Vec::<(String, String)>::new();
    let agent_ids = adjacency.keys().cloned().collect::<Vec<_>>();
    for parent_id in agent_ids {
        let children = adjacency.get(&parent_id).cloned().unwrap_or_default();
        let mut retained = Vec::<String>::new();
        for child_id in children {
            // 目标人格不存在：剔除（后续阶段负责重建内置层级）。
            if !valid_ids.contains(&child_id) {
                removed.push((parent_id.clone(), child_id));
                continue;
            }
            // 成环：从 child 沿其它边能走回 parent，则该边必须删除。
            if agent_child_path_exists(&adjacency, &child_id, &parent_id, Some((&parent_id, &child_id))) {
                removed.push((parent_id.clone(), child_id));
            } else {
                retained.push(child_id);
            }
        }
        adjacency.insert(parent_id, retained);
    }

    for agent in agents.iter_mut() {
        let id = agent.id.trim().to_string();
        let normalized = adjacency.remove(&id).unwrap_or_default();
        if agent.child_agent_ids != normalized {
            agent.child_agent_ids = normalized;
        }
    }
    removed
}

/// 在不使用 `skip_edge` 这条边的前提下，从 `start_id` 沿下级边能否走到 `target_id`。
fn agent_child_path_exists(
    adjacency: &std::collections::BTreeMap<String, Vec<String>>,
    start_id: &str,
    target_id: &str,
    skip_edge: Option<(&str, &str)>,
) -> bool {
    if start_id.is_empty() || target_id.is_empty() {
        return false;
    }
    let mut queue = std::collections::VecDeque::<String>::new();
    queue.push_back(start_id.to_string());
    let mut seen = std::collections::HashSet::<String>::new();
    while let Some(current_id) = queue.pop_front() {
        if current_id == target_id {
            return true;
        }
        if !seen.insert(current_id.clone()) {
            continue;
        }
        let Some(children) = adjacency.get(&current_id) else {
            continue;
        };
        for child_id in children {
            if let Some((skip_parent, skip_child)) = skip_edge {
                if current_id == skip_parent && child_id == skip_child {
                    continue;
                }
            }
            queue.push_back(child_id.clone());
        }
    }
    false
}

/// 写出自定义部门转出的普通 skill（工作区 `skills/<name>/SKILL.md`）。
/// 已存在则视为用户已改，不覆盖。
fn write_custom_department_skills(
    skills_root: &PathBuf,
    plan: &AgentOrgMigrationPlan,
) -> Result<usize, String> {
    if plan.custom_skills.is_empty() {
        return Ok(0);
    }
    let mut written = 0usize;
    for (name, (description, body)) in &plan.custom_skills {
        let dir_name = sanitize_skill_dir_name(name);
        if dir_name.is_empty() {
            continue;
        }
        let dir = skills_root.join(&dir_name);
        let path = dir.join("SKILL.md");
        if path.exists() {
            continue;
        }
        fs::create_dir_all(&dir)
            .map_err(|err| format!("创建自定义部门技能目录失败 ({}): {err}", dir.display()))?;
        let content = format!(
            "---\nname: {}\ndescription: {}\n---\n\n{}\n",
            legacy_yaml_inline(&dir_name),
            legacy_yaml_inline(description),
            body
        );
        fs::write(&path, content)
            .map_err(|err| format!("写入自定义部门技能失败 ({}): {err}", path.display()))?;
        written += 1;
    }
    Ok(written)
}

/// 把任意文本安全地写进 YAML frontmatter 的单行标量：换行折叠为空格，双引号转义。
/// 不转义会让含 `:` 或换行的部门名/简介破坏 frontmatter，导致 skill 解析失败。
fn legacy_yaml_inline(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.trim().chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' | '\t' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// 把 skill/目录名里不适合做路径的字符替换掉，保留中文与常规字符。
fn sanitize_skill_dir_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    out.trim().trim_matches('.').to_string()
}

/// 确保内置人格存在，并把内置层级预设并入现有的人格。
/// 现有用户的 `agents.json` 是权威来源，新增内置人格不会被 `AppData::default()` 自动补上，
/// 因此在这里补齐：只补缺失的内置人格（不覆盖 `default-agent`/`deputy-agent` 的既有数据），
/// 再把内置层级预设的边并进去（只追加、去重）。返回是否有变化。
fn ensure_built_in_organization_nodes(agents: &mut Vec<AgentProfile>) -> bool {
    let mut changed = false;
    for preset in built_in_organization_agents() {
        if !agents.iter().any(|agent| agent.id == preset.id) {
            agents.push(preset);
            changed = true;
        }
    }
    for (parent_id, child_ids) in built_in_organization_child_edges() {
        let Some(parent) = agents.iter_mut().find(|agent| agent.id == parent_id) else {
            continue;
        };
        for child_id in child_ids {
            if !parent
                .child_agent_ids
                .iter()
                .any(|item| item.as_str() == child_id)
            {
                parent.child_agent_ids.push(child_id.to_string());
                changed = true;
            }
        }
    }
    changed
}

/// 把旧键 `assistant_department_agent_id` 搬到新键 `assistant_agent_id`。
/// 只在旧键有值且新键为空时写，幂等。
fn carry_legacy_assistant_agent_key(state: &AppState) -> Result<bool, String> {
    let Some(legacy_value) = state_service_get_kv(state, "assistant_department_agent_id")? else {
        return Ok(false);
    };
    let legacy_value = legacy_value.trim().to_string();
    if legacy_value.is_empty() {
        return Ok(false);
    }
    let already_migrated = state_service_get_kv(state, "assistant_agent_id")?
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false);
    if already_migrated {
        return Ok(false);
    }
    state_service_set_kv(state, "assistant_agent_id", &legacy_value)?;
    Ok(true)
}

/// V5 迁移步骤：读取旧 `departments`，转写为人格组织。
/// 迁移入口：迁移不允许失败——任何数据问题都只记日志并当作「这一步没改动」，
/// 版本照常推进，绝不让用户每次启动都撞同一堵墙。
fn migrate_v2_to_v5(context: &DataMigrationContext<'_>) -> bool {
    match migrate_v2_to_v5_inner(context) {
        Ok(changed) => changed,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v5部门转人格 原因=这一步无法完成 错误={err}"
            ));
            false
        }
    }
}

fn migrate_v2_to_v5_inner(context: &DataMigrationContext<'_>) -> Result<bool, String> {
    let mut agents = read_agents_shard_outcome(&context.state.data_path)?;
    let mut changed = ensure_built_in_organization_nodes(&mut agents);
    if carry_legacy_assistant_agent_key(context.state)? {
        changed = true;
        runtime_log_info(
            "[存储] 应用数据迁移 主助理人格键迁移完成 任务=v5部门转人格，assistant_department_agent_id → assistant_agent_id".to_string(),
        );
    }

    let config_path = &context.state.config_path;
    let mut plan = AgentOrgMigrationPlan::default();
    let mut department_count = 0usize;
    if config_path.exists() {
        let raw = fs::read_to_string(config_path)
            .map_err(|err| format!("读取配置失败 ({}): {err}", config_path.display()))?;
        let legacy: LegacyDepartmentsFile = toml::from_str(&raw)
            .map_err(|err| format!("解析旧配置 departments 失败: {err}"))?;
        let legacy_expert_api_config_id = legacy
            .assistant_department_api_config_id
            .clone()
            .unwrap_or_default();
        department_count = legacy.departments.len();
        if !legacy.departments.is_empty() {
            plan = plan_agent_org_migration(&legacy.departments);
            changed |= apply_agent_org_migration_plan(&mut agents, &plan);
        }
        if carry_legacy_expert_model_key(config_path, &legacy_expert_api_config_id)? {
            runtime_log_info(
                "[存储] 应用数据迁移 专家模型配置键迁移完成 任务=v5部门转人格，assistantDepartmentApiConfigId → expertApiConfigId".to_string(),
            );
        }
    }

    if changed {
        write_agents_shard(&context.state.data_path, &agents)?;
    }

    // skill 必须落在配置的工作区（可能已被用户改为助理空间等），不能假定默认工作区目录。
    let workspace_root =
        configured_workspace_root_from_config(context.config, context.state);
    let skills_written = write_custom_department_skills(&workspace_root.join("skills"), &plan)?;
    for warning in &plan.warnings {
        runtime_log_warn(warning.clone());
    }
    runtime_log_info(format!(
        "[存储] 应用数据迁移 组织迁移完成 任务=v5部门转人格 部门数={} 人格增量={} 组织边={} 自定义技能写出={} 告警={}",
        department_count,
        plan.increments.len(),
        plan.child_agent_ids.len(),
        skills_written,
        plan.warnings.len()
    ));
    Ok(changed)
}

// ==================== 任务迁移：旧任务账本 → 轻量定时器 ====================
// V10：旧 Jira 式任务（`app_root/task/task_store.db` 的 `task_record`）整体退场，
// 会话定时改由 `state/state.sqlite` 的 `timers` 表承载。
//
// 铁律：
//   - 旧库不存在、打不开、没有 `task_record` 表，都只当「没有要搬的东西」，版本照常推进；
//   - 单行缺 id 或缺正文只记一条 warn 跳过，不连累同行批次；
//   - 旧文件留在原地：不删、不改名、不备份，版本推进后永不回头检测；
//   - 本模块不引用任何业务结构体（`TimerRecord` 一类），只走 raw SQLite 与自带的纯字符串视图，
//     免得业务模型演进把一条历史迁移一起拖坏；
//   - 写 timers 用 `ON CONFLICT(timer_id) DO NOTHING` 保幂等，绝不覆盖已有行。

/// 一行旧任务映射出的定时器字段：纯字符串，不引用任何业务结构体。
struct MigrationV10TimerRow {
    timer_id: String,
    conversation_id: Option<String>,
    message: String,
    dispatch_mode: &'static str,
    enabled: bool,
    run_at_utc: String,
    cron_expression: Option<String>,
    end_at_utc: Option<String>,
    last_triggered_at_utc: Option<String>,
    created_at_utc: String,
    /// 旧任务是「已启用但时间早已过去」的单次任务：搬过来时停用，不进到点集合。
    disabled_as_stale: bool,
}

/// 旧任务的时间是否已经落在过去。时间解析不出来一律按「不过期」处理：
/// 迁移不允许因为一行时间格式有毛病就丢掉它或擅自停用。
fn migration_v10_time_is_past(value: &str, now_utc_text: &str) -> bool {
    match (parse_rfc3339_time(value), parse_rfc3339_time(now_utc_text)) {
        (Some(value), Some(now)) => value <= now,
        _ => false,
    }
}

/// 迁移入口：迁移不允许失败——任何数据问题都只记日志并当作「这一步没改动」，
/// 版本照常推进，绝不让用户每次启动都撞同一堵墙。
fn migrate_v9_to_v10(context: &DataMigrationContext<'_>) -> bool {
    match migrate_v9_to_v10_for_data_path(&context.state.data_path) {
        Ok(changed) => changed,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v10旧任务转定时器 原因=这一步无法完成 错误={err}"
            ));
            false
        }
    }
}

/// 按列名取文本值：列不存在、为 NULL、类型不是文本都返回空串。
///
/// 旧 `task_record` 的列随版本增删，不能按列序写死读取，也不能对缺列直接 panic。
fn migration_v10_cell_text(
    row: &rusqlite::Row<'_>,
    column_indexes: &std::collections::HashMap<String, usize>,
    column: &str,
) -> String {
    let Some(index) = column_indexes.get(column).copied() else {
        return String::new();
    };
    match row.get_ref(index) {
        Ok(rusqlite::types::ValueRef::Text(bytes)) => {
            String::from_utf8_lossy(bytes).trim().to_string()
        }
        Ok(rusqlite::types::ValueRef::Integer(value)) => value.to_string(),
        Ok(rusqlite::types::ValueRef::Real(value)) => value.to_string(),
        _ => String::new(),
    }
}

/// 一行旧任务 → 一行定时器；搬不动就记 warn 返回 `None`。
///
/// 映射口径：正文取 `goal`，缺失回退 `title`；没有会话（或会话就是系统通知会话）＝
/// 全局定时器，只能走委托；有会话＝直接激活该会话。旧的 `active` 才算启用，
/// 但「已启用且时间早已过去」的一次性任务搬过来时停用——升级第一拍不该把陈年任务全翻出来。
fn migration_v10_map_row(
    row: &rusqlite::Row<'_>,
    column_indexes: &std::collections::HashMap<String, usize>,
    now_utc_text: &str,
) -> Option<MigrationV10TimerRow> {
    let timer_id = migration_v10_cell_text(row, column_indexes, "task_id");
    if timer_id.is_empty() {
        runtime_log_warn(
            "[存储] 应用数据迁移 跳过 任务=v10旧任务转定时器，旧行缺 task_id".to_string(),
        );
        return None;
    }
    let raw_message = migration_v10_cell_text(row, column_indexes, "goal");
    let message = if raw_message.is_empty() {
        migration_v10_cell_text(row, column_indexes, "title")
    } else {
        raw_message
    };
    if message.is_empty() {
        runtime_log_warn(format!(
            "[存储] 应用数据迁移 跳过 任务=v10旧任务转定时器，旧任务既无 goal 也无 title，taskId={timer_id}"
        ));
        return None;
    }
    let raw_conversation_id = migration_v10_cell_text(row, column_indexes, "conversation_id");
    // 空串与系统通知会话都表示「没有具体会话」：这类定时器只能在系统通知会话里起委托。
    let conversation_id = if raw_conversation_id.is_empty()
        || raw_conversation_id == SYSTEM_NOTIFICATION_CONVERSATION_ID
    {
        None
    } else {
        Some(raw_conversation_id)
    };
    let created_at_utc = {
        let stored = migration_v10_cell_text(row, column_indexes, "created_at_utc");
        if stored.is_empty() {
            now_utc_rfc3339()
        } else {
            stored
        }
    };
    let run_at_utc = {
        let stored = migration_v10_cell_text(row, column_indexes, "run_at_utc");
        if !stored.is_empty() {
            stored
        } else {
            // 旧任务允许无起始时间（手动触发的账本行）：定时器必须有起点，退到创建时间，
            // 否则这一行搬过去也永远算不出下次到点。
            created_at_utc.clone()
        }
    };
    // 迁移来的行都不算下次到点：`next_run_at_utc` 一律写 NULL，
    // 交给调度器发现它为空时补算并落库（补算按「从现在往后」，不会把历史行一起判到点）。
    let empty_to_none = |value: String| if value.is_empty() { None } else { Some(value) };
    let cron_expression = empty_to_none(migration_v10_cell_text(
        row,
        column_indexes,
        "cron_expression",
    ));
    let completed_active =
        migration_v10_cell_text(row, column_indexes, "completion_state") == "active";
    // 无 cron 的过期单次任务：启用它等于升级后立刻补发一条早该过去的事，直接停用。
    let stale_single_shot = completed_active
        && cron_expression.is_none()
        && migration_v10_time_is_past(&run_at_utc, now_utc_text);
    Some(MigrationV10TimerRow {
        timer_id,
        dispatch_mode: if conversation_id.is_some() {
            "direct"
        } else {
            "delegate"
        },
        conversation_id,
        message,
        enabled: completed_active && !stale_single_shot,
        run_at_utc,
        cron_expression,
        end_at_utc: empty_to_none(migration_v10_cell_text(row, column_indexes, "end_at_utc")),
        last_triggered_at_utc: empty_to_none(migration_v10_cell_text(
            row,
            column_indexes,
            "last_triggered_at_utc",
        )),
        created_at_utc,
        disabled_as_stale: stale_single_shot,
    })
}

fn migrate_v9_to_v10_for_data_path(data_path: &PathBuf) -> Result<bool, String> {
    let legacy_path = app_root_from_data_path(data_path)
        .join("task")
        .join("task_store.db");
    if !legacy_path.exists() {
        // 从来没有旧任务库：没有要搬的东西，这一步直接算完成。
        return Ok(false);
    }
    let legacy = rusqlite::Connection::open_with_flags(
        &legacy_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|err| format!("打开旧任务库失败（{}）：{err}", legacy_path.display()))?;
    // 表都没有：旧库是空壳（只建过连接没写过行），同样没有要搬的东西。
    let has_table = legacy
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='task_record'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .is_ok();
    if !has_table {
        return Ok(false);
    }
    let rows = {
        let mut statement = legacy
            .prepare("SELECT * FROM task_record")
            .map_err(|err| format!("准备旧任务查询失败：{err}"))?;
        let column_indexes = statement
            .column_names()
            .into_iter()
            .enumerate()
            .map(|(index, name)| (name.to_string(), index))
            .collect::<std::collections::HashMap<String, usize>>();
        let mut cursor = statement
            .query([])
            .map_err(|err| format!("查询旧任务失败：{err}"))?;
        let mut collected = Vec::new();
        let now_utc_text = now_utc_rfc3339();
        while let Some(row) = cursor
            .next()
            .map_err(|err| format!("读取旧任务行失败：{err}"))?
        {
            if let Some(mapped) = migration_v10_map_row(row, &column_indexes, &now_utc_text) {
                collected.push(mapped);
            }
        }
        collected
    };
    if rows.is_empty() {
        return Ok(false);
    }
    let conn = state_db_open(data_path)?;
    let mut written = 0usize;
    let mut skipped = 0usize;
    let mut disabled_stale = 0usize;
    for row in &rows {
        if row.disabled_as_stale {
            disabled_stale += 1;
            runtime_log_info(format!(
                "[存储] 应用数据迁移 停用 任务=v10旧任务转定时器，历史过期单次任务 timerId={} 起始时间={}",
                row.timer_id, row.run_at_utc
            ));
        }
        let result = conn.execute(
            "INSERT INTO timers(timer_id, conversation_id, message, dispatch_mode, enabled,
                                run_at_utc, cron_expression, end_at_utc, next_run_at_utc,
                                last_triggered_at_utc, created_at_utc)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, NULL, ?9, ?10)
             ON CONFLICT(timer_id) DO NOTHING",
            rusqlite::params![
                row.timer_id,
                row.conversation_id,
                row.message,
                row.dispatch_mode,
                if row.enabled { 1 } else { 0 },
                row.run_at_utc,
                row.cron_expression,
                row.end_at_utc,
                row.last_triggered_at_utc,
                row.created_at_utc,
            ],
        );
        match result {
            Ok(affected) => written += affected,
            Err(err) => {
                // 单行写不进去（脏值、约束冲突）只跳过它，不让整步迁移失败。
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v10旧任务转定时器，写入定时器失败 taskId={} 错误={err}",
                    row.timer_id
                ));
                skipped += 1;
            }
        }
    }
    runtime_log_info(format!(
        "[存储] 应用数据迁移 任务转定时器完成 任务=v10旧任务转定时器 旧任务数={} 写入定时器={} 停用过期单次={} 跳过={}",
        rows.len(),
        written,
        disabled_stale,
        skipped
    ));
    Ok(written > 0)
}

// ==================== 配置 JSON 多文件 ====================
//
// V11 同号内的第二件事：单份 TOML → `app_config.json` + `providers/<供应商id>.json` + `remote_contacts/<渠道id>.json`。
// 模型没有 id：内容里以模型名做键，所有已存的「供应商::模型id」引用就地改写成「供应商::模型名」。
//
// 三条铁律：
//   - 一次做完，不拆版本步；写在同一个函数里、失败就整轮不推进版本。
//   - 同名模型（同一供应商内模型名重复）会让键撞车，宁可中止也不丢数据，也不自动改名。
//   - 引用指向已经不存在的模型时原样留着：那是另一类问题，不该让整次迁移挂掉。

/// 旧 TOML 的模型清单 → 「供应商::模型id → 供应商::模型名」的改写表。
///
/// 模型 id 已经从结构体里删掉了，只能从原始 TOML 里取；这也正是「改写存量引用」必须
/// 读原始字节而不是读反序列化结果的原因。
/// 同一供应商内同名的多个模型条目：模型名做键之后它们必须合并成一条。
struct MigrationConfigJsonModelGroup {
    provider_id: String,
    kind: String,
    model_name: String,
    legacy_ids: Vec<String>,
}

/// 同名条目合并：保留第一条的字段（思考等级只由请求协议决定，不再取并集）。
///
/// 合并必须留痕：用户要知道自己那条模型被并了哪几条旧记录，
/// 否则「配置里本来有两个模型」这个事实会无声消失。
fn migration_config_json_merge_duplicate_models(
    config: &mut AppConfig,
    groups: &[MigrationConfigJsonModelGroup],
) {
    for provider in &mut config.api_providers {
        let mut seen = std::collections::HashSet::<String>::new();
        let mut merged: Vec<ApiModelConfig> = Vec::new();
        for model in provider.models.drain(..) {
            let name = model.model.trim().to_string();
            if !seen.insert(name) {
                continue;
            }
            merged.push(model);
        }
        provider.models = merged;
    }
    for provider in &mut config.image_providers {
        let mut seen = std::collections::HashMap::<String, usize>::new();
        let mut merged: Vec<ImageGenerationModelConfig> = Vec::new();
        for model in provider.models.drain(..) {
            let name = image_generation_model_identity(&model);
            if seen.contains_key(&name) {
                continue;
            }
            seen.insert(name, merged.len());
            merged.push(model);
        }
        provider.models = merged;
    }
    for group in groups {
        let ids = group
            .legacy_ids
            .iter()
            .map(|id| {
                if id.is_empty() {
                    "（无 id）".to_string()
                } else {
                    id.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        runtime_log_warn(format!(
            "[存储] 应用数据迁移 合并同名模型 任务=v10_to_v11 供应商={} 类型={} 模型名={} 旧id={}",
            group.provider_id, group.kind, group.model_name, ids
        ));
    }
}

fn migration_config_json_endpoint_rename_map(
    legacy: &toml::Value,
) -> (
    std::collections::HashMap<String, String>,
    Vec<MigrationConfigJsonModelGroup>,
) {
    let mut rename = std::collections::HashMap::<String, String>::new();
    let mut groups = Vec::<MigrationConfigJsonModelGroup>::new();
    for (table_key, kind) in [("apiProviders", "api"), ("imageProviders", "image")] {
        let Some(providers) = legacy.get(table_key).and_then(toml::Value::as_array) else {
            continue;
        };
        for provider in providers {
            let provider_id = provider
                .get("id")
                .and_then(toml::Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            let Some(models) = provider.get("models").and_then(toml::Value::as_array) else {
                continue;
            };
            let mut seen = std::collections::HashMap::<String, Vec<String>>::new();
            for model in models {
                let name = model
                    .get("model")
                    .and_then(toml::Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let name = if name.is_empty() {
                    // 图像生成的 ComfyUI 工作流可以没有模型名，用展示名做身份。
                    model
                        .get("name")
                        .and_then(toml::Value::as_str)
                        .unwrap_or_default()
                        .trim()
                        .to_string()
                } else {
                    name
                };
                let id = model
                    .get("id")
                    .and_then(toml::Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if name.is_empty() {
                    continue;
                }
                seen.entry(name.clone()).or_default().push(id.clone());
                if !id.is_empty() {
                    // 大模型引用是三段式（供应商::模型名::等级），图像端点没有等级、保持两段。
                    let target = if kind == "api" {
                        let effort = model
                            .get("reasoningEffort")
                            .and_then(toml::Value::as_str)
                            .map(str::trim)
                            .filter(|value| !value.is_empty())
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(default_reasoning_effort);
                        format!("{provider_id}::{name}::{effort}")
                    } else {
                        format!("{provider_id}::{name}")
                    };
                    rename.insert(format!("{provider_id}::{id}"), target);
                }
            }
            for (name, ids) in seen {
                if ids.len() > 1 {
                    groups.push(MigrationConfigJsonModelGroup {
                        provider_id: provider_id.clone(),
                        kind: kind.to_string(),
                        model_name: name,
                        legacy_ids: ids,
                    });
                }
            }
        }
    }
    (rename, groups)
}

fn migration_config_json_rename_ref(
    rename: &std::collections::HashMap<String, String>,
    value: &str,
) -> String {
    rename
        .get(value.trim())
        .cloned()
        .unwrap_or_else(|| value.to_string())
}

fn migration_config_json_rewrite_ref(
    rename: &std::collections::HashMap<String, String>,
    efforts: &MigrationV11EffortTable,
    value: &str,
) -> String {
    let renamed = migration_config_json_rename_ref(rename, value);
    // 改名之后再降级：旧 id 换成的三段式等级来自 TOML 的单数字段，未必还在合并后的等级列表里。
    migration_v11_downgrade_reasoning_ref(efforts, &renamed)
}

/// 迁移期的思考等级表：`供应商id::模型名` → 该请求协议提供的全部等级。
///
/// 思考等级只由请求协议决定，模型配置里旧存的 `reasoningEfforts` 不参与判断。
/// 只收会产生端点的模型：弃用的供应商与模型不生成端点，引用指向它们本就该由下游判「不可用」，
/// 折进来会让降级把引用改到一个实际并不存在的端点上。
type MigrationV11EffortTable = std::collections::HashMap<String, Vec<String>>;

fn migration_v11_effort_table(config: &AppConfig) -> MigrationV11EffortTable {
    let mut table = MigrationV11EffortTable::new();
    for provider in &config.api_providers {
        if provider.deprecated {
            continue;
        }
        let efforts = reasoning_efforts_for_request_format(provider.request_format);
        for model in &provider.models {
            if model.deprecated {
                continue;
            }
            table.insert(
                format!("{}::{}", provider.id.trim(), model.model.trim()),
                efforts.clone(),
            );
        }
    }
    table
}

/// 把引用里的思考等级降到该模型支持的最低档，只动第三段。
///
/// 两段式（`供应商::模型`）补上 `medium`，集合里没有时退回最低档；等级已经命中、或供应商/模型查不到时原样返回。
/// 查不到一律不动：那是「模型不存在」，属于不可用，不该由降级来编一个端点出来。
fn migration_v11_downgrade_reasoning_ref(
    efforts: &MigrationV11EffortTable,
    value: &str,
) -> String {
    let Some((provider_id, model_name, effort)) = split_api_config_id_reasoning_ref(value) else {
        return value.to_string();
    };
    let Some(available) = efforts.get(&format!("{provider_id}::{model_name}")) else {
        return value.to_string();
    };
    let target = resolve_reasoning_effort_for_reference(available, effort.as_deref());
    format!("{provider_id}::{model_name}::{target}")
}

/// 人格分片里的模型引用：`apiConfigIds` 数组与 `apiConfigId` 单值。
fn migration_config_json_rewrite_agents(
    data_path: &PathBuf,
    rename: &std::collections::HashMap<String, String>,
    efforts: &MigrationV11EffortTable,
) -> Result<usize, String> {
    let agents_dir = app_layout_agents_dir(data_path);
    let Ok(entries) = fs::read_dir(&agents_dir) else {
        return Ok(0);
    };
    let mut rewritten = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let content = fs::read_to_string(&path)
            .map_err(|err| format!("读取人格文件失败（{}）：{err}", path.display()))?;
        let mut value: Value = match serde_json::from_str(&content) {
            Ok(value) => value,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v10_to_v11改写人格模型引用 文件={} 原因=不是合法 JSON 错误={err}",
                    path.display()
                ));
                continue;
            }
        };
        let mut touched = false;
        if let Some(ids) = value.get_mut("apiConfigIds").and_then(Value::as_array_mut) {
            for id in ids.iter_mut() {
                let Some(text) = id.as_str() else { continue };
                let next = migration_config_json_rewrite_ref(rename, efforts, text);
                if next != text {
                    *id = Value::String(next);
                    touched = true;
                }
            }
        }
        if let Some(id) = value
            .get("apiConfigId")
            .and_then(Value::as_str)
            .map(str::to_string)
        {
            let next = migration_config_json_rewrite_ref(rename, efforts, &id);
            if next != id {
                value["apiConfigId"] = Value::String(next);
                touched = true;
            }
        }
        if touched {
            write_json_file_atomic_if_changed(&path, &value, "agent file")?;
            rewritten += 1;
        }
    }
    Ok(rewritten)
}

/// 会话库里存的模型引用：`conversation_metadata.metadata_json` 的首选模型、
/// 以及用量台账 `usage_trail.api_config_id`。
fn migration_config_json_rewrite_chat_db(
    data_path: &PathBuf,
    rename: &std::collections::HashMap<String, String>,
    efforts: &MigrationV11EffortTable,
) -> Result<usize, String> {
    let db_path = app_layout_chat_dir(data_path).join("chat_metadata.sqlite");
    if !db_path.exists() {
        return Ok(0);
    }
    let conn = rusqlite::Connection::open(&db_path)
        .map_err(|err| format!("打开会话元数据库失败: {err}"))?;
    let mut rewritten = 0usize;
    let rows = {
        let mut statement = conn
            .prepare("SELECT conversation_id, metadata_json FROM conversation_metadata")
            .map_err(|err| format!("准备会话元数据查询失败: {err}"))?;
        let mapped = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|err| format!("读取会话元数据失败: {err}"))?;
        mapped
            .filter_map(Result::ok)
            .collect::<Vec<(String, String)>>()
    };
    for (conversation_id, metadata_json) in rows {
        let Ok(mut value) = serde_json::from_str::<Value>(&metadata_json) else {
            continue;
        };
        let Some(current) = value.get("preferredApiConfigId").and_then(Value::as_str) else {
            continue;
        };
        let next = migration_config_json_rewrite_ref(rename, efforts, current);
        if next == current {
            continue;
        }
        value["preferredApiConfigId"] = Value::String(next);
        let body = serde_json::to_string(&value)
            .map_err(|err| format!("序列化会话元数据失败: {err}"))?;
        conn.execute(
            "UPDATE conversation_metadata SET metadata_json = ?1 WHERE conversation_id = ?2",
            rusqlite::params![body, conversation_id],
        )
        .map_err(|err| format!("改写会话元数据失败: {err}"))?;
        rewritten += 1;
    }
    let trail_ids = {
        let mut statement = conn
            .prepare("SELECT DISTINCT api_config_id FROM usage_trail")
            .map_err(|err| format!("准备用量台账查询失败: {err}"))?;
        let mapped = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|err| format!("读取用量台账失败: {err}"))?;
        mapped.filter_map(Result::ok).collect::<Vec<String>>()
    };
    for api_config_id in trail_ids {
        // 用量只按「供应商::模型名」记账，不区分思考等级：改写之后要把三段折回两段，
        // 否则同一个模型换档位就会在台账里分裂成两条。
        let next = usage_scope_api_config_id(&migration_config_json_rewrite_ref(
            rename,
            efforts,
            &api_config_id,
        ));
        if next == api_config_id {
            continue;
        }
        conn.execute(
            "UPDATE usage_trail SET api_config_id = ?1 WHERE api_config_id = ?2",
            rusqlite::params![next, api_config_id],
        )
        .map_err(|err| format!("改写用量台账失败: {err}"))?;
        rewritten += 1;
    }
    Ok(rewritten)
}

/// V11：配置从单份 TOML 改成 JSON 多文件（`app_config.json` + `providers/` + `remote_contacts/`）。
///
/// 只做一件事：把旧 TOML 按新布局写出去，顺手把存量里的模型 id 引用改成语义等价的三段式
/// 端点 id。按 `pai迁移规范`，这一档读不出来就跳过、写不进去只记日志，**不失败、不重试、
/// 不回滚、不读回校验**；旧 TOML 留在原地，不备份、不改名、不删除。
fn migrate_v10_to_v11(context: &DataMigrationContext<'_>) -> bool {
    let config_path = &context.state.config_path;
    // 输入是 TOML 时代的两个名字。整个项目只有本模块认得它们。
    let Some(legacy_toml) = find_legacy_toml_config(config_path) else {
        return false;
    };
    let raw = match fs::read_to_string(&legacy_toml) {
        Ok(raw) => raw,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v10_to_v11 原因=读取旧配置失败 文件={} 错误={err}",
                legacy_toml.display()
            ));
            return false;
        }
    };
    // 两处文本改写只在内存里做，不回写旧文件：`requestFormat = "grok"` 与旧专家模型键
    // 都已经不被 `AppConfig` 认识，不先改掉，后面的解析会连整份配置一起丢掉。
    let rewritten = migration_v11_rewrite_grok_lines(&raw);
    let rewritten = migration_v11_carry_legacy_expert_key_in_text(&rewritten);
    let legacy_value = match toml::from_str::<toml::Value>(&rewritten) {
        Ok(value) => value,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v10_to_v11 原因=解析旧配置失败 文件={} 错误={err}",
                legacy_toml.display()
            ));
            return false;
        }
    };
    let (rename, model_groups) = migration_config_json_endpoint_rename_map(&legacy_value);

    let mut migrated = match toml::from_str::<AppConfig>(&rewritten) {
        Ok(config) => config,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v10_to_v11 原因=解析旧配置为结构失败 文件={} 错误={err}",
                legacy_toml.display()
            ));
            return false;
        }
    };
    // 模型名做键之后，同一供应商内的同名条目必须并成一条（思考等级取并集，其余保留第一条）。
    migration_config_json_merge_duplicate_models(&mut migrated, &model_groups);
    // 旧 `apiConfigs` 是「一个配置 = 一个模型」的老形状，写盘时会把它清掉，
    // 所以必须在这里就摊成 `apiProviders`，否则这些供应商会随着主配置一起消失。
    migration_v11_legacy_api_configs_into_providers(&mut migrated);
    // 等级表的输入必须是「摊完之后的完整模型集合」，否则裸供应商 id 那条旧引用会被判成查不到。
    let effort_table = migration_v11_effort_table(&migrated);
    migration_config_json_rewrite_struct_refs(&mut migrated, &rename, &effort_table);

    let (provider_count, model_count) =
        match migration_v11_write_config_json_files(config_path, &migrated) {
            Ok(counts) => counts,
            Err(err) => {
                // 只有磁盘写不进去算真故障（磁盘满、没权限），迁移对它无能为力：
                // 记 error 后放手，版本照常推进。不重试、不回滚、不留任何标记。
                runtime_log_error(format!(
                    "[存储] 应用数据迁移 失败 任务=v10_to_v11 原因=写入新布局失败 错误={err}"
                ));
                return false;
            }
        };
    // 引用改写排在写盘之后：它改的是人格分片与会话库里的字符串，失败不影响已落盘的配置，
    // 记 warn 继续，不阻断这一档。
    let (agent_files_rewritten, chat_rows_rewritten) =
        match migrate_config_json_rewrite_refs(&context.state, &rename, &effort_table) {
            Ok(counts) => counts,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v10_to_v11改写存量引用 原因={err}"
                ));
                (0, 0)
            }
        };
    runtime_log_info(format!(
        "[存储] 应用数据迁移 完成 任务=v10_to_v11 供应商={provider_count} 模型={model_count} 联系人={} 改写人格引用文件={agent_files_rewritten} 改写会话与台账行={chat_rows_rewritten}",
        migrated.remote_im_channels.len()
    ));
    true
}

/// 新布局里供应商目录、联系人目录的名字，以及供应商文件的 `kind` 取值。
///
/// 这些是**新**结构的形状：迁移要把数据写成读路径认得的样子，所以必须知道它们。
const MIGRATION_V11_PROVIDERS_DIR_NAME: &str = "providers";
const MIGRATION_V11_REMOTE_CONTACTS_DIR_NAME: &str = "remote_contacts";
const MIGRATION_V11_KIND_API: &str = "api";
const MIGRATION_V11_KIND_IMAGE: &str = "image";
const MIGRATION_V11_KIND_SEARCH: &str = "search";

/// 落盘视图：磁盘只存用户设定的内容。
///
/// 业务侧同一份规则在 `config_snapshot_for_disk`；迁移不许调业务层，这里是一份冻结副本——
/// 业务以后改了写盘口径，历史迁移也按当年的规则走。
fn migration_v11_config_disk_snapshot(config: &AppConfig) -> AppConfig {
    let mut disk = config.clone();
    // MCP 真身在 workspace 的 mcp/servers 与 mcp/policies，运行时不读这一份。
    disk.mcp_servers.clear();
    // `apiConfigs` 由 `apiProviders` 每次读配置时重算。
    disk.api_configs.clear();
    for provider in &mut disk.api_providers {
        // 密钥轮换游标是进程内状态，缓存模型列表是拉取结果，都属运行态。
        provider.key_cursor = 0;
        provider.cached_model_options.clear();
    }
    disk
}

/// 供应商落盘形状：顶层加只读 `kind`，`models` 数组转成「模型名 → 模型对象」的 map。
fn migration_v11_provider_file_value<T: Serialize>(
    kind: &str,
    provider: &T,
) -> Result<Value, String> {
    let mut value =
        serde_json::to_value(provider).map_err(|err| format!("序列化供应商失败：{err}"))?;
    let Some(object) = value.as_object_mut() else {
        return Err("供应商序列化结果不是对象".to_string());
    };
    let models = object
        .remove("models")
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let mut models_map = serde_json::Map::new();
    for entry in models.as_array().cloned().unwrap_or_default() {
        let Some(mut entry_object) = entry.as_object().cloned() else {
            continue;
        };
        let model_name = entry_object
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        // 图像生成里的 ComfyUI 工作流可以没有模型名，此时用展示名做键。
        let key = if model_name.is_empty() {
            entry_object
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        } else {
            model_name
        };
        // 只把与键同值的 `model` 省掉；模型名为空时（ComfyUI 工作流）那个空值有语义，
        // 删掉之后读回会把它补成展示名，等于偷偷改了配置。
        if !key.is_empty()
            && entry_object
                .get("model")
                .and_then(Value::as_str)
                .map(|value| !value.trim().is_empty())
                .unwrap_or(false)
        {
            entry_object.remove("model");
        }
        models_map.insert(key, Value::Object(entry_object));
    }
    object.insert("kind".to_string(), Value::String(kind.to_string()));
    object.insert("models".to_string(), Value::Object(models_map));
    Ok(value)
}

/// 按新布局把整份配置写出去：主配置 + 每个供应商一个文件 + 每个联系人一个文件。
///
/// 形状必须与读路径一致（`kind` 区分三类、`models` 是「模型名 → 模型对象」），否则写出去的
/// 文件读不回来。**不读回校验、不清目录、不比对旧内容**：拆分的语义是把已知结构原样搬过去。
fn migration_v11_write_config_json_files(
    config_path: &PathBuf,
    config: &AppConfig,
) -> Result<(usize, usize), String> {
    let disk = migration_v11_config_disk_snapshot(config);
    let providers_dir = config_path.with_file_name(MIGRATION_V11_PROVIDERS_DIR_NAME);
    fs::create_dir_all(&providers_dir)
        .map_err(|err| format!("创建供应商目录失败（{}）：{err}", providers_dir.display()))?;
    let mut provider_count = 0usize;
    let mut model_count = 0usize;
    for provider in &disk.api_providers {
        let value = migration_v11_provider_file_value(MIGRATION_V11_KIND_API, provider)?;
        write_json_file_atomic_if_changed(
            &providers_dir.join(format!("{}.json", provider.id)),
            &value,
            "provider file",
        )?;
        provider_count += 1;
        model_count += provider.models.len();
    }
    for provider in &disk.image_providers {
        let value = migration_v11_provider_file_value(MIGRATION_V11_KIND_IMAGE, provider)?;
        write_json_file_atomic_if_changed(
            &providers_dir.join(format!("{}.json", provider.id)),
            &value,
            "provider file",
        )?;
        provider_count += 1;
        model_count += provider.models.len();
    }
    for engine in &disk.search_engines {
        let value = migration_v11_provider_file_value(MIGRATION_V11_KIND_SEARCH, engine)?;
        write_json_file_atomic_if_changed(
            &providers_dir.join(format!("{}.json", engine.id)),
            &value,
            "provider file",
        )?;
        provider_count += 1;
    }
    let contacts_dir = config_path.with_file_name(MIGRATION_V11_REMOTE_CONTACTS_DIR_NAME);
    fs::create_dir_all(&contacts_dir)
        .map_err(|err| format!("创建远程联系人目录失败（{}）：{err}", contacts_dir.display()))?;
    for channel in &disk.remote_im_channels {
        let value =
            serde_json::to_value(channel).map_err(|err| format!("序列化远程联系人失败：{err}"))?;
        write_json_file_atomic_if_changed(
            &contacts_dir.join(format!("{}.json", channel.id)),
            &value,
            "remote contact file",
        )?;
    }
    let mut root = serde_json::to_value(&disk).map_err(|err| format!("序列化配置失败：{err}"))?;
    if let Some(object) = root.as_object_mut() {
        // 这三个集合（外加远程联系人）已经住在各自文件里，主配置不再重复写。
        object.remove("apiProviders");
        object.remove("imageProviders");
        object.remove("searchEngines");
        object.remove("remoteImChannels");
    }
    write_json_file_atomic_if_changed(config_path, &root, "config file")?;
    Ok((provider_count, model_count))
}

/// 旧「专家模型」键 `assistantDepartmentApiConfigId` → `expertApiConfigId`，只改内存里的文本。
///
/// 只在旧键有值、且新键为空时搬；用户已经配过新键就不动。走 `toml_edit` 是为了保住注释与
/// 键序——`toml` 的 Map 是 BTreeMap，`from_str` 再 `to_string` 会删注释、按字母序重排，
/// 而迁移只该改一个键。
fn migration_v11_carry_legacy_expert_key_in_text(raw: &str) -> String {
    let view: LegacyExpertModelKeyView = match toml::from_str(raw) {
        Ok(view) => view,
        // 这里只负责「能搬就搬」，解析的问题交给后面那次解析去报。
        Err(_) => return raw.to_string(),
    };
    let legacy_value = view.assistant_department_api_config_id.unwrap_or_default();
    let legacy_value = legacy_value.trim();
    if legacy_value.is_empty() {
        return raw.to_string();
    }
    let Ok(mut document) = raw.parse::<toml_edit::DocumentMut>() else {
        return raw.to_string();
    };
    let already_migrated = document
        .get("expertApiConfigId")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .is_some_and(|item| !item.is_empty());
    if already_migrated {
        return raw.to_string();
    }
    document.remove("assistantDepartmentApiConfigId");
    document["expertApiConfigId"] = toml_edit::value(legacy_value);
    document.to_string()
}

/// 主配置里的模型引用：旧 `providerId::模型id` → `providerId::模型名::等级`。
///
/// `rename` 表从旧 TOML 算，与 JSON 是否已经落位无关，所以这一步在写新结构之前做。
///
/// 只有聊天侧四个槽位做等级降级：`imageGenerationModelId` / `imageToVideoModelId` 指向的是
/// 图像供应商的 `供应商::模型`（没有第三段），它们不是思考等级的引用，不能按聊天端点补一档。
fn migration_config_json_rewrite_struct_refs(
    config: &mut AppConfig,
    rename: &std::collections::HashMap<String, String>,
    efforts: &MigrationV11EffortTable,
) {
    config.expert_api_config_id =
        migration_config_json_rewrite_ref(rename, efforts, &config.expert_api_config_id);
    config.vision_api_config_id = config
        .vision_api_config_id
        .as_ref()
        .map(|id| migration_config_json_rewrite_ref(rename, efforts, id));
    config.tool_review_api_config_id = config
        .tool_review_api_config_id
        .as_ref()
        .map(|id| migration_config_json_rewrite_ref(rename, efforts, id));
    config.stt_api_config_id = config
        .stt_api_config_id
        .as_ref()
        .map(|id| migration_config_json_rewrite_ref(rename, efforts, id));
    config.image_generation_model_id = config
        .image_generation_model_id
        .as_ref()
        .map(|id| migration_config_json_rename_ref(rename, id));
    config.image_to_video_model_id = config
        .image_to_video_model_id
        .as_ref()
        .map(|id| migration_config_json_rename_ref(rename, id));
}

/// 旧 `apiConfigs`（一个配置 = 一个模型）摊成 `apiProviders`（一个供应商 = 多个模型）。
///
/// 业务侧的同一段逻辑在归一层；迁移不许调业务层，这里按 V11 当年的规则冻结一份。
/// 不摊的话，写盘会把 `apiConfigs` 清掉（它由 `apiProviders` 重算），这些供应商就没了。
///
/// 引用不需要另外改写：旧 `apiConfigs` 的 id 就是供应商 id，归一里的
/// `remap_legacy_api_config_id_to_endpoint` 负责把这种裸 id 落到该供应商的第一个端点上。
fn migration_v11_legacy_api_configs_into_providers(config: &mut AppConfig) {
    if config.api_configs.is_empty() {
        return;
    }
    let only_default_placeholder_providers = !config.api_providers.is_empty()
        && config
            .api_providers
            .iter()
            .all(migration_v11_is_default_placeholder_provider);
    if !config.api_providers.is_empty() && !only_default_placeholder_providers {
        return;
    }
    config.api_providers = config
        .api_configs
        .iter()
        .map(|legacy| ApiProviderConfig {
            id: legacy.id.clone(),
            short_id: None,
            name: legacy.name.clone(),
            deprecated: false,
            request_format: legacy.request_format,
            allow_concurrent_requests: legacy.allow_concurrent_requests,
            max_concurrent_requests: legacy.max_concurrent_requests,
            enable_text: legacy.enable_text,
            enable_image: legacy.enable_image,
            enable_audio: legacy.enable_audio,
            enable_video: legacy.enable_video,
            enable_tools: legacy.enable_tools,
            base_url: legacy.base_url.clone(),
            login_provider: String::new(),
            codex_auth_mode: legacy.codex_auth_mode.clone(),
            codex_local_auth_path: legacy.codex_local_auth_path.clone(),
            codex_custom_url: legacy.codex_custom_url.clone(),
            codex_custom_api_key: legacy.codex_custom_api_key.clone(),
            codex_originator: legacy.codex_originator.clone(),
            codex_residency_requirement: legacy.codex_residency_requirement.clone(),
            api_keys: legacy
                .api_key
                .trim()
                .is_empty()
                .then(Vec::new)
                .unwrap_or_else(|| vec![legacy.api_key.clone()]),
            key_cursor: 0,
            cached_model_options: legacy
                .model
                .trim()
                .is_empty()
                .then(Vec::new)
                .unwrap_or_else(|| vec![legacy.model.clone()]),
            models: vec![ApiModelConfig {
                model: legacy.model.clone(),
                short_id: legacy.short_id,
                display_name: String::new(),
                deprecated: false,
                enable_image: legacy.enable_image,
                enable_audio: false,
                enable_video: legacy.enable_video,
                enable_tools: legacy.enable_tools,
                reasoning_efforts: vec![legacy.reasoning_effort.clone()],
                temperature: legacy.temperature,
                custom_temperature_enabled: legacy.custom_temperature_enabled,
                context_window_tokens: legacy.context_window_tokens,
                max_output_tokens: legacy.max_output_tokens,
                custom_max_output_tokens_enabled: legacy.custom_max_output_tokens_enabled,
            }],
            failure_retry_count: legacy.failure_retry_count,
            client_user_agent: None,
        })
        .collect();
}

/// 识别「用户从未改动过的默认供应商占位」：占位不是真数据，旧 `apiConfigs` 才是。
///
/// 判据与业务侧当年那份一致，只认磁盘上还存在的用户设定（`keyCursor` / `cachedModelOptions`
/// 属运行态，新写出的文件里必然缺省）。
fn migration_v11_is_default_placeholder_provider(provider: &ApiProviderConfig) -> bool {
    let Some(model) = provider.models.first() else {
        return false;
    };
    provider.id == "default-provider-openai"
        && provider.name == "Default OpenAI"
        && matches!(provider.request_format, RequestFormat::OpenAI)
        && provider.enable_text
        && !provider.enable_image
        && !provider.enable_audio
        && !provider.enable_video
        && provider.enable_tools
        && provider.base_url == "https://api.openai.com/v1"
        && provider.codex_auth_mode == default_codex_auth_mode()
        && provider.codex_local_auth_path == default_codex_local_auth_path()
        && provider.api_keys.is_empty()
        && provider.key_cursor == 0
        && (provider.cached_model_options.is_empty()
            || provider.cached_model_options == vec!["gpt-4o-mini".to_string()])
        && provider.models.len() == 1
        && model.model == "gpt-4o-mini"
        && !model.enable_image
        && !model.enable_video
        && model.enable_tools
        && (model.temperature - default_api_temperature()).abs() < f64::EPSILON
        && !model.custom_temperature_enabled
        && model.context_window_tokens == default_context_window_tokens()
        && model.max_output_tokens == default_max_output_tokens()
        && !model.custom_max_output_tokens_enabled
        && provider.failure_retry_count == default_failure_retry_count()
}

/// 改写存量引用：人格分片与会话库（含用量台账）。
///
/// 对已是新形态的 id 原样返回（等级已经命中就不降级），重跑安全。
/// 用量台账那列在改写后会折回「供应商::模型」两段，等级不参与记账，所以降级对它无副作用。
fn migrate_config_json_rewrite_refs(
    state: &AppState,
    rename: &std::collections::HashMap<String, String>,
    efforts: &MigrationV11EffortTable,
) -> Result<(usize, usize), String> {
    let agent_files_rewritten =
        migration_config_json_rewrite_agents(&state.data_path, rename, efforts)?;
    let chat_rows_rewritten =
        migration_config_json_rewrite_chat_db(&state.data_path, rename, efforts)?;
    Ok((agent_files_rewritten, chat_rows_rewritten))
}

#[cfg(test)]
mod agent_org_migration_tests {
    use super::*;

    fn dept(
        id: &str,
        name: &str,
        agent_ids: &[&str],
        child_ids: &[&str],
    ) -> LegacyDepartment {
        LegacyDepartment {
            id: id.to_string(),
            name: name.to_string(),
            agent_ids: agent_ids.iter().map(|s| s.to_string()).collect(),
            child_department_ids: child_ids.iter().map(|s| s.to_string()).collect(),
            ..LegacyDepartment::default()
        }
    }

    #[test]
    fn built_in_departments_map_to_built_in_agent_nodes() {
        assert_eq!(
            legacy_built_in_department_agent_id(ASSISTANT_DEPARTMENT_ID),
            Some(DEFAULT_AGENT_ID)
        );
        assert_eq!(
            legacy_built_in_department_agent_id(DEPUTY_DEPARTMENT_ID),
            Some(DEPUTY_AGENT_ID)
        );
        assert_eq!(legacy_built_in_department_agent_id("department-1"), None);
    }

    #[test]
    fn custom_department_should_dissolve_into_member_agent() {
        let mut department = dept("department-1", "八重堂", &["yae-miko"], &[]);
        department.summary = "当需要捏人时，请委托给我。".to_string();
        department.guide = "你主理八重堂。".to_string();
        department.api_config_ids = vec!["model-x".to_string()];
        department.permission_control = LegacyDepartmentPermissionControl {
            enabled: true,
            mode: "whitelist".to_string(),
            builtin_tool_names: vec!["read".to_string()],
            skill_names: vec!["role-prompt-optimizer".to_string()],
            mcp_tool_names: vec!["akasha_read".to_string()],
        };
        let plan = plan_agent_org_migration(&[department]);

        let increment = plan.increments.get("yae-miko").expect("increment");
        assert_eq!(increment.summary, "当需要捏人时，请委托给我。");
        assert_eq!(increment.resident_skill_names, vec!["八重堂".to_string()]);
        assert_eq!(increment.api_config_ids, vec!["model-x".to_string()]);
        assert!(increment.permission_control.enabled);
        assert_eq!(increment.permission_control.mode, "whitelist");
        assert_eq!(
            increment.permission_control.skill_names,
            vec!["role-prompt-optimizer".to_string()]
        );
        assert!(plan.custom_skills.contains_key("八重堂"));
    }

    #[test]
    fn custom_department_without_member_should_drop_model_and_permission() {
        let department = dept("department-empty", "空部门", &[], &[]);
        let plan = plan_agent_org_migration(&[department]);
        assert!(plan.increments.is_empty());
        assert!(plan.child_agent_ids.is_empty());
    }

    #[test]
    fn agent_from_multiple_departments_should_merge_permissions_and_skills() {
        let mut first = dept("department-1", "甲", &["shared-agent"], &[]);
        first.api_config_ids = vec!["model-first".to_string()];
        first.permission_control = LegacyDepartmentPermissionControl {
            enabled: true,
            mode: "whitelist".to_string(),
            builtin_tool_names: vec!["read".to_string()],
            skill_names: vec!["skill-a".to_string()],
            mcp_tool_names: Vec::new(),
        };
        let mut second = dept("department-2", "乙", &["shared-agent"], &[]);
        second.api_config_ids = vec!["model-second".to_string()];
        second.permission_control = LegacyDepartmentPermissionControl {
            enabled: true,
            mode: "whitelist".to_string(),
            builtin_tool_names: vec!["write".to_string()],
            skill_names: vec!["skill-b".to_string()],
            mcp_tool_names: Vec::new(),
        };
        let plan = plan_agent_org_migration(&[first, second]);

        let increment = plan.increments.get("shared-agent").expect("increment");
        assert_eq!(increment.api_config_ids, vec!["model-first".to_string()]);
        assert_eq!(
            increment.resident_skill_names,
            vec!["甲".to_string(), "乙".to_string()]
        );
        assert_eq!(
            increment.permission_control.builtin_tool_names,
            vec!["read".to_string(), "write".to_string()]
        );
        assert_eq!(
            increment.permission_control.skill_names,
            vec!["skill-a".to_string(), "skill-b".to_string()]
        );
    }

    #[test]
    fn conflicting_permission_modes_should_keep_first_and_drop_second_with_warning() {
        // 第一个人格来自白名单部门、第二个来自黑名单部门：模式冲突，保留先到者，丢弃后者名单并告警。
        let mut first = dept("department-1", "甲", &["shared-agent"], &[]);
        first.permission_control = LegacyDepartmentPermissionControl {
            enabled: true,
            mode: "whitelist".to_string(),
            builtin_tool_names: vec!["read".to_string()],
            skill_names: vec!["skill-a".to_string()],
            mcp_tool_names: Vec::new(),
        };
        let mut second = dept("department-2", "乙", &["shared-agent"], &[]);
        second.permission_control = LegacyDepartmentPermissionControl {
            enabled: true,
            mode: "blacklist".to_string(),
            builtin_tool_names: vec!["write".to_string()],
            skill_names: vec!["skill-b".to_string()],
            mcp_tool_names: vec!["mcp-x".to_string()],
        };
        let plan = plan_agent_org_migration(&[first, second]);

        let increment = plan.increments.get("shared-agent").expect("increment");
        assert_eq!(increment.permission_control.mode, "whitelist");
        assert_eq!(
            increment.permission_control.builtin_tool_names,
            vec!["read".to_string()],
            "异模式部门的名单必须丢弃，不能反向并入"
        );
        assert_eq!(
            increment.permission_control.skill_names,
            vec!["skill-a".to_string()]
        );
        assert!(increment.permission_control.mcp_tool_names.is_empty());
        assert_eq!(plan.warnings.len(), 1, "模式冲突必须告警");
    }

    #[test]
    fn nested_custom_departments_should_hoist_to_nearest_entity_ancestor() {
        // 内置根 → 自定义父（全栈工程师）→ 自定义子（文本整理员）
        let assistant = dept(
            ASSISTANT_DEPARTMENT_ID,
            "助理部门",
            &[DEFAULT_AGENT_ID],
            &["department-parent"],
        );
        let parent = dept("department-parent", "全栈工程师", &["engineer"], &["department-child"]);
        let child = dept("department-child", "文本整理员", &["organizer"], &[]);
        let plan = plan_agent_org_migration(&[assistant, parent, child]);

        // 全栈工程师的成员挂到内置根 default-agent 下。
        let assistants_children = plan
            .child_agent_ids
            .get(DEFAULT_AGENT_ID)
            .expect("assistants children");
        assert!(assistants_children.contains(&"engineer".to_string()));

        // 文本整理员的成员挂到「最近的可映射祖先」全栈工程师下，而不是越过它直接挂根。
        let engineer_children = plan
            .child_agent_ids
            .get("engineer")
            .expect("engineer children");
        assert!(engineer_children.contains(&"organizer".to_string()));
        assert!(
            !assistants_children.contains(&"organizer".to_string()),
            "文本整理员应挂在全栈工程师下，而非直接挂根"
        );
    }

    #[test]
    fn empty_directory_department_should_not_break_child_edges() {
        // 父部门 P（有成员 p1）→ 纯目录部门 C（无成员）→ 孙部门 C2（有成员 c2）
        // C 在人格图里不对应人格，c2 应直接挂到 p1 下，不能断链也不能丢层级。
        let p = dept("dept-p", "P", &["p1"], &["dept-c"]);
        let c = dept("dept-c", "C", &[], &["dept-c2"]);
        let c2 = dept("dept-c2", "C2", &["c2"], &[]);
        let plan = plan_agent_org_migration(&[p, c, c2]);

        let p1_children = plan
            .child_agent_ids
            .get("p1")
            .expect("p1 children");
        assert!(
            p1_children.contains(&"c2".to_string()),
            "纯目录部门应被旁路，c2 挂到最近的实体祖先 p1 下"
        );
        // 纯目录部门自己不对应人格，不产生 p1 -> c 之类的空边。
        assert!(plan.child_agent_ids.get("dept-c").is_none());
    }

    #[test]
    fn prune_should_remove_missing_target_edges_and_self_loops() {
        // 顶层内置部门（主助理）不指向自己；指向尚未创建的内置人格的边应被剔除并告警。
        let assistant = dept(
            ASSISTANT_DEPARTMENT_ID,
            "助理部门",
            &[DEFAULT_AGENT_ID],
            &["reviewer-department"],
        );
        let plan = plan_agent_org_migration(&[assistant]);
        // 主助理自身不产生自环边。
        assert!(
            !plan
                .child_agent_ids
                .get(DEFAULT_AGENT_ID)
                .map(|children| children.contains(&DEFAULT_AGENT_ID.to_string()))
                .unwrap_or(false),
            "主助理根不应指向自己"
        );

        let mut agents = vec![
            test_agent(DEFAULT_AGENT_ID),
            test_agent("reviewer"),
        ];
        // 手工构造一条指向不存在人格的边 + 一条自环，验证剪枝。
        agents[0].child_agent_ids = vec![
            "reviewer".to_string(),
            "ghost".to_string(),
            DEFAULT_AGENT_ID.to_string(),
        ];
        let removed = legacy_prune_agent_child_edges(&mut agents);
        // 自环被静默丢弃，指向不存在人格的边被剔除并记录。
        assert_eq!(agents[0].child_agent_ids, vec!["reviewer".to_string()]);
        assert!(removed.iter().any(|(_, child)| child == "ghost"));
        assert!(
            !agents[0]
                .child_agent_ids
                .iter()
                .any(|child| child == DEFAULT_AGENT_ID),
            "自环必须被丢弃"
        );
    }

    #[test]
    fn migration_should_skip_built_in_to_built_in_edges() {
        // 内置↔内置边由代码预设，不由迁移推导：assistant→reviewer、reviewer 反过来锚到 assistant 都不该进计划。
        let assistant = dept(
            ASSISTANT_DEPARTMENT_ID,
            "助理部门",
            &[DEFAULT_AGENT_ID],
            &[REVIEWER_DEPARTMENT_ID],
        );
        let reviewer = dept(REVIEWER_DEPARTMENT_ID, "reviewer", &[REVIEWER_AGENT_ID], &[]);
        let plan = plan_agent_org_migration(&[assistant, reviewer]);
        assert!(
            plan.child_agent_ids.get(DEFAULT_AGENT_ID).is_none(),
            "内置→内置边不应由迁移产生"
        );
    }

    #[test]
    fn ensure_should_add_missing_built_in_nodes_and_preset_edges() {
        let mut agents = vec![test_agent(DEFAULT_AGENT_ID), test_agent(DEPUTY_AGENT_ID)];
        assert!(ensure_built_in_organization_nodes(&mut agents));
        for id in [REVIEWER_AGENT_ID, SUPPORT_AGENT_ID] {
            assert!(agents.iter().any(|agent| agent.id == id), "内置人格 {id} 应被补建");
        }
        let root = agents
            .iter()
            .find(|agent| agent.id == DEFAULT_AGENT_ID)
            .expect("root");
        for child in [DEPUTY_AGENT_ID, REVIEWER_AGENT_ID, SUPPORT_AGENT_ID] {
            assert!(
                root.child_agent_ids.iter().any(|item| item == child),
                "根应预设下级 {child}"
            );
        }
        // 幂等：再次执行不再产生变化。
        assert!(!ensure_built_in_organization_nodes(&mut agents));
    }

    fn test_agent(id: &str) -> AgentProfile {
        AgentProfile {
            id: id.to_string(),
            name: id.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn built_in_department_child_custom_department_should_hoist_member_to_built_in_node() {
        let assistant = dept(
            ASSISTANT_DEPARTMENT_ID,
            "助理部门",
            &[DEFAULT_AGENT_ID],
            &["department-yae"],
        );
        let yae = dept("department-yae", "八重堂", &["yae-miko"], &[]);
        let plan = plan_agent_org_migration(&[assistant, yae]);

        let assistants_children = plan
            .child_agent_ids
            .get(DEFAULT_AGENT_ID)
            .expect("assistants children");
        assert!(assistants_children.contains(&"yae-miko".to_string()));
    }

    #[test]
    fn apply_should_be_idempotent_and_not_overwrite_existing_values() {
        let mut department = dept("department-1", "八重堂", &["yae-miko"], &[]);
        department.summary = "部门简介".to_string();
        department.api_config_ids = vec!["model-dept".to_string()];
        let plan = plan_agent_org_migration(&[department]);

        let mut agents = vec![AgentProfile {
            id: "yae-miko".to_string(),
            name: "八重神子".to_string(),
            system_prompt: "existing".to_string(),
            summary: "人格已有简介".to_string(),
            api_config_ids: vec!["model-existing".to_string()],
            api_config_id: "model-existing".to_string(),
            ..Default::default()
        }];

        assert!(apply_agent_org_migration_plan(&mut agents, &plan));
        assert_eq!(agents[0].summary, "人格已有简介");
        assert_eq!(agents[0].api_config_ids, vec!["model-existing".to_string()]);
        // 已有值不覆盖，但缺失的常驻 skill 应补上。
        assert_eq!(agents[0].resident_skill_names, vec!["八重堂".to_string()]);

        // 再次应用：已无增量，幂等。
        assert!(!apply_agent_org_migration_plan(&mut agents, &plan));
    }

    #[test]
    fn apply_should_write_only_api_config_ids_and_not_legacy_field() {
        let mut department = dept("department-1", "八重堂", &["yae-miko"], &[]);
        department.api_config_ids = vec!["model-dept".to_string()];
        let plan = plan_agent_org_migration(&[department]);

        let mut agents = vec![AgentProfile {
            id: "yae-miko".to_string(),
            name: "八重神子".to_string(),
            system_prompt: "existing".to_string(),
            ..Default::default()
        }];

        assert!(apply_agent_org_migration_plan(&mut agents, &plan));
        assert_eq!(agents[0].api_config_ids, vec!["model-dept".to_string()]);
        assert!(
            agents[0].api_config_id.is_empty(),
            "迁移只写 apiConfigIds，不得回写已停用的旧单值字段"
        );
    }

    #[test]
    fn legacy_expert_key_view_should_ignore_unknown_departments_shape() {
        // 旧配置里 departments 的结构可能和当前迁移视图对不上；
        // 抢救旧键的最小视图必须不受其影响，否则连键一起拿不到。
        let raw = "expertApiConfigId = \"\"\n\
                   assistantDepartmentApiConfigId = \"model-x\"\n\
                   departments = [{ id = \"department-1\", extra = 1 }]\n";
        let view: LegacyExpertModelKeyView = toml::from_str(raw).expect("解析旧配置视图");
        assert_eq!(
            view.assistant_department_api_config_id.as_deref(),
            Some("model-x")
        );
    }

    #[test]
    fn carry_legacy_expert_model_key_should_move_key_and_be_idempotent() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let path = std::env::temp_dir().join(format!(
            "pai-legacy-expert-key-{}-{unique}.toml",
            std::process::id()
        ));
        fs::write(
            &path,
            "assistantDepartmentApiConfigId = \"model-x\"\nexpertApiConfigId = \"\"\n",
        )
        .expect("写入临时配置");

        assert!(carry_legacy_expert_model_key(&path, "model-x").expect("首次搬迁"));
        let raw = fs::read_to_string(&path).expect("读取临时配置");
        assert!(raw.contains("expertApiConfigId = \"model-x\""));
        assert!(!raw.contains("assistantDepartmentApiConfigId"));

        assert!(!carry_legacy_expert_model_key(&path, "model-x").expect("幂等搬迁"));
        let _ = fs::remove_file(&path);
    }

    /// 旧键搬迁只许改一个键：注释原样、键序不变、无关的值不动。
    /// 整份 `toml::to_string` 重写会删掉所有注释、把键按字母序重排（`alpha` 跑到 `hotkey` 前面）。
    #[test]
    fn carry_legacy_expert_model_key_should_keep_comments_and_key_order() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let path = std::env::temp_dir().join(format!(
            "pai-legacy-expert-key-keep-{}-{unique}.toml",
            std::process::id()
        ));
        let original = "# 顶部注释\n\
                        hotkey = \"Alt+·\"   # 行尾注释\n\
                        assistantDepartmentApiConfigId = \"model-legacy\"\n\
                        zeta = 1\n\
                        alpha = 2\n";
        fs::write(&path, original).expect("写入临时配置");

        assert!(carry_legacy_expert_model_key(&path, "model-legacy").expect("搬迁旧键"));
        let after = fs::read_to_string(&path).expect("读取临时配置");

        assert!(after.contains("# 顶部注释"), "顶部注释必须保留：\n{after}");
        assert!(after.contains("# 行尾注释"), "行尾注释必须保留：\n{after}");
        assert!(
            after.contains("expertApiConfigId = \"model-legacy\""),
            "新键必须写进去：\n{after}"
        );
        assert!(
            !after.contains("assistantDepartmentApiConfigId"),
            "旧键必须删掉：\n{after}"
        );
        assert!(after.contains("zeta = 1") && after.contains("alpha = 2"), "无关的值不许动：\n{after}");

        let hotkey_pos = after.find("hotkey").expect("hotkey 在");
        let zeta_pos = after.find("zeta").expect("zeta 在");
        let alpha_pos = after.find("alpha").expect("alpha 在");
        assert!(
            hotkey_pos < zeta_pos && zeta_pos < alpha_pos,
            "键序不许被字母序重排：\n{after}"
        );
        let _ = fs::remove_file(&path);
    }
}

// ==================== 配置隐式迁移：V11 的 TOML 文本改写 ====================
// 收进这里的两处文本改写原本散在配置读取主路径（`read_config`）上，每次读都重扫一遍，而且靠
// 「字段/键是否存在」猜历史状态。现在统一由版本推进：跑过一次就永不回头检测。
//
// 只在内存里改文本、不回写旧 TOML——旧数据是历史，迁移不删不改。

/// `requestFormat = "grok"` → `"xai"`，并在该行后面补一行 `loginProvider = "grok"`。
/// 只有真的检出旧值才改，没有就一个字节不动。

/// 逐行判定，规则与原先业务侧那份一致：行首去空白后 `requestFormat` 的值为 `grok`
/// （不区分大小写、忽略引号）时，把该行第一个 `grok` 换成 `xai`，并在该行之后补一行
/// `loginProvider = "grok"`。
///
/// 行尾必须原样保留。不能用 `lines()` + `join("\n")`：那会把整份文件的 CRLF 归一成 LF，
/// 本来只该动两行的改写，代价变成重写每一行的字节（而且真的落盘）。这里按
/// `split_inclusive('\n')` 逐行处理，未命中的行连行尾一起原样搬走。
fn migration_v11_rewrite_grok_lines(content: &str) -> String {
    let mut migrated = String::with_capacity(content.len() + 32);
    for raw_line in content.split_inclusive('\n') {
        let (body, terminator) = match raw_line.strip_suffix("\r\n") {
            Some(body) => (body, "\r\n"),
            None => match raw_line.strip_suffix('\n') {
                Some(body) => (body, "\n"),
                None => (raw_line, ""),
            },
        };
        if !migration_v11_is_legacy_grok_line(body) {
            migrated.push_str(raw_line);
            continue;
        }
        // 只换该行第一个 `grok`，缩进与行尾注释原样。
        let rewritten = body.replacen("grok", "xai", 1);
        migrated.push_str(&rewritten);
        if terminator.is_empty() {
            // 本行是文件最后一行且没有行尾：新行插在它后面，文件仍不以换行结束。
            migrated.push('\n');
            migrated.push_str("loginProvider = \"grok\"");
            continue;
        }
        migrated.push_str(terminator);
        migrated.push_str("loginProvider = \"grok\"");
        migrated.push_str(terminator);
    }
    migrated
}

/// 这一行是不是 `requestFormat = "grok"`（键名前允许缩进，值忽略引号与大小写）。
fn migration_v11_is_legacy_grok_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let (key, value) = trimmed.split_once('=').unwrap_or(("", ""));
    key.trim() == "requestFormat" && value.trim().trim_matches('"').eq_ignore_ascii_case("grok")
}

// ==================== V10：旧任务 → 定时器 ====================
#[cfg(test)]
mod task_to_timer_migration_tests {
    use super::*;

    /// 沙盒数据根：`data_path` 的父目录名必须是 config，`app_root_from_data_path`
    /// 才会抬到沙盒根，旧任务库与 state 库都落在同一棵临时目录下。
    fn sandbox_data_path(tag: &str) -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let root = std::env::temp_dir().join(format!(
            "pai-task-to-timer-{tag}-{}-{unique}",
            std::process::id()
        ));
        let config_dir = root.join("config");
        fs::create_dir_all(&config_dir).expect("创建沙盒 config 目录");
        config_dir.join("app_config.toml")
    }

    fn sandbox_root(data_path: &PathBuf) -> PathBuf {
        app_root_from_data_path(data_path)
    }

    /// 建一个旧任务库；`table_sql` 允许各用例声明不同列集合（验证缺列容错）。
    fn create_legacy_task_db(data_path: &PathBuf, table_sql: &str) -> rusqlite::Connection {
        let legacy_dir = sandbox_root(data_path).join("task");
        fs::create_dir_all(&legacy_dir).expect("创建旧任务目录");
        let conn = rusqlite::Connection::open(legacy_dir.join("task_store.db"))
            .expect("打开旧任务库");
        conn.execute_batch(table_sql).expect("建旧任务表");
        conn
    }

    const LEGACY_TABLE_SQL: &str = "CREATE TABLE task_record (
        task_id TEXT PRIMARY KEY,
        conversation_id TEXT,
        agent_id TEXT,
        target_scope TEXT NOT NULL DEFAULT 'desktop',
        order_index INTEGER NOT NULL DEFAULT 0,
        title TEXT NOT NULL,
        cause TEXT NOT NULL DEFAULT '',
        goal TEXT NOT NULL DEFAULT '',
        flow TEXT NOT NULL DEFAULT '',
        todos_json TEXT NOT NULL DEFAULT '[]',
        status_summary TEXT NOT NULL DEFAULT '',
        completion_state TEXT NOT NULL,
        completion_conclusion TEXT NOT NULL DEFAULT '',
        progress_notes_json TEXT NOT NULL DEFAULT '[]',
        stage_key TEXT NOT NULL DEFAULT '',
        stage_updated_at_utc TEXT,
        trigger_kind TEXT NOT NULL DEFAULT 'cron',
        run_at_utc TEXT,
        cron_expression TEXT,
        every_minutes INTEGER,
        end_at_utc TEXT,
        created_at_utc TEXT NOT NULL,
        updated_at_utc TEXT NOT NULL,
        last_triggered_at_utc TEXT,
        completed_at_utc TEXT
    );";

    #[allow(clippy::too_many_arguments)]
    fn insert_legacy_task(
        conn: &rusqlite::Connection,
        task_id: &str,
        conversation_id: Option<&str>,
        title: &str,
        goal: &str,
        completion_state: &str,
        run_at_utc: Option<&str>,
        cron_expression: Option<&str>,
        created_at_utc: &str,
    ) {
        conn.execute(
            "INSERT INTO task_record(task_id, conversation_id, title, goal, completion_state,
                                     run_at_utc, cron_expression, created_at_utc, updated_at_utc)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            rusqlite::params![
                task_id,
                conversation_id,
                title,
                goal,
                completion_state,
                run_at_utc,
                cron_expression,
                created_at_utc,
            ],
        )
        .expect("写入旧任务行");
    }

    fn timer_rows(data_path: &PathBuf) -> Vec<(String, Option<String>, String, String, i64, String, Option<String>)> {
        let conn = state_db_open(data_path).expect("打开 state 库");
        let mut statement = conn
            .prepare(
                "SELECT timer_id, conversation_id, message, dispatch_mode, enabled, run_at_utc,
                        cron_expression
                   FROM timers ORDER BY timer_id ASC",
            )
            .expect("准备定时器查询");
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<String>>(6)?,
                ))
            })
            .expect("查询定时器")
            .collect::<Result<Vec<_>, _>>()
            .expect("解析定时器行");
        rows
    }

    #[test]
    fn v10_should_map_legacy_task_fields_without_schema_dependency() {
        // 时间一律取远未来：「过期单次任务停用」那条规则单独有用例，这里只验字段映射。
        let data_path = sandbox_data_path("map");
        let legacy = create_legacy_task_db(&data_path, LEGACY_TABLE_SQL);
        // 有会话 → 直接激活该会话；正文取 goal。
        insert_legacy_task(
            &legacy,
            "task-a",
            Some("conversation-1"),
            "标题A",
            "写周报",
            "active",
            Some("2036-03-01T01:00:00+00:00"),
            Some("0 9 * * *"),
            "2026-02-28T00:00:00+00:00",
        );
        // 全局（没有会话）→ 只能委托；没有 run_at 退到创建时间。
        insert_legacy_task(
            &legacy,
            "task-b",
            None,
            "标题B",
            "全局巡检",
            "active",
            None,
            None,
            "2036-03-02T00:00:00+00:00",
        );
        // 系统通知会话等同全局；没有 goal 才回退 title；已完成即停用。
        insert_legacy_task(
            &legacy,
            "task-c",
            Some(SYSTEM_NOTIFICATION_CONVERSATION_ID),
            "只靠标题",
            "",
            "completed",
            Some("2036-03-03T00:00:00+00:00"),
            None,
            "2036-03-02T00:00:00+00:00",
        );
        // 坏行一：正文全空。
        insert_legacy_task(
            &legacy,
            "task-d",
            Some("conversation-1"),
            "",
            "",
            "active",
            Some("2026-03-04T00:00:00+00:00"),
            None,
            "2036-03-02T00:00:00+00:00",
        );
        // 坏行二：没有 id。
        insert_legacy_task(
            &legacy,
            "",
            Some("conversation-1"),
            "标题E",
            "无 id 的行",
            "active",
            Some("2026-03-05T00:00:00+00:00"),
            None,
            "2036-03-02T00:00:00+00:00",
        );
        drop(legacy);

        assert!(migrate_v9_to_v10_for_data_path(&data_path).expect("迁移应成功"));

        let rows = timer_rows(&data_path);
        assert_eq!(rows.len(), 3, "坏行应被跳过，只搬三行");
        assert_eq!(
            rows[0],
            (
                "task-a".to_string(),
                Some("conversation-1".to_string()),
                "写周报".to_string(),
                "direct".to_string(),
                1,
                "2036-03-01T01:00:00+00:00".to_string(),
                Some("0 9 * * *".to_string()),
            )
        );
        assert_eq!(
            rows[1],
            (
                "task-b".to_string(),
                None,
                "全局巡检".to_string(),
                "delegate".to_string(),
                1,
                "2036-03-02T00:00:00+00:00".to_string(),
                None,
            ),
            "没有会话的旧任务必须变成委托型全局定时器，且 run_at 退到创建时间"
        );
        assert_eq!(
            rows[2],
            (
                "task-c".to_string(),
                None,
                "只靠标题".to_string(),
                "delegate".to_string(),
                0,
                "2036-03-03T00:00:00+00:00".to_string(),
                None,
            )
        );
        // 迁移不写 next_run_at：交给调度器补算。
        let conn = state_db_open(&data_path).expect("打开 state 库");
        let missing_next_run: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM timers WHERE next_run_at_utc IS NULL",
                [],
                |row| row.get(0),
            )
            .expect("统计 next_run 为空的行");
        assert_eq!(missing_next_run, 3);
        drop(conn);

        let _ = fs::remove_dir_all(sandbox_root(&data_path));
    }

    #[test]
    fn v10_should_not_replay_expired_single_shot_tasks() {
        // 升级第一拍不许把历史任务全翻出来：无 cron 的过期单次任务搬过来即停用，
        // 带 cron 的过期行保留启用（补算下一次时会以当前时刻为基准取未来周期）。
        let data_path = sandbox_data_path("stale");
        let legacy = create_legacy_task_db(&data_path, LEGACY_TABLE_SQL);
        insert_legacy_task(
            &legacy,
            "task-expired-once",
            Some("conversation-1"),
            "过期单次",
            "早就该过去的提醒",
            "active",
            Some("2026-03-01T01:00:00+00:00"),
            None,
            "2026-02-28T00:00:00+00:00",
        );
        insert_legacy_task(
            &legacy,
            "task-expired-cron",
            Some("conversation-1"),
            "过期循环",
            "每天巡检",
            "active",
            Some("2026-03-01T01:00:00+00:00"),
            Some("0 9 * * *"),
            "2026-02-28T00:00:00+00:00",
        );
        insert_legacy_task(
            &legacy,
            "task-future-once",
            Some("conversation-1"),
            "未来单次",
            "明天提醒我",
            "active",
            Some("2036-03-01T01:00:00+00:00"),
            None,
            "2026-02-28T00:00:00+00:00",
        );
        drop(legacy);

        assert!(migrate_v9_to_v10_for_data_path(&data_path).expect("迁移应成功"));

        let rows = timer_rows(&data_path);
        let by_id = |id: &str| {
            rows.iter()
                .find(|row| row.0 == id)
                .unwrap_or_else(|| panic!("缺少定时器 {id}"))
        };
        assert_eq!(by_id("task-expired-once").4, 0, "过期单次任务必须停用");
        assert_eq!(by_id("task-expired-cron").4, 1, "过期 cron 任务保留启用");
        assert_eq!(by_id("task-future-once").4, 1, "未来单次任务照常启用");
        // 三条都不写 next_run_at：交给调度器按「从现在往后」补算。
        let conn = state_db_open(&data_path).expect("打开 state 库");
        let missing_next_run: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM timers WHERE next_run_at_utc IS NULL",
                [],
                |row| row.get(0),
            )
            .expect("统计 next_run 为空的行");
        assert_eq!(missing_next_run, 3);
        drop(conn);

        let _ = fs::remove_dir_all(sandbox_root(&data_path));
    }

    #[test]
    fn v10_should_tolerate_missing_legacy_columns() {
        // 老版本旧库没有 cron_expression / last_triggered_at_utc 等列：按列名读不到就取默认值，
        // 不能因为缺列把整步迁移赔进去。
        let data_path = sandbox_data_path("narrow");
        let legacy = create_legacy_task_db(
            &data_path,
            "CREATE TABLE task_record (
                task_id TEXT PRIMARY KEY,
                conversation_id TEXT,
                goal TEXT NOT NULL,
                completion_state TEXT NOT NULL,
                created_at_utc TEXT NOT NULL
            );",
        );
        legacy
            .execute(
                "INSERT INTO task_record(task_id, conversation_id, goal, completion_state, created_at_utc)
                 VALUES('task-narrow', NULL, '缺列也要能搬', 'active', '2026-03-06T00:00:00+00:00')",
                [],
            )
            .expect("写入窄表旧任务");
        drop(legacy);

        assert!(migrate_v9_to_v10_for_data_path(&data_path).expect("迁移应成功"));
        let rows = timer_rows(&data_path);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "task-narrow");
        assert_eq!(rows[0].2, "缺列也要能搬");
        assert_eq!(rows[0].3, "delegate");
        assert_eq!(rows[0].5, "2026-03-06T00:00:00+00:00");
        assert_eq!(rows[0].6, None, "缺列的 cron 必须落到 NULL");

        let _ = fs::remove_dir_all(sandbox_root(&data_path));
    }

    #[test]
    fn v10_should_skip_when_legacy_db_absent_and_be_idempotent() {
        // 从没有旧任务库：没有要搬的东西，版本照常推进。
        let data_path = sandbox_data_path("absent");
        assert!(!migrate_v9_to_v10_for_data_path(&data_path).expect("无旧库应直接完成"));
        assert!(timer_rows(&data_path).is_empty());

        // 有旧库：第一次搬完，第二次一行都不该再写（不覆盖已有定时器）。
        let legacy = create_legacy_task_db(&data_path, LEGACY_TABLE_SQL);
        insert_legacy_task(
            &legacy,
            "task-keep",
            Some("conversation-1"),
            "标题",
            "原始正文",
            "active",
            Some("2026-03-07T00:00:00+00:00"),
            None,
            "2026-03-06T00:00:00+00:00",
        );
        drop(legacy);
        assert!(migrate_v9_to_v10_for_data_path(&data_path).expect("首次迁移"));

        // 手动改掉正文，模拟用户在迁移之后编辑过这条定时器。
        let conn = state_db_open(&data_path).expect("打开 state 库");
        conn.execute(
            "UPDATE timers SET message='迁移后改过的正文' WHERE timer_id='task-keep'",
            [],
        )
        .expect("改写正文");
        drop(conn);

        assert!(!migrate_v9_to_v10_for_data_path(&data_path).expect("重跑不应有改动"));
        let rows = timer_rows(&data_path);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].2, "迁移后改过的正文", "重跑绝不能覆盖已有定时器");

        let _ = fs::remove_dir_all(sandbox_root(&data_path));
    }
}

// ==================== V12：远程联系人工作区唯一化 ====================
//
// `RemoteImContact.shell_workspaces` 是待废弃的历史字段：本步只直读一次，
// 非空就原样搬到 `boundConversationId` 对应会话的 `conversation_metadata.metadata_json`
// （`shellWorkspaces` 键），随后清空联系人旧字段；空就留空，不生成任何默认工作区。
// 空会话自动补独立空间属于路径侧职责，不在这里做。

fn migrate_v11_to_v12(context: &DataMigrationContext<'_>) -> bool {
    let data_path = &context.state.data_path;
    let llm_workspace_path = &context.state.llm_workspace_path;
    let state_db_path = app_layout_state_dir(data_path).join(STATE_DB_FILE_NAME);
    let chat_db_path = app_layout_chat_dir(data_path).join("chat_metadata.sqlite");
    if !state_db_path.exists() || !chat_db_path.exists() {
        return false;
    }
    let state_conn = match rusqlite::Connection::open(&state_db_path) {
        Ok(conn) => conn,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 原因=打开状态库失败 错误={err}"
            ));
            return false;
        }
    };
    let chat_conn = match rusqlite::Connection::open(&chat_db_path) {
        Ok(conn) => conn,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 原因=打开会话元数据库失败 错误={err}"
            ));
            return false;
        }
    };
    let contacts = {
        let mut statement = match state_conn.prepare("SELECT id, config_json FROM remote_im_contacts") {
            Ok(statement) => statement,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 原因=准备联系人查询失败 错误={err}"
                ));
                return false;
            }
        };
        let mapped = match statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) {
            Ok(rows) => rows.filter_map(Result::ok).collect::<Vec<_>>(),
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 原因=查询联系人失败 错误={err}"
                ));
                return false;
            }
        };
        mapped
    };
    let mut conversations_written = 0usize;
    let mut contacts_cleared = 0usize;
    for (contact_id, config_json) in contacts {
        let mut config = match serde_json::from_str::<Value>(&config_json) {
            Ok(value) => value,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 原因=配置JSON无效 错误={err}"
                ));
                continue;
            }
        };
        let legacy_items = config
            .get("shellWorkspaces")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if legacy_items.is_empty() {
            continue;
        }
        let bound_conversation_id = config
            .get("boundConversationId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if bound_conversation_id.is_empty() {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 原因=未绑定会话"
            ));
            continue;
        }
        let (meta_raw, conversation_kind) = match chat_conn.query_row(
            "SELECT metadata_json, conversation_kind FROM conversation_metadata WHERE conversation_id=?1",
            rusqlite::params![bound_conversation_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        ) {
            Ok(row) => row,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 会话={bound_conversation_id} 原因=读取绑定会话失败 错误={err}"
                ));
                continue;
            }
        };
        let mut meta = match serde_json::from_str::<Value>(&meta_raw) {
            Ok(value) => value,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 会话={bound_conversation_id} 原因=会话元数据JSON无效 错误={err}"
                ));
                continue;
            }
        };
        let remote_conversation = conversation_kind.trim().is_empty()
            || conversation_kind.trim() == CONVERSATION_KIND_REMOTE_IM_CONTACT;
        let mut workspaces = legacy_items
            .iter()
            .filter_map(migration_v12_workspace_from_legacy)
            .filter(|workspace| {
                !migration_v12_workspace_is_assistant_space(workspace, llm_workspace_path)
            })
            .collect::<Vec<_>>();
        for workspace in workspaces.iter_mut() {
            workspace.access =
                migration_v12_converge_access(remote_conversation, &workspace.access);
        }
        if !workspaces
            .iter()
            .any(|workspace| workspace.level == SHELL_WORKSPACE_LEVEL_MAIN)
        {
            if let Some(first) = workspaces.first_mut() {
                first.level = SHELL_WORKSPACE_LEVEL_MAIN.to_string();
            }
        }
        let had_locked_path = meta
            .get("shellWorkspacePath")
            .is_some_and(|value| !value.is_null());
        if workspaces.is_empty() {
            if !had_locked_path {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 会话={bound_conversation_id} 原因=过滤助理空间后无可迁移工作区，保留联系人旧字段"
                ));
                continue;
            }
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 会话={bound_conversation_id} 原因=过滤助理空间后无可迁移工作区，保留联系人旧字段 动作=仅清会话旧锁定根"
            ));
        } else {
            let workspaces_value = match serde_json::to_value(&workspaces) {
                Ok(value) => value,
                Err(err) => {
                    runtime_log_warn(format!(
                        "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 原因=序列化工作区失败 错误={err}"
                    ));
                    continue;
                }
            };
            meta["shellWorkspaces"] = workspaces_value;
        }
        // 旧版单值锁定根一律清掉：否则 external_turn 的锁定根兜底还会读到旧路径。
        meta["shellWorkspacePath"] = Value::Null;
        let updated = match serde_json::to_string(&meta) {
            Ok(value) => value,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 会话={bound_conversation_id} 原因=序列化会话元数据失败 错误={err}"
                ));
                continue;
            }
        };
        match chat_conn.execute(
            "UPDATE conversation_metadata SET metadata_json=?1 WHERE conversation_id=?2",
            rusqlite::params![updated, bound_conversation_id],
        ) {
            Ok(1) => conversations_written += 1,
            Ok(_) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 会话={bound_conversation_id} 原因=绑定会话不存在"
                ));
                continue;
            }
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 会话={bound_conversation_id} 原因=写回会话工作区失败 错误={err}"
                ));
                continue;
            }
        }
        if workspaces.is_empty() {
            // 只有会话清掉旧锁定根，联系人旧字段保持原样，等后续重跑或人工处理。
            continue;
        }
        config["shellWorkspaces"] = Value::Array(Vec::new());
        let updated = match serde_json::to_string(&config) {
            Ok(value) => value,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 原因=序列化联系人配置失败 错误={err}"
                ));
                continue;
            }
        };
        match state_conn.execute(
            "UPDATE remote_im_contacts SET config_json=?1 WHERE id=?2",
            rusqlite::params![updated, contact_id],
        ) {
            Ok(1) => contacts_cleared += 1,
            Ok(_) => runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 原因=清空旧字段未命中"
            )),
            Err(err) => runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=v12远程联系人工作区 联系人={contact_id} 原因=清空旧字段失败 错误={err}"
            )),
        }
    }
    if conversations_written > 0 || contacts_cleared > 0 {
        runtime_log_info(format!(
            "[存储] 应用数据迁移 工作区迁移完成 任务=v12远程联系人工作区 写入会话={conversations_written} 清空旧字段={contacts_cleared}"
        ));
    }
    conversations_written > 0 || contacts_cleared > 0
}

fn migration_v12_workspace_from_legacy(item: &Value) -> Option<ShellWorkspaceConfig> {
    let text = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let path = text("path");
    if path.is_empty() {
        return None;
    }
    let raw_level = text("level");
    // 空或未知 level 一律落 secondary：`main` 只允许旧数据显式声明，否则旧数据里多条
    // 缺 level 的条目会同时变成 main。大小写差异按执行侧同一套归一处理。
    let level = {
        let normalized = normalize_shell_workspace_level_text(&raw_level);
        if normalized.is_empty() {
            SHELL_WORKSPACE_LEVEL_SECONDARY.to_string()
        } else {
            normalized
        }
    };
    let name = {
        let name = text("name");
        if name.is_empty() {
            path.clone()
        } else {
            name
        }
    };
    let id = {
        let id = text("id");
        if id.is_empty() {
            format!("workspace-{path}")
        } else {
            id
        }
    };
    Some(ShellWorkspaceConfig {
        id,
        name,
        path,
        level,
        access: text("access"),
        built_in: item.get("builtIn").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn migration_v12_workspace_is_assistant_space(
    workspace: &ShellWorkspaceConfig,
    llm_workspace_path: &PathBuf,
) -> bool {
    if normalize_shell_workspace_level_text(&workspace.level) == SHELL_WORKSPACE_LEVEL_SYSTEM {
        return true;
    }
    migration_v12_path_is_assistant_space(&workspace.path, llm_workspace_path)
}

/// 只认助理空间本体：路径恰等于根目录。根下的隔离子目录（如 `remote-contacts/<id>`）
/// 是合法工作区，与执行侧 `terminal_workspace_is_assistant_space` 判据一致。
/// 不能只比 `PathBuf` 字面量：`llm-workspace` 不存在时 canonicalize 失败，尾部斜杠、
/// 斜杠混写、盘符大小写都会漏判。
fn migration_v12_path_is_assistant_space(
    raw_path: &str,
    llm_workspace_path: &PathBuf,
) -> bool {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let path = PathBuf::from(trimmed);
    let absolute = if path.is_absolute() {
        path
    } else {
        llm_workspace_path.join(path)
    };
    let candidate = std::fs::canonicalize(&absolute).unwrap_or(absolute);
    let root =
        std::fs::canonicalize(llm_workspace_path).unwrap_or_else(|_| llm_workspace_path.clone());
    migration_v12_path_key(&candidate.to_string_lossy()) == migration_v12_path_key(&root.to_string_lossy())
}

/// 统一分隔符、去尾部斜杠；Windows 上再小写（盘符与大小写不敏感）。
fn migration_v12_path_key(text: &str) -> String {
    let without_extended = text.strip_prefix(r"\\?\").unwrap_or(text);
    let unified = without_extended.replace('\\', "/");
    let trimmed = unified.trim_end_matches('/');
    let trimmed = if trimmed.is_empty() { "/" } else { trimmed };
    #[cfg(target_os = "windows")]
    {
        trimmed.to_ascii_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        trimmed.to_string()
    }
}

fn migration_v12_converge_access(remote_conversation: bool, raw_access: &str) -> String {
    let access = raw_access.trim();
    let converged = if remote_conversation {
        if access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS {
            SHELL_WORKSPACE_ACCESS_FULL_ACCESS
        } else {
            SHELL_WORKSPACE_ACCESS_READ_ONLY
        }
    } else if access == SHELL_WORKSPACE_ACCESS_READ_ONLY {
        SHELL_WORKSPACE_ACCESS_APPROVAL
    } else if access == SHELL_WORKSPACE_ACCESS_FULL_ACCESS {
        SHELL_WORKSPACE_ACCESS_FULL_ACCESS
    } else {
        SHELL_WORKSPACE_ACCESS_APPROVAL
    };
    converged.to_string()
}

#[cfg(test)]
mod remote_contact_workspace_migration_tests {
    use super::*;

    fn sandbox_state() -> AppState {
        crate::tests::test_chat_runtime_state()
    }

    fn init_dbs(root: &PathBuf) {
        std::fs::create_dir_all(root.join("state")).expect("创建沙盒 state 目录");
        std::fs::create_dir_all(root.join("chat")).expect("创建沙盒 chat 目录");
        let state_conn = rusqlite::Connection::open(root.join("state").join(STATE_DB_FILE_NAME))
            .expect("打开沙盒状态库");
        state_conn
            .execute_batch(
                "CREATE TABLE remote_im_contacts(id TEXT PRIMARY KEY, config_json TEXT NOT NULL);",
            )
            .expect("建沙盒联系人表");
        let chat_conn = rusqlite::Connection::open(root.join("chat").join("chat_metadata.sqlite"))
            .expect("打开沙盒会话元数据库");
        chat_conn
            .execute_batch(
                "CREATE TABLE conversation_metadata(
                    conversation_id TEXT PRIMARY KEY,
                    metadata_json TEXT NOT NULL,
                    conversation_kind TEXT NOT NULL DEFAULT ''
                );",
            )
            .expect("建沙盒会话元数据表");
    }

    fn insert_contact(root: &PathBuf, id: &str, bound: &str, workspaces: Value) {
        let config = serde_json::json!({
            "id": id,
            "boundConversationId": bound,
            "shellWorkspaces": workspaces,
        });
        let conn = rusqlite::Connection::open(root.join("state").join(STATE_DB_FILE_NAME))
            .expect("打开沙盒状态库");
        conn.execute(
            "INSERT INTO remote_im_contacts(id, config_json) VALUES(?1, ?2)",
            rusqlite::params![id, config.to_string()],
        )
        .expect("写入沙盒联系人");
    }

    fn insert_conversation(root: &PathBuf, id: &str, workspaces: Value) {
        insert_conversation_meta(
            root,
            id,
            serde_json::json!({ "id": id, "shellWorkspaces": workspaces }),
        );
    }

    fn insert_conversation_meta(root: &PathBuf, id: &str, meta: Value) {
        let conn = rusqlite::Connection::open(root.join("chat").join("chat_metadata.sqlite"))
            .expect("打开沙盒会话元数据库");
        conn.execute(
            "INSERT INTO conversation_metadata(conversation_id, metadata_json, conversation_kind)
             VALUES(?1, ?2, ?3)",
            rusqlite::params![id, meta.to_string(), CONVERSATION_KIND_REMOTE_IM_CONTACT],
        )
        .expect("写入沙盒会话元数据");
    }

    fn read_contact(root: &PathBuf, id: &str) -> Value {
        let conn = rusqlite::Connection::open(root.join("state").join(STATE_DB_FILE_NAME))
            .expect("打开沙盒状态库");
        let raw: String = conn
            .query_row(
                "SELECT config_json FROM remote_im_contacts WHERE id=?1",
                rusqlite::params![id],
                |row| row.get(0),
            )
            .expect("读取沙盒联系人");
        serde_json::from_str(&raw).expect("解析沙盒联系人")
    }

    fn read_conversation(root: &PathBuf, id: &str) -> Value {
        let conn = rusqlite::Connection::open(root.join("chat").join("chat_metadata.sqlite"))
            .expect("打开沙盒会话元数据库");
        let raw: String = conn
            .query_row(
                "SELECT metadata_json FROM conversation_metadata WHERE conversation_id=?1",
                rusqlite::params![id],
                |row| row.get(0),
            )
            .expect("读取沙盒会话元数据");
        serde_json::from_str(&raw).expect("解析沙盒会话元数据")
    }

    fn workspace_value(id: &str, path: &PathBuf, access: &str) -> Value {
        serde_json::json!({
            "id": id,
            "name": id,
            "path": path.to_string_lossy(),
            "level": SHELL_WORKSPACE_LEVEL_MAIN,
            "access": access,
            "builtIn": false,
        })
    }

    #[test]
    fn v12_should_move_non_empty_contact_workspaces_and_clear_legacy_field() {
        let state = sandbox_state();
        let root = app_root_from_data_path(&state.data_path);
        init_dbs(&root);
        let project = root.join("projects").join("a");
        insert_contact(
            &root,
            "c1",
            "conv-c1",
            serde_json::json!([
                workspace_value("ws-a", &project, SHELL_WORKSPACE_ACCESS_APPROVAL),
                workspace_value(
                    "ws-b",
                    &root.join("projects").join("b"),
                    SHELL_WORKSPACE_ACCESS_FULL_ACCESS
                ),
            ]),
        );
        insert_conversation(&root, "conv-c1", serde_json::json!([]));
        let config = AppConfig::default();
        let context = DataMigrationContext {
            state: &state,
            config: &config,
        };

        assert!(migrate_v11_to_v12(&context), "非空联系人旧字段必须迁入会话");

        let meta = read_conversation(&root, "conv-c1");
        let workspaces = meta["shellWorkspaces"]
            .as_array()
            .expect("会话工作区应为数组");
        assert_eq!(workspaces.len(), 2);
        assert_eq!(workspaces[0]["id"], "ws-a");
        assert_eq!(
            workspaces[0]["path"].as_str(),
            Some(project.to_string_lossy().as_ref())
        );
        assert_eq!(
            workspaces[0]["access"], SHELL_WORKSPACE_ACCESS_READ_ONLY,
            "远程会话的 approval 必须收敛为 read_only"
        );
        assert_eq!(workspaces[1]["id"], "ws-b");
        assert_eq!(
            workspaces[1]["access"], SHELL_WORKSPACE_ACCESS_FULL_ACCESS,
            "显式 full_access 必须原样保留"
        );
        assert!(
            read_contact(&root, "c1")["shellWorkspaces"]
                .as_array()
                .expect("联系人旧字段应为数组")
                .is_empty(),
            "迁完必须清空联系人旧字段"
        );
    }

    #[test]
    fn v12_should_leave_empty_contact_workspaces_untouched() {
        let state = sandbox_state();
        let root = app_root_from_data_path(&state.data_path);
        init_dbs(&root);
        insert_contact(&root, "c2", "conv-c2", serde_json::json!([]));
        insert_conversation(&root, "conv-c2", serde_json::json!([]));
        let config = AppConfig::default();
        let context = DataMigrationContext {
            state: &state,
            config: &config,
        };

        assert!(!migrate_v11_to_v12(&context), "空联系人工作区不应产生任何迁移");

        let meta = read_conversation(&root, "conv-c2");
        assert!(
            meta["shellWorkspaces"]
                .as_array()
                .expect("会话工作区应为数组")
                .is_empty(),
            "空就是空，迁移不得生成默认工作区"
        );
        assert!(
            !state.llm_workspace_path.join("remote-contacts").exists(),
            "迁移里不得 create_dir_all 或生成独立空间"
        );
        assert!(read_contact(&root, "c2")["shellWorkspaces"]
            .as_array()
            .expect("联系人旧字段应为数组")
            .is_empty());
    }

    #[test]
    fn v12_should_keep_contact_workspaces_when_all_filtered_as_assistant_space() {
        let state = sandbox_state();
        let root = app_root_from_data_path(&state.data_path);
        init_dbs(&root);
        let assistant_root = state.llm_workspace_path.clone();
        insert_contact(
            &root,
            "c3",
            "conv-c3",
            serde_json::json!([workspace_value(
                "ws-inside",
                &assistant_root,
                SHELL_WORKSPACE_ACCESS_APPROVAL
            )]),
        );
        let legacy_lock = root.join("legacy-lock");
        insert_conversation_meta(
            &root,
            "conv-c3",
            serde_json::json!({
                "id": "conv-c3",
                "shellWorkspaces": [],
                "shellWorkspacePath": legacy_lock.to_string_lossy(),
            }),
        );
        let config = AppConfig::default();
        let context = DataMigrationContext {
            state: &state,
            config: &config,
        };

        assert!(
            migrate_v11_to_v12(&context),
            "只清会话旧锁定根也算改动"
        );

        let kept = read_contact(&root, "c3");
        assert_eq!(
            kept["shellWorkspaces"].as_array().expect("联系人旧字段应为数组").len(),
            1,
            "过滤后为空必须原样保留联系人旧字段"
        );
        let meta = read_conversation(&root, "conv-c3");
        assert!(
            meta["shellWorkspaces"]
                .as_array()
                .expect("会话工作区应为数组")
                .is_empty(),
            "助理空间本体不得搬进会话工作区"
        );
        assert!(
            meta["shellWorkspacePath"].is_null(),
            "过滤后为空的分支也要清掉旧锁定根"
        );
    }

    #[test]
    fn v12_should_keep_workspace_under_assistant_space_subdirectory() {
        let state = sandbox_state();
        let root = app_root_from_data_path(&state.data_path);
        init_dbs(&root);
        let subdir = state.llm_workspace_path.join("remote-contacts").join("contact-a");
        insert_contact(
            &root,
            "c5",
            "conv-c5",
            serde_json::json!([workspace_value(
                "ws-sub",
                &subdir,
                SHELL_WORKSPACE_ACCESS_APPROVAL
            )]),
        );
        insert_conversation(&root, "conv-c5", serde_json::json!([]));
        let config = AppConfig::default();
        let context = DataMigrationContext {
            state: &state,
            config: &config,
        };

        assert!(
            migrate_v11_to_v12(&context),
            "助理空间子目录是合法工作区，必须迁入会话"
        );

        let meta = read_conversation(&root, "conv-c5");
        let workspaces = meta["shellWorkspaces"]
            .as_array()
            .expect("会话工作区应为数组");
        assert_eq!(workspaces.len(), 1, "子目录工作区不得被误判为本体");
        assert_eq!(workspaces[0]["id"], "ws-sub");
        assert_eq!(workspaces[0]["level"], SHELL_WORKSPACE_LEVEL_MAIN);
        assert_eq!(
            workspaces[0]["access"], SHELL_WORKSPACE_ACCESS_READ_ONLY,
            "远程会话的 approval 必须收敛为 read_only"
        );
    }

    #[test]
    fn v12_should_filter_assistant_space_body_with_path_and_level_variants() {
        let state = sandbox_state();
        let root = app_root_from_data_path(&state.data_path);
        init_dbs(&root);
        let assistant_root = state.llm_workspace_path.clone();
        let subdir = assistant_root.join("remote-contacts").join("contact-b");

        let mut body_with_separator =
            workspace_value("ws-sep", &assistant_root, SHELL_WORKSPACE_ACCESS_APPROVAL);
        body_with_separator["path"] = serde_json::json!(format!(
            "{}{}",
            assistant_root.to_string_lossy(),
            std::path::MAIN_SEPARATOR
        ));
        let mut body_with_level_case =
            workspace_value("ws-level", &root.join("projects").join("x"), SHELL_WORKSPACE_ACCESS_APPROVAL);
        body_with_level_case["level"] = serde_json::json!("System");

        let mut legacy = vec![body_with_separator, body_with_level_case];
        let verbatim_body: Option<serde_json::Value> = {
            #[cfg(target_os = "windows")]
            {
                // 助理空间根不存在时 canonicalize 失败，只能靠字符串归一识别逐字路径前缀。
                Some(serde_json::json!({
                    "id": "ws-verbatim",
                    "name": "ws-verbatim",
                    "path": format!(r"\\?\{}", assistant_root.to_string_lossy()),
                    "level": SHELL_WORKSPACE_LEVEL_MAIN,
                    "access": SHELL_WORKSPACE_ACCESS_APPROVAL,
                    "builtIn": false,
                }))
            }
            #[cfg(not(target_os = "windows"))]
            {
                None
            }
        };
        legacy.extend(verbatim_body);
        legacy.push(workspace_value("ws-sub", &subdir, SHELL_WORKSPACE_ACCESS_APPROVAL));
        std::fs::remove_dir_all(&assistant_root).expect("删除沙盒助理空间根，制造 canonicalize 失败");

        insert_contact(&root, "c6", "conv-c6", serde_json::json!(legacy));
        insert_conversation(&root, "conv-c6", serde_json::json!([]));
        let config = AppConfig::default();
        let context = DataMigrationContext {
            state: &state,
            config: &config,
        };

        assert!(migrate_v11_to_v12(&context), "只保留子目录工作区也算改动");

        let meta = read_conversation(&root, "conv-c6");
        let workspaces = meta["shellWorkspaces"]
            .as_array()
            .expect("会话工作区应为数组");
        assert_eq!(
            workspaces.len(),
            1,
            "尾部斜杠、level 大小写、逐字前缀变体都必须识别为本体后过滤"
        );
        assert_eq!(workspaces[0]["id"], "ws-sub");
    }
}

// ==================== V13：QQ 官方机器人按场景接管 ====================

/// 只取迁移需要的字段。联系人原行仍是收发、文件、会话、工作区等绑定的权威来源。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MigrationV13QqContact {
    bound_agent_id: Option<String>,
    allow_send: Option<bool>,
    allow_receive: Option<bool>,
    activation_mode: Option<QqActivationMode>,
    activation_keywords: Option<Vec<String>>,
    #[serde(default)]
    response_strategy: Value,
}

fn migration_v13_qq_contacts(
    db: &rusqlite::Connection,
    channel_id: &str,
    scenes: &mut QqSceneSettings,
) -> rusqlite::Result<()> {
    let mut statement = db.prepare(
        "SELECT id, remote_contact_type, config_json FROM remote_im_contacts
         WHERE channel_id = ?1 AND platform = 'qq_official'",
    )?;
    let rows = statement.query_map([channel_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (id, kind, raw) = match row {
            Ok(row) => row,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=V13读取QQ联系人 渠道={channel_id} 错误={err}"
                ));
                continue;
            }
        };
        let contacts = match kind.as_str() {
            "private" => &mut scenes.private.contacts,
            "group" => &mut scenes.group.contacts,
            "guild" => &mut scenes.guild.contacts,
            _ => continue,
        };
        let contact = match serde_json::from_str::<MigrationV13QqContact>(&raw) {
            Ok(contact) => contact,
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=V13解析QQ联系人 联系人={id} 错误={err}"
                ));
                continue;
            }
        };
        let agent_id = contact
            .bound_agent_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        let authorized_group = kind == "group"
            && (contact.allow_receive == Some(true) || contact.allow_send == Some(true));
        if agent_id.is_none() && !authorized_group {
            continue;
        }
        let settings = contacts.entry(id).or_default();
        if let Some(agent_id) = agent_id {
            settings.agent_id.get_or_insert_with(|| agent_id.to_string());
        }
        if authorized_group {
            // 固定旧缺省值，尤其不能让旧的「从不唤醒」因缺字段变成新默认「提及」。
            settings.activation_mode.get_or_insert(match contact.activation_mode {
                Some(QqActivationMode::Always) => QqActivationMode::Always,
                Some(QqActivationMode::Keyword) => QqActivationMode::Keyword,
                // 旧联系人尚不支持 mention，不能把旧的无效值变为有效触发。
                Some(QqActivationMode::Never | QqActivationMode::Mention) | None => QqActivationMode::Never,
            });
            settings
                .activation_keywords
                .get_or_insert_with(|| contact.activation_keywords.unwrap_or_default());
            // V12 对可读字符串仅识别 smart_judge，其余均为必答；缺失和错类型不补必答。
            let strategy = match contact.response_strategy.as_str() {
                Some(raw) if !raw.trim().eq_ignore_ascii_case("smart_judge") => {
                    QqResponseStrategy::AlwaysReply
                }
                _ => QqResponseStrategy::SmartJudge,
            };
            settings.response_strategy.get_or_insert(strategy);
        }
    }
    Ok(())
}

fn migration_v13_qq_channel(
    path: &std::path::Path,
    db: Option<&rusqlite::Connection>,
) -> Result<bool, String> {
    let bytes = fs::read(path).map_err(|err| format!("读取渠道失败：{err}"))?;
    let mut channel: Value = serde_json::from_slice(&bytes)
        .map_err(|err| format!("解析渠道失败：{err}"))?;
    if channel["platform"] != "qq_official" {
        return Ok(false);
    }
    let channel_id = channel["id"].as_str().unwrap_or_default().trim();
    if channel_id.is_empty() {
        return Err("缺少渠道 ID".to_string());
    }
    // V11 拆分或启动补号可能已序列化出默认 qqScenes；不能仅凭键存在跳过旧资料。
    let mut scenes: QqSceneSettings = match channel.get("qqScenes") {
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|err| format!("解析场景失败：{err}"))?,
        None => QqSceneSettings::default(),
    };
    if let Some(value) = channel.get("behaviorSettings") {
        let behavior: RemoteImChannelBehaviorSettings = serde_json::from_value(value.clone())
            .map_err(|err| format!("解析群行为失败：{err}"))?;
        if scenes.group.behavior == RemoteImChannelBehaviorSettings::default() {
            if scenes.group.response_guidance.is_empty() {
                scenes.group.response_guidance.clone_from(&behavior.response_guidance);
            }
            scenes.group.behavior = behavior;
        }
    }
    // 联系人不可读时保留原渠道文件，避免用不完整的场景覆盖旧配置。
    let db = db.ok_or("联系人库不可用，保留原 QQ 渠道文件")?;
    migration_v13_qq_contacts(db, channel_id, &mut scenes)
        .map_err(|err| format!("查询 QQ 联系人失败：{err}"))?;
    channel["qqScenes"] = serde_json::to_value(scenes).map_err(|err| err.to_string())?;
    if let Some(fields) = channel.as_object_mut() {
        fields.remove("behaviorSettings");
    }
    let body = serde_json::to_vec_pretty(&channel).map_err(|err| err.to_string())?;
    let temp = path.with_extension("json.v13.tmp");
    fs::write(&temp, body).map_err(|err| format!("写入临时渠道文件失败：{err}"))?;
    fs::rename(temp, path).map_err(|err| format!("替换渠道文件失败：{err}"))?;
    Ok(true)
}

fn migrate_v12_to_v13(context: &DataMigrationContext<'_>) -> bool {
    let dir = context.state.config_path.with_file_name("remote_contacts");
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return false,
        Err(err) => {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=V13读取渠道目录 错误={err}"
            ));
            return false;
        }
    };
    let db_path = app_layout_state_dir(&context.state.data_path).join("state.sqlite");
    let db = rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|err| {
            runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=V13读取QQ联系人库 错误={err}"
            ));
        })
        .ok();
    let mut changed = false;
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 应用数据迁移 跳过 任务=V13读取渠道目录项 错误={err}"
                ));
                continue;
            }
        };
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        match migration_v13_qq_channel(&path, db.as_ref()) {
            Ok(written) => changed |= written,
            Err(err) => runtime_log_warn(format!(
                "[存储] 应用数据迁移 跳过 任务=V13拆分QQ场景 文件={} 错误={err}",
                path.display()
            )),
        }
    }
    changed
}

#[cfg(test)]
mod qq_scenes_migration_tests {
    use super::*;

    fn sandbox() -> AppState {
        let state = crate::tests::test_chat_runtime_state();
        state_service_set_message_store_migration_version(&state, MESSAGE_STORE_MIGRATION_CURRENT_VERSION)
            .expect("标记消息库就绪");
        state_service_set_data_migration_version(&state, DATA_MIGRATION_VERSION_V12_REMOTE_CONTACT_WORKSPACES)
            .expect("设置合成数据为 V12");
        write_config(&state.config_path, &AppConfig::default()).expect("写沙盒主配置");
        state
    }

    #[test]
    fn qq_scenes_unreadable_contacts_preserve_original_channel() {
        let state = sandbox();
        let path = state.config_path.with_file_name("remote_contacts").join("robot.json");
        let raw = r#"{"id":"robot","platform":"qq_official","behaviorSettings":{"responseGuidance":"旧配置"}}"#;
        fs::write(&path, raw).expect("写入合成渠道");
        let missing_table = rusqlite::Connection::open_in_memory().expect("空库");
        for db in [None, Some(&missing_table)] {
            assert!(migration_v13_qq_channel(&path, db).is_err());
            assert_eq!(fs::read_to_string(&path).expect("原文件"), raw);
        }
    }

    #[test]
    fn qq_scenes_migrate_bound_agents_and_authorized_group_rules_once() {
        let state = sandbox();
        let dir = state.config_path.with_file_name("remote_contacts");
        let path = dir.join("robot.json");
        let old_channel = serde_json::json!({
            "id": "robot", "platform": "qq_official", "name": "机器人", "shortId": 5,
            "behaviorSettings": {"responseGuidance": "只在群里", "patienceSeconds": 123,
                "groupReplyPacing": {"secretaryInspectionSeconds": 321}},
            "extension": "不动其他渠道字段"
        });
        fs::write(&path, old_channel.to_string()).expect("种入 QQ 渠道");
        let other = r#"{"id":"x","platform":"onebot_v11","name":"其他","behaviorSettings":{}}"#;
        fs::write(dir.join("x.json"), other).expect("种入非 QQ 渠道");
        let db = state_db_open(&state.data_path).expect("打开沙盒状态库");
        let insert = |id: &str, channel_id: &str, kind: &str, raw: &str| {
            db.execute(
                "INSERT INTO remote_im_contacts
                 (id, channel_id, platform, remote_contact_type, remote_contact_id, config_json)
                 VALUES (?1, ?2, 'qq_official', ?3, ?4, ?5)",
                rusqlite::params![id, channel_id, kind, format!("remote-{id}"), raw],
            )
            .expect("写入合成联系人");
        };
        let group = serde_json::json!({
            "allowReceive": true, "allowSend": true, "allowSendFiles": false,
            "boundAgentId": "group-agent", "boundConversationId": "conv", "groupId": "list",
            "activationMode": "keyword", "activationKeywords": ["答疑"], "responseStrategy": "always_reply"
        }).to_string();
        insert("g", "robot", "group", &group);
        insert("p", "robot", "private", r#"{"boundAgentId":"p-agent","activationMode":"always"}"#);
        insert("c", "robot", "guild", r#"{"boundAgentId":"c-agent","allowReceive":true,"allowSend":true}"#);
        insert("off", "robot", "group", r#"{"boundAgentId":" ","activationMode":"always"}"#);
        insert("partial", "robot", "group", r#"{"allowReceive":true}"#);
        insert(
            "dirty",
            "robot",
            "group",
            r#"{"allowSend":true,"boundAgentId":"dirty-agent","activationMode":"invalid","responseStrategy":42}"#,
        );
        insert(
            "legacy-text",
            "robot",
            "group",
            r#"{"allowReceive":true,"allowSend":true,"activationMode":"always","responseStrategy":"garbage"}"#,
        );
        insert("other", "second", "group", &group);
        insert("unknown", "robot", "channel", &group);
        insert("bad", "robot", "group", "{");

        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));
        assert_eq!(state_service_get_data_migration_version(&state).expect("版本"), DATA_MIGRATION_CURRENT_VERSION);
        let migrated = read_json_file_value(&path).expect("读取迁移结果");
        assert!(migrated.get("behaviorSettings").is_none());
        assert_eq!(migrated["extension"], old_channel["extension"]);
        let config = read_config(&state.config_path).expect("重载配置");
        let bot = config.remote_im_channels.iter().find(|ch| ch.id == "robot").expect("QQ 渠道");
        assert_eq!(bot.short_id, Some(5));
        let scenes = &bot.qq_scenes;
        assert_eq!(scenes.private.contacts.len(), 1);
        assert_eq!(scenes.private.contacts["p"], QqContactOverride {
            agent_id: Some("p-agent".to_string()), ..Default::default()
        });
        assert_eq!(scenes.guild.contacts.len(), 1);
        assert_eq!(scenes.guild.contacts["c"], QqContactOverride {
            agent_id: Some("c-agent".to_string()), ..Default::default()
        }, "频道绑定不代表已选择板块或允许管理");
        assert!(scenes.private.response_guidance.is_empty());
        assert!(scenes.guild.response_guidance.is_empty());
        assert_eq!(scenes.group.response_guidance, "只在群里");
        assert_eq!(scenes.group.behavior.patience_seconds, 123);
        assert_eq!(scenes.group.behavior.group_reply_pacing.secretary_inspection_seconds, 321);
        assert_eq!(scenes.group.contacts.len(), 4);
        let legacy_text = &scenes.group.contacts["legacy-text"];
        assert_eq!(legacy_text.activation_mode, Some(QqActivationMode::Always));
        assert_eq!(legacy_text.response_strategy, Some(QqResponseStrategy::AlwaysReply));
        assert_eq!(scenes.group.contacts["g"], QqContactOverride {
            agent_id: Some("group-agent".to_string()),
            activation_mode: Some(QqActivationMode::Keyword),
            activation_keywords: Some(vec!["答疑".to_string()]),
            response_strategy: Some(QqResponseStrategy::AlwaysReply),
            ..Default::default()
        });
        assert_eq!(scenes.group.contacts["partial"].activation_mode, Some(QqActivationMode::Never));
        let dirty = &scenes.group.contacts["dirty"];
        assert_eq!(dirty.agent_id.as_deref(), Some("dirty-agent"));
        assert_eq!(dirty.activation_mode, Some(QqActivationMode::Never));
        assert_eq!(dirty.response_strategy, Some(QqResponseStrategy::SmartJudge));
        let preserved: String = db.query_row(
            "SELECT config_json FROM remote_im_contacts WHERE id='g'", [], |row| row.get(0),
        ).expect("回读原联系人");
        assert_eq!(preserved, group, "旧授权、人格、会话与分组不变");
        assert_eq!(fs::read_to_string(dir.join("x.json")).expect("其他平台"), other);

        insert("late", "robot", "group", &group);
        assert!(!run_app_data_migrations_with_state(&state, &config));
        assert_eq!(read_json_file_value(&path).expect("再读"), migrated, "之后自动绑定不再生成覆盖");
    }

    #[test]
    fn qq_scenes_migrate_after_short_id_write_and_skip_corrupt_channel() {
        let state = sandbox();
        let dir = state.config_path.with_file_name("remote_contacts");
        let path = dir.join("bot.json");
        fs::write(&path, r#"{"id":"bot","platform":"qq_official","name":"合成渠道","behaviorSettings":{"muteKeywords":["请安静"]}}"#).expect("旧渠道");
        backfill_app_config_short_ids(&state).expect("模拟启动在迁移前补短号");
        let before = read_json_file_value(&path).expect("读取已补号的渠道");
        assert!(before["shortId"].is_number());
        assert!(before["qqScenes"].is_object());
        let bad_path = dir.join("broken.json");
        fs::write(&bad_path, "{broken").expect("写坏渠道");
        assert!(run_app_data_migrations_with_state(&state, &AppConfig::default()));
        assert_eq!(state_service_get_data_migration_version(&state).expect("版本"), DATA_MIGRATION_CURRENT_VERSION);
        assert_eq!(fs::read_to_string(bad_path).expect("坏渠道"), "{broken");
        let saved = read_json_file_value(&path).expect("读回补号渠道");
        assert_eq!(saved["qqScenes"]["group"]["behavior"]["muteKeywords"], serde_json::json!(["请安静"]));
        assert_eq!(saved["shortId"], before["shortId"]);
    }
}
