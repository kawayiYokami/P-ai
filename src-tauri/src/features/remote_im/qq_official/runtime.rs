// ==================== QQ 官方机器人：运行时管理 ====================

#[derive(Debug, Clone)]
struct QqOfficialTokenCache {
    access_token: String,
    expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Default)]
struct QqOfficialRuntimeState {
    connected: bool,
    connected_at: Option<chrono::DateTime<chrono::Utc>>,
    bot_id: Option<String>,
    last_error: Option<String>,
    /// 本次连接实际订阅了频道消息意图（来自已成功鉴权的 Identify 档位）。
    guild_subscribed: bool,
    forum_subscribed: bool,
    /// 本次连接期间是否实际收到过 GROUP_MESSAGE_CREATE（普通群消息事件）。
    group_full_messages: bool,
}

/// 网关会话恢复信息，断线重连时用于 Resume。
#[derive(Debug, Clone, Default)]
struct QqOfficialResumeState {
    session_id: Option<String>,
    last_seq: Option<i64>,
}

/// 机器人、实际发送目标和触发消息共同确定一个窗口，新入站不能覆盖旧轮次。
type QqPassiveKey = (String, String, String);

/// 被动回复上下文：只记录这一条入站消息的时间与已用回复次数。
#[derive(Debug, Clone)]
struct QqOfficialPassiveContext {
    msg_id: String,
    received_at: chrono::DateTime<chrono::Utc>,
    reply_count: u32,
}

#[derive(Default)]
struct QqPassiveContexts {
    entries: std::collections::HashMap<QqPassiveKey, QqOfficialPassiveContext>,
    last_prune: Option<chrono::DateTime<chrono::Utc>>,
}

pub struct QqOfficialManager {
    states: std::sync::Arc<tokio::sync::RwLock<std::collections::HashMap<String, QqOfficialRuntimeState>>>,
    stop_senders: std::sync::Arc<
        tokio::sync::RwLock<std::collections::HashMap<String, tokio::sync::watch::Sender<bool>>>,
    >,
    tasks: std::sync::Arc<
        tokio::sync::RwLock<std::collections::HashMap<String, tauri::async_runtime::JoinHandle<()>>>,
    >,
    tokens: std::sync::Arc<tokio::sync::RwLock<std::collections::HashMap<String, QqOfficialTokenCache>>>,
    token_locks: std::sync::Arc<
        tokio::sync::Mutex<
            std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>,
        >,
    >,
    passive_contexts: std::sync::Arc<tokio::sync::RwLock<QqPassiveContexts>>,
    port_service: std::sync::Arc<LocalPortServiceCore>,
}

