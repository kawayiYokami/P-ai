//! 窗口事件定向投递：把「事件 → 受众窗口」收成一处声明。
//!
//! 调用点只传事件名，不再各自写窗口 label 字面量。事件未在表里声明时回退广播
//! 并记一条 warn，避免新事件静默失效；目标窗口未创建导致的投递失败只记 debug，
//! 那是正常情况，不上浮。

use serde::Serialize;
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter};

/// 事件受众。
///
/// 新增受众：加一个变体，再在 [`WindowAudience::labels`] 里给出它的窗口 label 集合。
/// 新增条目必须能回答「这个窗口为什么需要这条事件」——答不出的就是抄来的，不要写进来。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAudience {
    /// 只被对话页消费。
    Chat,
    /// 对话页 + 归档页共同消费（会话概览、待答问题这类两边都要刷新的账本）。
    ChatArchives,
    /// 三个常驻窗口都要（共享表头、配置字号、人格表这类全局态）。
    AllResident,
    /// 只有配置页（主窗口）。
    Main,
    /// 配置页 + 对话页（更新进度、会话接口设置、头像生成）。
    MainChat,
    /// 对话页 + 文件阅读窗口（内嵌阅读器与独立阅读窗共用同一份订阅）。
    ChatFileReader,
    /// 只有文件阅读窗口。
    FileReader,
}

/// 窗口 label。集中在这里，变体的 label 集合不再各自写字面量。
const MAIN_WINDOW: &str = "main";
const CHAT_WINDOW: &str = "chat";
const ARCHIVES_WINDOW: &str = "archives";
const FILE_READER_WINDOW: &str = "file-reader";

impl WindowAudience {
    /// 该受众对应的窗口 label 集合。
    pub fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Chat => &[CHAT_WINDOW],
            Self::ChatArchives => &[CHAT_WINDOW, ARCHIVES_WINDOW],
            Self::AllResident => &[MAIN_WINDOW, CHAT_WINDOW, ARCHIVES_WINDOW],
            Self::Main => &[MAIN_WINDOW],
            Self::MainChat => &[MAIN_WINDOW, CHAT_WINDOW],
            Self::ChatFileReader => &[CHAT_WINDOW, FILE_READER_WINDOW],
            Self::FileReader => &[FILE_READER_WINDOW],
        }
    }
}

