// 预置技能曾随应用释放到用户工作区 `skills/<目录>/SKILL.md`；停写盘后这份副本只剩历史残留。
// 本迁移按版本一次性删除名单内的目录：版本推进后永不回头检测，每种副本最多清一次。

use super::*;

/// 迁移版本键。与 `data_migration_version` 分开：这一件事只约束预置技能副本清理。
const SKILL_PRESET_CLEANUP_VERSION_KEY: &str = "skill_preset_cleanup_migration_version";

/// v1：删除历史上被写出的预置技能副本。
const SKILL_PRESET_CLEANUP_VERSION_V1_REMOVE_LEGACY_COPIES: u32 = 1;

/// v2：删除 v1 之后从预置名单中移除的内置技能副本。
const SKILL_PRESET_CLEANUP_VERSION_V2_REMOVE_REMOVED_PRESETS: u32 = 2;

const SKILL_PRESET_CLEANUP_CURRENT_VERSION: u32 =
    SKILL_PRESET_CLEANUP_VERSION_V2_REMOVE_REMOVED_PRESETS;

/// 历史上随应用释放过的全部预置技能目录名（`git log --all` 枚举 `resources/preset-skills/*`）。
///
/// 固定写死，不从 `presets.rs` 推导：当前清单只剩 10 个，推导会漏掉其余 14 个历史目录。
/// 名单内的目录一律删除，不与正文比对——用户自建的同名目录一并删除是明确接受的代价；
/// 名单之外的目录一个都不碰。
const LEGACY_PRESET_SKILL_DIR_NAMES: [&str; 24] = [
    "agent-office",
    "agents-md-setup",
    "assistant-interaction-guide",
    "assistant-space-guide",
    "browser-automation",
    "code-review",
    "device-control",
    "hr",
    "leader",
    "mcp-setup",
    "memory-generation",
    "news-analyst",
    "p-ai-config-guide",
    "pai-guide",
    "persona-craft",
    "private-organization-guide",
    "reviewer",
    "saddler",
    "self-learning",
    "skill-setup",
    "support",
    "task-guide",
    "user-browser",
    "workspace-guide",
];

/// v2 清理名单：在 v1 已经执行过之后才从预置名单中移除的技能目录。
///
/// `news-analyst` 同时保留在 v1 历史名单里，是为了不改写 v1 的历史口径；
/// 但已推进到 v1 的用户不会回头跑 v1，所以这里必须单独再清一次。
const REMOVED_AFTER_V1_PRESET_SKILL_DIR_NAMES: [&str; 1] = ["news-analyst"];

/// 入口：按版本逐级推进，每升一级立刻落盘。
///
/// 步内不返回错误：工作区根解析不到就跳过清理、版本照常推进，不回退、不重试。
/// 版本已到当前值时循环一次都不进，因此第二次启动不会产生任何清理动作或日志。
pub(crate) fn run_skill_preset_cleanup_migrations(state: &AppState) {
    let mut version = match state_service_get_kv(state, SKILL_PRESET_CLEANUP_VERSION_KEY) {
        Ok(Some(raw)) => raw.trim().parse::<u32>().unwrap_or(0),
        Ok(None) => 0,
        Err(err) => {
            runtime_log_error(format!(
                "[工具] 技能预置清理 跳过整轮 原因=读取迁移版本失败 错误={err}"
            ));
            return;
        }
    };
    loop {
        if version >= SKILL_PRESET_CLEANUP_CURRENT_VERSION {
            break;
        }
        let started = std::time::Instant::now();
        // 下一版本号精确匹配：不在表里就直接退出，不做任何猜测。
        // 版本 0（全新安装）等价于「还没走过任何一步」，从第一级起走。
        let step_version = version.saturating_add(1);
        let (name, next_version) = match step_version {
            1 => {
                remove_preset_skill_copies(
                    state,
                    &LEGACY_PRESET_SKILL_DIR_NAMES,
                    "v1_remove_legacy_copies",
                );
                (
                    "v1_remove_legacy_copies",
                    SKILL_PRESET_CLEANUP_VERSION_V1_REMOVE_LEGACY_COPIES,
                )
            }
            2 => {
                remove_preset_skill_copies(
                    state,
                    &REMOVED_AFTER_V1_PRESET_SKILL_DIR_NAMES,
                    "v2_remove_removed_presets",
                );
                (
                    "v2_remove_removed_presets",
                    SKILL_PRESET_CLEANUP_VERSION_V2_REMOVE_REMOVED_PRESETS,
                )
            }
            _ => break,
        };
        version = next_version;
        if let Err(err) = state_service_set_kv(
            state,
            SKILL_PRESET_CLEANUP_VERSION_KEY,
            &version.to_string(),
        ) {
            runtime_log_error(format!(
                "[工具] 技能预置清理 版本写回失败 任务={name} 迁移版本={version} 错误={err}"
            ));
        }
        runtime_log_info(format!(
            "[工具] 技能预置清理 完成 任务={name} 迁移后版本={version} 耗时={}",
            started.elapsed().as_millis()
        ));
    }
}