impl QqOfficialManager {
    pub fn new() -> Self {
        Self {
            states: std::sync::Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new())),
            stop_senders: std::sync::Arc::new(tokio::sync::RwLock::new(
                std::collections::HashMap::new(),
            )),
            tasks: std::sync::Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new())),
            tokens: std::sync::Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new())),
            token_locks: std::sync::Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
            passive_contexts: Default::default(),
            port_service: std::sync::Arc::new(LocalPortServiceCore::new()),
        }
    }

    async fn set_state(
        &self,
        channel_id: &str,
        connected: bool,
        bot_id: Option<String>,
        last_error: Option<String>,
    ) {
        let normalized_error = last_error
            .as_ref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        {
            let mut states = self.states.write().await;
            let state = states
                .entry(channel_id.to_string())
                .or_insert_with(QqOfficialRuntimeState::default);
            let was_connected = state.connected;
            state.connected = connected;
            if bot_id.is_some() {
                state.bot_id = bot_id;
            }
            state.last_error = normalized_error.clone();
            state.connected_at = if connected {
                if was_connected {
                    state.connected_at
                } else {
                    Some(chrono::Utc::now())
                }
            } else {
                // 连接断开后「已订阅频道」不再成立；群普通消息是观察结果，保留到渠道停止。
                state.guild_subscribed = false;
                state.forum_subscribed = false;
                None
            };
        }
        self.port_service
            .set_status_text(
                channel_id,
                Some(
                    if connected {
                        "connected".to_string()
                    } else if normalized_error.is_some() {
                        "error".to_string()
                    } else {
                        "stopped".to_string()
                    },
                ),
            )
            .await;
        self.port_service
            .set_last_error(channel_id, normalized_error)
            .await;
    }

    pub(crate) async fn add_log(&self, channel_id: &str, level: &str, message: &str) {
        self.port_service.add_log(channel_id, level, message).await;
    }

    /// 鉴权完成后记录本次连接实际使用的频道订阅档。
    async fn set_guild_subscription(&self, channel_id: &str, plan: QqOfficialChannelIntentPlan) {
        let mut states = self.states.write().await;
        let state = states
            .entry(channel_id.to_string())
            .or_insert_with(QqOfficialRuntimeState::default);
        state.guild_subscribed = plan.guild_subscribed();
        state.forum_subscribed = plan == QqOfficialChannelIntentPlan::Forum;
    }

    /// 实际收到 GROUP_MESSAGE_CREATE 时记录「平台会投递普通群消息」。
    async fn mark_group_full_message_observed(&self, channel_id: &str) {
        let mut states = self.states.write().await;
        let state = states
            .entry(channel_id.to_string())
            .or_insert_with(QqOfficialRuntimeState::default);
        state.group_full_messages = true;
    }

    /// 场景实际能力状态：只反映当前连接实际订阅档与实际观察到的事件。
    pub(crate) async fn scene_status(&self, channel_id: &str) -> QqOfficialSceneStatus {
        let states = self.states.read().await;
        let Some(state) = states.get(channel_id) else {
            return QqOfficialSceneStatus::default();
        };
        QqOfficialSceneStatus {
            forum_subscribed: state.connected && state.forum_subscribed,
            guild_subscribed: state.connected && state.guild_subscribed,
            group_full_messages: state.group_full_messages,
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    async fn cached_access_token(&self, cache_key: &str) -> Option<String> {
        let tokens = self.tokens.read().await;
        let cache = tokens.get(cache_key)?;
        let refresh_at = cache.expires_at
            - chrono::Duration::seconds(QQ_OFFICIAL_TOKEN_REFRESH_AHEAD_SECS);
        if refresh_at > chrono::Utc::now() {
            Some(cache.access_token.clone())
        } else {
            None
        }
    }

    /// 取调用凭证（带缓存；同一渠道并发刷新时串行化）。
    pub(crate) async fn access_token(
        &self,
        channel: &RemoteImChannelConfig,
    ) -> Result<String, String> {
        let cache_key = channel.id.trim().to_string();
        if let Some(token) = self.cached_access_token(&cache_key).await {
            return Ok(token);
        }
        let refresh_lock = {
            // 外层锁用 tokio 互斥量，不会中毒；access_token 的 Err 只剩远端/凭据错误。
            let mut locks = self.token_locks.lock().await;
            locks
                .entry(cache_key.clone())
                .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        let _guard = refresh_lock.lock().await;
        if let Some(token) = self.cached_access_token(&cache_key).await {
            return Ok(token);
        }
        let credentials = QqOfficialCredentials::from_value(&channel.credentials);
        let (token, expires_in) = qq_official_request_access_token(&credentials).await?;
        let expires_at = chrono::Utc::now() + chrono::Duration::seconds(expires_in.max(60));
        self.tokens.write().await.insert(
            cache_key,
            QqOfficialTokenCache {
                access_token: token.clone(),
                expires_at,
            },
        );
        Ok(token)
    }

    fn passive_context_key(channel_id: &str, contact_id: &str, msg_id: &str) -> QqPassiveKey {
        (channel_id.trim().into(), contact_id.trim().into(), msg_id.trim().into())
    }

    pub(crate) async fn record_passive_context(
        &self,
        channel_id: &str,
        contact_id: &str,
        msg_id: &str,
    ) {
        let key = Self::passive_context_key(channel_id, contact_id, msg_id);
        if key.0.is_empty() || key.1.is_empty() || key.2.is_empty() {
            return;
        }
        let now = chrono::Utc::now();
        let mut contexts = self.passive_contexts.write().await;
        // 发出时始终逐条检查场景时限。清理只做内存回收，至多每分钟扫一次。
        if contexts.last_prune.is_none_or(|last| now - last >= chrono::Duration::minutes(1)) {
            let cutoff = now - chrono::Duration::seconds(QQ_OFFICIAL_C2C_PASSIVE_WINDOW_SECS);
            contexts.entries.retain(|_, context| context.received_at > cutoff);
            contexts.last_prune = Some(now);
        }
        // 网关重放不能重置已经使用的次数或延长原窗口。
        contexts.entries.entry(key).or_insert_with(|| QqOfficialPassiveContext {
            msg_id: msg_id.trim().to_owned(),
            received_at: now,
            reply_count: 0,
        });
    }

    async fn passive_context(
        &self,
        channel_id: &str,
        contact_id: &str,
        msg_id: &str,
    ) -> Option<QqOfficialPassiveContext> {
        self.passive_contexts
            .read()
            .await
            .entries
            .get(&Self::passive_context_key(channel_id, contact_id, msg_id))
            .cloned()
    }

    /// 认领与本轮消息匹配的一个序号。网络结果不确定时也不复用；锁不跨网络请求。
    async fn claim_passive_reply(
        &self,
        reply: &QqOfficialReply<'_>,
    ) -> Result<QqOfficialPassiveSlot, String> {
        let key = Self::passive_context_key(reply.channel_id, reply.openid, reply.message_id);
        let mut contexts = self.passive_contexts.write().await;
        let context = contexts.entries.get_mut(&key).ok_or("QQ 本轮回复窗口不存在")?;
        let slot = reply.slot(Some(context))?;
        context.reply_count += 1;
        Ok(slot)
    }

    async fn stop_channel_inner(&self, channel_id: &str) {
        self.add_log(channel_id, "info", "[远程IM] QQ官方机器人 正在停止渠道连接")
            .await;
        if let Some(tx) = self.stop_senders.write().await.remove(channel_id) {
            let _ = tx.send(true);
        }
        if let Some(handle) = self.tasks.write().await.remove(channel_id) {
            if let Err(err) = handle.await {
                self.add_log(
                    channel_id,
                    "warn",
                    &format!("[远程IM] QQ官方机器人 停止渠道任务失败: error={err}"),
                )
                .await;
            }
        }
        self.tokens.write().await.remove(channel_id);
        self.passive_contexts
            .write()
            .await
            .entries
            .retain(|(bot, _, _), _| bot != channel_id.trim());
        {
            // 渠道停止后清空场景观察，重新启用时必须重新观察，不能沿用上一次连接的结论。
            let mut states = self.states.write().await;
            if let Some(state) = states.get_mut(channel_id) {
                state.guild_subscribed = false;
                state.forum_subscribed = false;
                state.group_full_messages = false;
            }
        }
        self.set_state(channel_id, false, None, None).await;
        self.add_log(channel_id, "info", "[远程IM] QQ官方机器人 渠道已停止")
            .await;
    }

    pub(crate) async fn stop_channel(&self, channel_id: &str) {
        let _ = self
            .port_service
            .stop_serialized(channel_id, || async {
                self.stop_channel_inner(channel_id).await;
                Ok(())
            })
            .await;
    }

    pub(crate) async fn reconcile_channel_runtime(
        &self,
        channel: &RemoteImChannelConfig,
        state: AppState,
    ) -> Result<(), String> {
        self.port_service
            .reconcile_serialized(&channel.id, || async move {
                self.stop_channel_inner(&channel.id).await;
                if channel.enabled && channel.platform == RemoteImPlatform::QqOfficial {
                    self.add_log(&channel.id, "info", "[远程IM] QQ官方机器人 渠道已启用，开始建立网关连接")
                        .await;
                    self.start_channel_inner(channel.clone(), state).await?;
                } else {
                    self.port_service
                        .set_status_text(&channel.id, Some("disabled".to_string()))
                        .await;
                    self.port_service.set_last_error(&channel.id, None).await;
                    self.add_log(&channel.id, "info", "[远程IM] QQ官方机器人 渠道已停用，跳过启动")
                        .await;
                }
                Ok(())
            })
            .await
    }

    async fn start_channel_inner(
        &self,
        channel: RemoteImChannelConfig,
        state: AppState,
    ) -> Result<(), String> {
        let channel_id = channel.id.clone();
        self.stop_channel_inner(&channel_id).await;
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        self.stop_senders
            .write()
            .await
            .insert(channel_id.clone(), stop_tx);
        let task_channel_id = channel_id.clone();
        let manager = qq_official_manager();
        let handle = tauri::async_runtime::spawn(async move {
            let mut stop_rx = stop_rx;
            let mut stop_watch = stop_rx.clone();
            let mut resume = QqOfficialResumeState::default();
            // 频道消息意图档位：握手被拒时逐档降级，群聊与单聊始终保持可用。
            let mut channel_intent = QqOfficialChannelIntentPlan::Forum;
            let mut backoff_secs = QQ_OFFICIAL_RECONNECT_MIN_SECS;
            manager
                .add_log(
                    &task_channel_id,
                    "info",
                    "[远程IM] QQ官方机器人 渠道任务已启动",
                )
                .await;
            loop {
                if *stop_rx.borrow() {
                    break;
                }
                let result = tokio::select! {
                    changed = stop_rx.changed() => {
                        match changed {
                            Ok(()) => {
                                if *stop_rx.borrow() {
                                    break;
                                }
                                continue;
                            }
                            Err(_) => break,
                        }
                    }
                    ret = run_qq_official_ws_once(
                        &channel,
                        &state,
                        &manager,
                        &mut resume,
                        &mut channel_intent,
                        &mut stop_watch,
                        &mut backoff_secs,
                    ) => ret,
                };
                match result {
                    Ok(()) => break,
                    Err(err) => {
                        manager
                            .set_state(&task_channel_id, false, None, Some(err.clone()))
                            .await;
                        manager
                            .add_log(
                                &task_channel_id,
                                "warn",
                                &format!(
                                    "[远程IM] QQ官方机器人 网关会话中断，{} 秒后重连: error={}",
                                    backoff_secs, err
                                ),
                            )
                            .await;
                    }
                }
                backoff_secs = (backoff_secs * 2).min(QQ_OFFICIAL_RECONNECT_MAX_SECS);
                tokio::select! {
                    changed = stop_rx.changed() => {
                        match changed {
                            Ok(()) => {
                                if *stop_rx.borrow() {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    _ = tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)) => {}
                }
            }
            manager
                .set_state(&task_channel_id, false, None, None)
                .await;
            manager
                .add_log(&task_channel_id, "info", "[远程IM] QQ官方机器人 渠道任务已结束")
                .await;
        });
        self.tasks.write().await.insert(channel_id, handle);
        Ok(())
    }

    pub(crate) async fn get_channel_status(&self, channel_id: &str) -> ChannelConnectionStatus {
        let state = self
            .states
            .read()
            .await
            .get(channel_id)
            .cloned()
            .unwrap_or_default();
        ChannelConnectionStatus {
            channel_id: channel_id.to_string(),
            connected: state.connected,
            peer_addr: None,
            connected_at: state.connected_at,
            listen_addr: String::new(),
            status_text: self.port_service.get_status_text(channel_id).await,
            last_error: self
                .port_service
                .get_last_error(channel_id)
                .await
                .or(state.last_error.clone()),
            account_id: state.bot_id.clone(),
            base_url: None,
            login_session_key: None,
            qrcode_url: None,
        }
    }

    pub(crate) async fn get_logs(&self, channel_id: &str) -> Vec<ChannelLogEntry> {
        self.port_service.get_logs(channel_id).await
    }

    /// 发送「输入中」状态；失败只记录日志，不影响主流程。
    pub(crate) async fn send_input_notify(
        &self,
        channel: &RemoteImChannelConfig,
        contact_type: &str,
        contact_id: &str,
    ) {
        if let Err(err) = qq_official_send_input_notify(channel, contact_type, contact_id).await {
            runtime_log_debug(format!(
                "[远程IM] 发送输入中状态失败 渠道={} 原因={}",
                channel.id, err
            ));
        }
    }
}

impl Default for QqOfficialManager {
    fn default() -> Self {
        Self::new()
    }
}

static QQ_OFFICIAL_MANAGER: once_cell::sync::Lazy<std::sync::Arc<QqOfficialManager>> =
    once_cell::sync::Lazy::new(|| std::sync::Arc::new(QqOfficialManager::new()));

pub fn qq_official_manager() -> std::sync::Arc<QqOfficialManager> {
    QQ_OFFICIAL_MANAGER.clone()
}

/// 建立一次网关会话；正常停止或被服务端断开时返回，由调用方决定是否重连。
async fn run_qq_official_ws_once(
    channel: &RemoteImChannelConfig,
    state: &AppState,
    manager: &std::sync::Arc<QqOfficialManager>,
    resume: &mut QqOfficialResumeState,
    channel_intent: &mut QqOfficialChannelIntentPlan,
    stop_rx: &mut tokio::sync::watch::Receiver<bool>,
    backoff_secs: &mut u64,
) -> Result<(), String> {
    use futures_util::{SinkExt as _, StreamExt as _};

    let channel_id = channel.id.as_str();
    let credentials = QqOfficialCredentials::from_value(&channel.credentials);
    let access_token = manager.access_token(channel).await?;
    let gateway_url = qq_official_request_gateway_url(&credentials, &access_token).await?;
    let identify_token = format!("QQBot {access_token}");

    let (mut ws, _response) = tokio_tungstenite::connect_async(gateway_url.as_str())
        .await
        .map_err(|err| format!("连接 QQ 网关失败: {err}"))?;
    manager
        .add_log(channel_id, "info", "[远程IM] QQ官方机器人 网关连接已建立")
        .await;

    let mut identified = false;
    // 本次连接是否发送过 Identify（Resume 不携带 intents，不能据此判定意图被拒）。
    let mut sent_identify = false;
    let mut heartbeat_timer = tokio::time::interval(std::time::Duration::from_secs(45));
    heartbeat_timer.tick().await;

    loop {
        tokio::select! {
            changed = stop_rx.changed() => {
                let _ = ws.close(None).await;
                match changed {
                    Ok(()) => {
                        if *stop_rx.borrow() {
                            return Ok(());
                        }
                    }
                    Err(_) => return Ok(()),
                }
            }
            _ = heartbeat_timer.tick(), if identified => {
                let payload = serde_json::json!({
                    "op": QQ_OFFICIAL_OP_HEARTBEAT,
                    "d": resume.last_seq,
                });
                ws.send(tokio_tungstenite::tungstenite::Message::Text(
                    payload.to_string().into(),
                ))
                .await
                .map_err(|err| format!("发送 QQ 网关心跳失败: {err}"))?;
            }
            message = ws.next() => {
                let message = match message {
                    Some(Ok(message)) => message,
                    Some(Err(err)) => return Err(format!("QQ 网关连接异常: {err}")),
                    None => return Err("QQ 网关连接已关闭".to_string()),
                };
                match message {
                    tokio_tungstenite::tungstenite::Message::Text(text) => {
                        let payload: Value = serde_json::from_str(text.as_str())
                            .map_err(|err| format!("解析 QQ 网关下行消息失败: {err}"))?;
                        let op = payload.get("op").and_then(qq_official_json_i64).unwrap_or(-1);
                        let data = payload.get("d").cloned().unwrap_or(Value::Null);
                        if let Some(seq) = payload.get("s").and_then(qq_official_json_i64) {
                            resume.last_seq = Some(seq);
                        }
                        match op {
                            QQ_OFFICIAL_OP_HELLO => {
                                let interval_ms = data
                                    .get("heartbeat_interval")
                                    .and_then(qq_official_json_i64)
                                    .filter(|value| *value > 0)
                                    .unwrap_or(45_000) as u64;
                                heartbeat_timer =
                                    tokio::time::interval(std::time::Duration::from_millis(
                                        interval_ms.max(1_000),
                                    ));
                                heartbeat_timer.tick().await;
                                let frame = match resume.session_id.clone() {
                                    Some(session_id) => serde_json::json!({
                                        "op": QQ_OFFICIAL_OP_RESUME,
                                        "d": {
                                            "token": identify_token,
                                            "session_id": session_id,
                                            "seq": resume.last_seq,
                                        }
                                    }),
                                    None => {
                                        sent_identify = true;
                                        serde_json::json!({
                                            "op": QQ_OFFICIAL_OP_IDENTIFY,
                                            "d": {
                                                "token": identify_token,
                                                "intents": channel_intent.intents(),
                                                "shard": [0, 1],
                                                "properties": {
                                                    "$os": std::env::consts::OS,
                                                    "$browser": "pai",
                                                    "$device": "pai",
                                                }
                                            }
                                        })
                                    }
                                };
                                ws.send(tokio_tungstenite::tungstenite::Message::Text(
                                    frame.to_string().into(),
                                ))
                                .await
                                .map_err(|err| format!("发送 QQ 网关鉴权消息失败: {err}"))?;
                                manager
                                    .add_log(channel_id, "debug", "[远程IM] QQ官方机器人 已发送网关鉴权消息")
                                    .await;
                            }
                            QQ_OFFICIAL_OP_DISPATCH => {
                                let event_name =
                                    payload.get("t").and_then(Value::as_str).unwrap_or("");
                                if event_name == QQ_OFFICIAL_EVENT_READY || event_name == "RESUMED" {
                                    identified = true;
                                    // 连接恢复后重置退避，避免后续偶发断线仍受历史退避影响。
                                    *backoff_secs = QQ_OFFICIAL_RECONNECT_MIN_SECS;
                                    if let Some(session_id) =
                                        data.get("session_id").and_then(Value::as_str)
                                    {
                                        resume.session_id = Some(session_id.to_string());
                                    }
                                    let bot_id = qq_forum_id(&data["user"]["id"]);
                                    manager
                                        .set_state(channel_id, true, bot_id, None)
                                        .await;
                                    manager
                                        .set_guild_subscription(
                                            channel_id,
                                            *channel_intent,
                                        )
                                        .await;
                                    manager
                                        .add_log(channel_id, "info", "[远程IM] QQ官方机器人 网关鉴权完成")
                                        .await;
                                    // 登录 READY 后同步一次已加入频道（幂等）；Resume 恢复的连接不会重发 READY。
                                    if event_name == QQ_OFFICIAL_EVENT_READY {
                                        qq_official_spawn_guild_sync(
                                            state.clone(),
                                            channel.clone(),
                                            manager.clone(),
                                        );
                                    }
                                } else {
                                    if event_name == QQ_OFFICIAL_EVENT_GROUP_MESSAGE_CREATE {
                                        manager
                                            .mark_group_full_message_observed(channel_id)
                                            .await;
                                    }
                                    qq_official_dispatch_event(channel, state, event_name, &data)
                                        .await;
                                }
                            }
                            QQ_OFFICIAL_OP_HEARTBEAT_ACK => {}
                            QQ_OFFICIAL_OP_RECONNECT => {
                                return Err("QQ 网关要求重新连接".to_string());
                            }
                            QQ_OFFICIAL_OP_INVALID_SESSION => {
                                *resume = QqOfficialResumeState::default();
                                // READY 之前由 Identify 触发的 op=9 说明订阅了无权限的 intent，
                                // 降一档重连；群聊与单聊意图始终保留。
                                if sent_identify && !identified {
                                    if let Some(next) = channel_intent.fallback() {
                                        *channel_intent = next;
                                        return Err(format!(
                                            "QQ 网关鉴权被拒(op=9)，频道消息意图降级为 {} 后重连",
                                            next.label()
                                        ));
                                    }
                                }
                                return Err("QQ 网关会话失效，需要重新鉴权".to_string());
                            }
                            _ => {}
                        }
                    }
                    tokio_tungstenite::tungstenite::Message::Close(frame) => {
                        let code = frame
                            .as_ref()
                            .map(|frame| u16::from(&frame.code))
                            .unwrap_or_default();
                        if sent_identify
                            && !identified
                            && code == QQ_OFFICIAL_CLOSE_CODE_DISALLOWED_INTENT
                        {
                            if let Some(next) = channel_intent.fallback() {
                                *channel_intent = next;
                                return Err(format!(
                                    "QQ 网关因无权限意图关闭连接(4014)，频道消息意图降级为 {} 后重连",
                                    next.label()
                                ));
                            }
                        }
                        return Err(format!("QQ 网关主动关闭连接: code={code}"));
                    }
                    _ => {}
                }
            }
        }
    }
}
