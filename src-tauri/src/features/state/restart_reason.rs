// ==================== 重启原因（一次启动级，所有会话共用一句）====================
//
// 主动重启（更新）与用户主动退出都先落一份原因，重启后复活时按原因挑引导语；
// 读不到、过期、读坏了，一律退回默认那句「意外退出」。
//
// 为什么单独一个文件、不加进 active_dispatch 记录：原因是一次启动级的，
// 所有会话共用同一句，不是每会话一份。一条原因服务全部会话，所以清理也放在
// 恢复流程走完之后一次做完，不跟着记录逐条删。

const RESTART_REASON_FILE_NAME: &str = "restart_reason.json";

/// 过期窗口：写了原因但进程没重起来（用户取消更新、进程被 kill）时，留下的原因会在
/// 下一次启动被误读成「刚刚更新过」。超过这个时长的原因一律不信。
const RESTART_REASON_MAX_AGE_SECONDS: i64 = 600;

/// 重启原因档位。文案跟着档位走，调用方不自己拼文本，避免两处文案各写一份然后漂移。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RestartReason {
    /// 更新后重启。
    Update,
    /// 用户主动关闭 PAI（托盘退出、非 Windows 平台关闭主窗口）。
    UserExit,
}

impl RestartReason {
    /// 落盘的档位标识，只用于日志与人工排查。
    fn as_str(self) -> &'static str {
        match self {
            RestartReason::Update => "update",
            RestartReason::UserExit => "user",
        }
    }

    /// 给模型看的续跑引导语：固定英文、不进界面、不本地化。
    fn guided_text(self) -> &'static str {
        match self {
            RestartReason::Update => "PAI has been updated. Please continue.",
            RestartReason::UserExit => {
                "The user closed PAI during the last dispatch. PAI has restarted. Please continue."
            }
        }
    }
}

/// 原因文件的正文。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RestartReasonRecord {
    /// `update` / `user`。
    reason: String,
    /// 续跑引导语原文。
    text: String,
    /// 写入时刻（RFC3339 UTC），读取时按它判过期。
    written_at: String,
}

fn restart_reason_path(data_path: &PathBuf) -> PathBuf {
    app_layout_state_dir(data_path).join(RESTART_REASON_FILE_NAME)
}

/// 写原因。任何失败只记一条 warn，绝不挡重启——原因只是把文案说准，不是重启的前提。
fn write_restart_reason(state: &AppState, reason: RestartReason) {
    let path = restart_reason_path(&state.data_path);
    let record = RestartReasonRecord {
        reason: reason.as_str().to_string(),
        text: reason.guided_text().to_string(),
        written_at: now_iso(),
    };
    let written = (|| -> Result<(), String> {
        let raw = serde_json::to_vec(&record)
            .map_err(|err| format!("序列化重启原因失败: {err}"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!("创建 state 目录失败，path={}，error={err}", parent.display())
            })?;
        }
        std::fs::write(&path, raw)
            .map_err(|err| format!("写入重启原因失败，path={}，error={err}", path.display()))
    })();
    match written {
        Ok(()) => runtime_log_info(format!(
            "[系统] 重启原因 已写入 原因={}",
            reason.as_str()
        )),
        Err(err) => runtime_log_warn(format!(
            "[系统] 重启原因 写入失败 原因={} 错误={err}",
            reason.as_str()
        )),
    }
}

/// 读一次原因文本。启动时读一次，所有会话共用这一次的结果。
///
/// 不可信的情况（文件读不出、JSON 坏、时间解析不出来、超过过期窗口、文本为空）都当成
/// 「没有原因」，并把文件清掉：留着只会在下一次启动继续被误读。
fn take_restart_reason_text(state: &AppState) -> Option<String> {
    let path = restart_reason_path(&state.data_path);
    if !path.exists() {
        return None;
    }
    let raw = match std::fs::read(&path) {
        Ok(raw) => raw,
        Err(err) => {
            runtime_log_warn(format!(
                "[系统] 重启原因 读取失败，按无原因处理 path={} 错误={err}",
                path.display()
            ));
            clear_restart_reason(state);
            return None;
        }
    };
    let record = match serde_json::from_slice::<RestartReasonRecord>(&raw) {
        Ok(record) => record,
        Err(err) => {
            runtime_log_warn(format!("[系统] 重启原因 解析失败，按无原因处理 错误={err}"));
            clear_restart_reason(state);
            return None;
        }
    };
    let text = record.text.trim().to_string();
    if text.is_empty() {
        runtime_log_warn("[系统] 重启原因 文本为空，按无原因处理".to_string());
        clear_restart_reason(state);
        return None;
    }
    let Some(written_at) = parse_rfc3339_time(&record.written_at) else {
        runtime_log_warn(format!(
            "[系统] 重启原因 写入时间无法解析，按无原因处理 写入={}",
            record.written_at
        ));
        clear_restart_reason(state);
        return None;
    };
    let age_seconds = (now_utc() - written_at).whole_seconds();
    if age_seconds > RESTART_REASON_MAX_AGE_SECONDS {
        runtime_log_warn(format!(
            "[系统] 重启原因 已过期，按无原因处理 写入={} 距今秒={age_seconds} 上限秒={RESTART_REASON_MAX_AGE_SECONDS}",
            record.written_at
        ));
        clear_restart_reason(state);
        return None;
    }
    runtime_log_info(format!(
        "[系统] 重启原因 已读取 原因={} 距今秒={age_seconds}",
        record.reason
    ));
    Some(text)
}

/// 删掉原因文件。恢复流程走完调一次——一条原因服务全部会话，不逐条删。
fn clear_restart_reason(state: &AppState) {
    let path = restart_reason_path(&state.data_path);
    if !path.exists() {
        return;
    }
    match std::fs::remove_file(&path) {
        Ok(()) => runtime_log_info("[系统] 重启原因 已清理".to_string()),
        Err(err) => runtime_log_warn(format!(
            "[系统] 重启原因 清理失败 path={} 错误={err}",
            path.display()
        )),
    }
}