/// 事件 → 受众的唯一声明表。
///
/// 键是 Tauri 事件名原文。新增事件先在这里声明受众，再加调用点；
/// 漏声明不会静默失效，会回退广播并记 warn。
const EVENT_AUDIENCES: &[(&str, WindowAudience)] = &[
    // 第 1 批：流式与轮次
    ("easy-call:assistant-delta", WindowAudience::Chat),
    ("easy-call:stream-rebind-required", WindowAudience::Chat),
    ("easy-call:chat-queue-snapshot", WindowAudience::Chat),
    ("easy-call:round-started", WindowAudience::Chat),
    ("easy-call:round-completed", WindowAudience::Chat),
    ("easy-call:round-failed", WindowAudience::Chat),
    ("easy-call:history-flushed", WindowAudience::Chat),
    // 第 2 批：对话页的中频事件。这些事件三个窗口的 bootstrap 都会注册监听，
    // 但只有对话页传了 handler（main / archives 传的是 undefined，收到也什么都不做），
    // 受众按「谁真的处理」算。
    ("easy-call:monitor-changed", WindowAudience::Chat),
    ("easy-call:tool-review-reports-updated", WindowAudience::Chat),
    ("easy-call:terminal-approval-request", WindowAudience::Chat),
    ("easy-call:terminal-approval-resolved", WindowAudience::Chat),
    // 点击系统通知：只有对话页有会话切换能力，收到就打开该通知对应的会话。
    ("easy-call:notification-activate-conversation", WindowAudience::Chat),
    ("easy-call:record-hotkey-probe", WindowAudience::Chat),
    ("ide-context-updated", WindowAudience::Chat),
    ("easy-call:conversation-message-appended", WindowAudience::Chat),
    ("easy-call:conversation-messages-after-synced", WindowAudience::Chat),
    ("easy-call:chat-error-cleared", WindowAudience::Chat),
    ("easy-call:chat-rewind-completed", WindowAudience::Chat),
    ("easy-call:conversation-todos-updated", WindowAudience::Chat),
    ("easy-call:conversation-pin-updated", WindowAudience::Chat),
    ("easy-call:conversation-runtime-state-updated", WindowAudience::Chat),
    ("easy-call:conversation-goal-updated", WindowAudience::Chat),
    ("easy-call:automation-updated", WindowAudience::Chat),
    ("easy-call:kanban-updated", WindowAudience::Chat),
    ("easy-call:agent-work-start", WindowAudience::Chat),
    ("easy-call:agent-work-stop", WindowAudience::Chat),
    // 内置浏览器截图帧：浏览器面板挂在对话页，每帧只推给 chat。
    ("llm-browser:screenshot", WindowAudience::Chat),
    // 内置浏览器生命周期快照：只有对话页的面板跟随（空态、出图、切档）。
    ("llm-browser:state", WindowAudience::Chat),
    // 第 3 批：多窗口事件。每条都要能回答「这个窗口为什么要收」。
    // 远程 IM 仪表盘的唯一消费者在对话页（ChatView 的侧栏）。
    ("easy-call:remote-im-contact-dashboard-updated", WindowAudience::Chat),
    // 待答问题：对话页的提问卡与归档页的会话行计数都要刷（use-chat-window-events + use-archives-view）。
    ("easy-call:conversation-question-updated", WindowAudience::ChatArchives),
    // 会话概览与单会话概览：对话页列表 + 归档页未归档列表。
    ("easy-call:conversation-overview-updated", WindowAudience::ChatArchives),
    ("easy-call:conversation-overview-item-updated", WindowAudience::ChatArchives),
    // 运行态：三个窗口共用 AppWindowHeader，表头里的运行态徽标都要跟。
    ("conversation_work_status", WindowAudience::AllResident),
    // 全局配置与字号：archives 按 uiFont / uiSizeScale 调整自身排版，main 与 chat 各有一份配置视图。
    ("easy-call:config-updated", WindowAudience::AllResident),
    ("easy-call:chat-settings-updated", WindowAudience::AllResident),
    // 人格表：三处都要就地重拉名字（chat 气泡署名、config 列表、archives 列表）。
    ("easy-call:personas-updated", WindowAudience::AllResident),
    // reload 请求：各窗口收到都重载页面让新配置整体生效。
    ("easy-call:config-reload-requested", WindowAudience::AllResident),
    // 会话接口设置：只有 config 与 chat 各有一份视图。
    ("easy-call:conversation-api-updated", WindowAudience::MainChat),
    // 更新进度：config 的设置页与 chat 的关于页各有一份。
    ("easy-call:update-status", WindowAudience::MainChat),
    // 头像生成完成：config 的人格页与 chat 的头像位都要换图。
    ("easy-call:persona-avatar-generated", WindowAudience::MainChat),
    // 文件监听：对话页内嵌阅读器与独立阅读窗共用同一份订阅。
    ("easy-call:file-reader-watch-changed", WindowAudience::ChatFileReader),
    ("easy-call:git-panel-changed", WindowAudience::ChatFileReader),
    // 工作区迁移进度：只有配置页的聊天设置里有这个进度条。
    ("easy-call:workspace-migration-progress", WindowAudience::Main),
    // 打开文件：只有独立阅读窗口消费。
    ("file-reader-open-path", WindowAudience::FileReader),
];

/// 查表。未声明的事件返回 `None`，由 [`emit_to_audience`] 回退广播。
pub fn audience_for_event(event: &str) -> Option<WindowAudience> {
    EVENT_AUDIENCES
        .iter()
        .find(|(name, _)| *name == event)
        .map(|(_, audience)| *audience)
}

/// 已声明的事件与受众，供测试与排障核对。
pub fn declared_events() -> &'static [(&'static str, WindowAudience)] {
    EVENT_AUDIENCES
}

/// 路由日志级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteLogLevel {
    Warn,
    Debug,
}

/// 路由日志落点。由宿主在启动时注入，转发到应用自己的运行时日志。
pub type RouteLogSink = fn(RouteLogLevel, &str);

static LOG_SINK: OnceLock<RouteLogSink> = OnceLock::new();

/// 安装日志落点。重复调用忽略后来者。
pub fn install_log_sink(sink: RouteLogSink) {
    let _ = LOG_SINK.set(sink);
}

/// 宿主未注入落点时退回 `log` facade：至少不静默，但它进不了应用内的日志面板。
fn route_log(level: RouteLogLevel, message: &str) {
    match LOG_SINK.get() {
        Some(sink) => sink(level, message),
        None => match level {
            RouteLogLevel::Warn => log::warn!("{message}"),
            RouteLogLevel::Debug => log::debug!("{message}"),
        },
    }
}