fn remove_preset_skill_copies(state: &AppState, dir_names: &[&str], task_name: &str) {
    let workspace_root = match configured_workspace_root_path(state) {
        Ok(root) => root,
        Err(err) => {
            runtime_log_warn(format!(
                "[工具] 技能预置清理 跳过 任务={task_name} 原因=工作区根不可解析 错误={err}"
            ));
            return;
        }
    };
    // 目录布局与 `llm_workspace_skills_root_at` 同形；迁移只碰磁盘字节，不借业务层扫描/解析。
    let skills_root = workspace_root.join("skills");
    let mut removed = 0usize;
    let mut failed = 0usize;
    for dir_name in dir_names {
        let dir = skills_root.join(dir_name);
        // 用 symlink_metadata 只看目录项本身：符号链接一律不跟，避免删到链接目标。
        let Ok(metadata) = fs::symlink_metadata(&dir) else {
            continue;
        };
        if !metadata.is_dir() {
            continue;
        }
        match fs::remove_dir_all(&dir) {
            Ok(()) => removed += 1,
            Err(err) => {
                failed += 1;
                runtime_log_warn(format!(
                    "[工具] 技能预置清理 目录删除失败 目录={} 错误={err}",
                    dir.display()
                ));
            }
        }
    }
    if removed > 0 || failed > 0 {
        runtime_log_info(format!(
            "[工具] 技能预置清理 摘要 工作区={} 删除目录={removed} 删除失败={failed}",
            skills_root.display()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skills_root(state: &AppState) -> PathBuf {
        state.llm_workspace_path.join("skills")
    }

    fn write_skill_md(state: &AppState, dir_name: &str) {
        let dir = skills_root(state).join(dir_name);
        fs::create_dir_all(&dir).expect("create skill dir");
        fs::write(
            dir.join("SKILL.md"),
            "---\nname: x\ndescription: y\n---\n\nbody\n",
        )
        .expect("write SKILL.md");
    }

    fn read_version(state: &AppState) -> Option<String> {
        state_service_get_kv(state, SKILL_PRESET_CLEANUP_VERSION_KEY).expect("read migration version")
    }

    #[test]
    fn first_run_should_remove_all_legacy_dirs_then_never_run_again() {
        let state = crate::tests::test_chat_runtime_state();
        for name in LEGACY_PRESET_SKILL_DIR_NAMES {
            write_skill_md(&state, name);
        }
        let user_dir = skills_root(&state).join("my-own-skill");
        fs::create_dir_all(&user_dir).expect("create user skill dir");
        fs::write(
            user_dir.join("SKILL.md"),
            "---\nname: my-own-skill\ndescription: d\n---\n\nbody\n",
        )
        .expect("write user SKILL.md");

        run_skill_preset_cleanup_migrations(&state);

        for name in LEGACY_PRESET_SKILL_DIR_NAMES {
            assert!(
                !skills_root(&state).join(name).exists(),
                "名单内目录应被删除：{name}"
            );
        }
        assert!(
            user_dir.join("SKILL.md").is_file(),
            "名单外的用户自建技能必须保留"
        );
        assert_eq!(read_version(&state).as_deref(), Some("2"), "第一次运行后版本应推进到 2");

        // 版本已推进后再冒出同名目录：第二次运行不得再删，更不得重扫。
        write_skill_md(&state, "pai-guide");
        run_skill_preset_cleanup_migrations(&state);
        assert!(
            skills_root(&state).join("pai-guide").is_dir(),
            "版本推进后不得再执行清理"
        );
        assert!(
            user_dir.join("SKILL.md").is_file(),
            "第二次运行后用户技能仍在"
        );
        assert_eq!(read_version(&state).as_deref(), Some("2"));
    }

    #[test]
    fn v2_should_remove_news_analyst_for_existing_v1_users() {
        let state = crate::tests::test_chat_runtime_state();
        state_service_set_kv(&state, SKILL_PRESET_CLEANUP_VERSION_KEY, "1")
            .expect("seed migration version 1");
        write_skill_md(&state, "news-analyst");
        let user_dir = skills_root(&state).join("my-own-skill");
        fs::create_dir_all(&user_dir).expect("create user skill dir");
        fs::write(
            user_dir.join("SKILL.md"),
            "---\nname: my-own-skill\ndescription: d\n---\n\nbody\n",
        )
        .expect("write user SKILL.md");

        run_skill_preset_cleanup_migrations(&state);

        assert!(
            !skills_root(&state).join("news-analyst").exists(),
            "已停在 v1 的用户也应清掉 news-analyst 副本"
        );
        assert!(
            user_dir.join("SKILL.md").is_file(),
            "名单外的用户自建技能必须保留"
        );
        assert_eq!(read_version(&state).as_deref(), Some("2"));
    }

    #[test]
    fn missing_skills_dir_should_still_advance_version() {
        let state = crate::tests::test_chat_runtime_state();
        // 不创建 skills 目录：旧目录不存在也算跑过。
        run_skill_preset_cleanup_migrations(&state);
        assert_eq!(read_version(&state).as_deref(), Some("2"));
    }
}
