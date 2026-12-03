// ==================== 监控事件统一发布 ====================
// 事件仅作脏标记：业务只更新运行时，写路径变更即发布；前端收到后按 domain 拉快照，不信任 payload 内容。

const MONITOR_CHANGED_EVENT: &str = "easy-call:monitor-changed";
const MONITOR_CHANGED_NOTIFICATION_METHOD: &str = "monitor.changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MonitorDomain {
    Timer,
    BackgroundShell,
    Delegate,
}

impl MonitorDomain {
    fn as_str(self) -> &'static str {
        match self {
            MonitorDomain::Timer => "timer",
            MonitorDomain::BackgroundShell => "backgroundShell",
            MonitorDomain::Delegate => "delegate",
        }
    }
}

fn monitor_changed_payload_with_active_timers(
    domain: MonitorDomain,
    kind: &str,
    conversation_id: &str,
    entity_id: &str,
    active_timers: Option<&[TimerActivePushEntry]>,
) -> serde_json::Value {
    let mut payload = serde_json::json!({
        "domain": domain.as_str(),
        "kind": kind,
        "conversationId": conversation_id,
        "entityId": entity_id,
    });
    if let Some(active_timers) = active_timers {
        if let Some(object) = payload.as_object_mut() {
            if let Ok(value) = serde_json::to_value(active_timers) {
                object.insert("activeTimers".to_string(), value);
            }
        }
    }
    payload
}

fn monitor_publish_changed(
    state: &AppState,
    domain: MonitorDomain,
    kind: &str,
    conversation_id: &str,
    entity_id: &str,
) {
    monitor_publish_changed_with_active_timers(
        state,
        domain,
        kind,
        conversation_id,
        entity_id,
        None,
    );
}

fn monitor_publish_changed_with_active_timers(
    state: &AppState,
    domain: MonitorDomain,
    kind: &str,
    conversation_id: &str,
    entity_id: &str,
    active_timers: Option<&[TimerActivePushEntry]>,
) {
    let payload = monitor_changed_payload_with_active_timers(
        domain,
        kind,
        conversation_id,
        entity_id,
        active_timers,
    );
    if let Ok(guard) = state.app_handle.lock() {
        if let Some(app_handle) = guard.as_ref() {
            // 只被对话页消费，定向投递避免唤醒隐藏窗口
            window_event_routing::emit_to_audience(app_handle, MONITOR_CHANGED_EVENT, &payload);
        }
    }
    ide_chat_broadcast_notification(MONITOR_CHANGED_NOTIFICATION_METHOD, payload);
    let conversation_id = conversation_id.trim();
    if conversation_id.is_empty() {
        return;
    }
    if let Err(err) = emit_unarchived_conversation_overview_item_updated_from_state(
        state,
        conversation_id,
    ) {
        runtime_log_debug(format!(
            "[聊天] 会话概览 跳过 任务=后台账本变动后推送单会话 领域={} 错误={}",
            domain.as_str(),
            err
        ));
    }
}

#[cfg(test)]
mod monitor_events_tests {
    use super::*;

    #[test]
    fn monitor_changed_payload_keeps_dirty_marker_fields_only() {
        let payload = monitor_changed_payload_with_active_timers(
            MonitorDomain::BackgroundShell,
            "started",
            "conv-1",
            "bg-shell-1",
            None,
        );
        assert_eq!(payload["domain"], "backgroundShell");
        assert_eq!(payload["kind"], "started");
        assert_eq!(payload["conversationId"], "conv-1");
        assert_eq!(payload["entityId"], "bg-shell-1");
        // 非 timer 域只允许这四个字段
        assert_eq!(
            payload.as_object().map(|obj| obj.len()),
            Some(4),
            "非 timer 监控事件禁止携带快照内容"
        );
    }

    #[test]
    fn timer_monitor_payload_carries_active_timers() {
        let timer = TimerActivePushEntry::from(TimerRecord {
            id: "7".to_string(),
            message: "提醒喝水".to_string(),
            conversation_id: Some("conv-1".to_string()),
            dispatch_mode: TimerDispatchMode::Direct,
            enabled: true,
            run_at: "2026-03-01T09:00:00+08:00".to_string(),
            cron: Some("0 9 * * *".to_string()),
            end_at: None,
            last_triggered_at: None,
            next_run_at: Some("2026-03-02T09:00:00+08:00".to_string()),
            created_at: "2026-03-01T09:00:00+08:00".to_string(),
        });
        let payload = monitor_changed_payload_with_active_timers(
            MonitorDomain::Timer,
            "triggered",
            "conv-1",
            "7",
            Some(&[timer]),
        );
        assert_eq!(payload["domain"], "timer");
        assert_eq!(payload["activeTimers"][0]["id"], "7");
        assert_eq!(payload["activeTimers"][0]["conversationId"], "conv-1");
        assert_eq!(payload["activeTimers"][0]["messagePreview"], "提醒喝水");
        assert_eq!(
            payload["activeTimers"][0]["nextRunAt"],
            "2026-03-02T09:00:00+08:00"
        );
        assert_eq!(payload.as_object().map(|obj| obj.len()), Some(5));
    }

    #[test]
    fn monitor_domain_labels_are_stable() {
        assert_eq!(MonitorDomain::Timer.as_str(), "timer");
        assert_eq!(MonitorDomain::BackgroundShell.as_str(), "backgroundShell");
        assert_eq!(MonitorDomain::Delegate.as_str(), "delegate");
    }
}