/// 投递结果。只有真正依赖「有人收到」的调用点需要看它——比如审批弹窗，
/// 没有窗口能显示就只能当场失败，不能让人干等一个永远不来的决定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteOutcome {
    /// 至少一个目标窗口收到了。
    Delivered,
    /// 一个都没送到（目标窗口未创建，或回退广播也失败）。
    Undelivered,
}

/// 按受众定向投递。
///
/// 投递失败只记 debug：目标窗口未创建、或窗口已建但监听器尚未注册都会走到这里，
/// 两者都是正常情况，不能 panic，也不能把错误抛回调度链路。
pub fn emit_to_audience<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) -> RouteOutcome {
    let Some(audience) = audience_for_event(event) else {
        route_log(
            RouteLogLevel::Warn,
            &format!("[事件路由] 跳过 任务=受众查表 原因=该事件未声明受众，已回退广播 事件={event}"),
        );
        return match app.emit(event, payload) {
            Ok(()) => RouteOutcome::Delivered,
            Err(err) => {
                route_log(
                    RouteLogLevel::Debug,
                    &format!("[事件路由] 失败 任务=回退广播 事件={event} 原因={err}"),
                );
                RouteOutcome::Undelivered
            }
        };
    };
    let mut delivered = false;
    for label in audience.labels() {
        match app.emit_to(*label, event, payload.clone()) {
            Ok(()) => delivered = true,
            Err(err) => route_log(
                RouteLogLevel::Debug,
                &format!("[事件路由] 失败 任务=定向投递 事件={event} 目标={label} 原因={err}"),
            ),
        }
    }
    if delivered {
        RouteOutcome::Delivered
    } else {
        RouteOutcome::Undelivered
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 全部受众，新增变体时这里也要加，否则上一条测试覆盖不到。
    const ALL_AUDIENCES: [WindowAudience; 7] = [
        WindowAudience::Chat,
        WindowAudience::ChatArchives,
        WindowAudience::AllResident,
        WindowAudience::Main,
        WindowAudience::MainChat,
        WindowAudience::ChatFileReader,
        WindowAudience::FileReader,
    ];

    #[test]
    fn chat_audience_should_only_target_chat_window() {
        assert_eq!(WindowAudience::Chat.labels(), &["chat"]);
    }

    #[test]
    fn every_audience_should_declare_at_least_one_label() {
        for audience in ALL_AUDIENCES {
            let labels = audience.labels();
            assert!(!labels.is_empty(), "受众 {:?} 没有窗口 label", audience);
            for label in labels {
                assert!(!label.trim().is_empty(), "受众 {:?} 有空 label", audience);
            }
        }
    }

    /// 每个受众的 label 集合就是它该发给哪些窗口，写死在这里防手滑改错方向。
    #[test]
    fn audience_label_sets_should_match_window_layout() {
        use WindowAudience::*;
        assert_eq!(Chat.labels(), &["chat"]);
        assert_eq!(ChatArchives.labels(), &["chat", "archives"]);
        assert_eq!(AllResident.labels(), &["main", "chat", "archives"]);
        assert_eq!(Main.labels(), &["main"]);
        assert_eq!(MainChat.labels(), &["main", "chat"]);
        assert_eq!(ChatFileReader.labels(), &["chat", "file-reader"]);
        assert_eq!(FileReader.labels(), &["file-reader"]);
    }

    #[test]
    fn event_table_should_not_repeat_event_names() {
        let mut seen = std::collections::HashSet::new();
        for (event, _) in declared_events() {
            assert!(!event.trim().is_empty(), "事件表里有空事件名");
            assert!(seen.insert(*event), "事件重复声明：{event}");
        }
    }

    #[test]
    fn undeclared_event_should_not_resolve() {
        assert_eq!(audience_for_event("easy-call:not-declared"), None);
        assert_eq!(audience_for_event(""), None);
    }

    #[test]
    fn browser_state_event_should_target_chat_only() {
        assert_eq!(
            audience_for_event("llm-browser:state"),
            Some(WindowAudience::Chat)
        );
    }

    #[test]
    fn batch_one_events_should_all_resolve_to_chat() {
        for event in [
            "easy-call:assistant-delta",
            "easy-call:stream-rebind-required",
            "easy-call:chat-queue-snapshot",
            "easy-call:round-started",
            "easy-call:round-completed",
            "easy-call:round-failed",
            "easy-call:history-flushed",
        ] {
            assert_eq!(
                audience_for_event(event),
                Some(WindowAudience::Chat),
                "{event} 的受众不是 Chat"
            );
        }
    }
}
