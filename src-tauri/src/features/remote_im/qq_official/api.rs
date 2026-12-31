// ==================== QQ 官方机器人：协议请求 ====================

fn qq_official_build_http_client(
    credentials: &QqOfficialCredentials,
) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(
            credentials.normalized_api_timeout_ms(),
        ))
        .build()
        .map_err(|err| format!("构建 QQ 官方机器人 HTTP 客户端失败: {err}"))
}

/// 请求调用凭证：`POST https://bots.qq.com/app/getAppAccessToken`。
/// 返回 `(access_token, 有效期秒数)`。
async fn qq_official_request_access_token(
    credentials: &QqOfficialCredentials,
) -> Result<(String, i64), String> {
    let app_id = credentials.normalized_app_id();
    let app_secret = credentials.normalized_app_secret();
    if app_id.is_empty() || app_secret.is_empty() {
        return Err("QQ 官方机器人渠道缺少 appId/appSecret".to_string());
    }
    let client = qq_official_build_http_client(credentials)?;
    let response = client
        .post(QQ_OFFICIAL_TOKEN_URL)
        .json(&serde_json::json!({
            "appId": app_id,
            "clientSecret": app_secret,
        }))
        .send()
        .await
        .map_err(|err| format!("请求 QQ 调用凭证失败: {err}"))?;
    let status = response.status();
    let body = response
        .json::<Value>()
        .await
        .map_err(|err| format!("解析 QQ 调用凭证响应失败: {err}"))?;
    if !status.is_success() {
        return Err(format!("请求 QQ 调用凭证失败: HTTP {status}, body={body}"));
    }
    let access_token = body
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("QQ 调用凭证响应缺少 access_token: {body}"))?
        .to_string();
    let expires_in = body
        .get("expires_in")
        .and_then(qq_official_json_i64)
        .filter(|value| *value > 0)
        .unwrap_or(QQ_OFFICIAL_DEFAULT_TOKEN_TTL_SECS);
    Ok((access_token, expires_in))
}

/// 获取通用 WSS 接入点：`GET {base}/gateway`。
async fn qq_official_request_gateway_url(
    credentials: &QqOfficialCredentials,
    access_token: &str,
) -> Result<String, String> {
    let client = qq_official_build_http_client(credentials)?;
    let url = format!("{}/gateway", credentials.api_base_url());
    let response = client
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("QQBot {access_token}"),
        )
        .send()
        .await
        .map_err(|err| format!("请求 QQ 网关地址失败: {err}"))?;
    let status = response.status();
    let body = response
        .json::<Value>()
        .await
        .map_err(|err| format!("解析 QQ 网关地址响应失败: {err}"))?;
    if !status.is_success() {
        return Err(format!("请求 QQ 网关地址失败: HTTP {status}, body={body}"));
    }
    body.get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("QQ 网关地址响应缺少 url: {body}"))
}

// ==================== QQ 官方机器人：频道列表同步 ====================

/// `GET /users/@me/guilds` 单页上限（官方默认与最大值均为 100）。
const QQ_OFFICIAL_GUILD_PAGE_LIMIT: usize = 100;
/// 翻页硬上限：服务端游标不前进或持续回同一页时，避免同步空转。
const QQ_OFFICIAL_GUILD_MAX_PAGES: usize = 50;

/// 机器人已加入的一个频道。
#[derive(Debug, Clone, PartialEq, Eq)]
struct QqOfficialGuildInfo {
    id: String,
    name: String,
}

/// 一页频道列表：可用频道 + 响应原始条目数（判满页用原始条数，避免缺 id 条目导致误判末页）。
#[derive(Debug, Clone, PartialEq, Eq)]
struct QqOfficialGuildPage {
    guilds: Vec<QqOfficialGuildInfo>,
    raw_item_count: usize,
}

/// 一次频道同步的结果计数。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct QqOfficialGuildSyncSummary {
    /// 本次拉取到并去重后的频道总数。
    total_guilds: usize,
    /// 新建联系人的频道数。
    created_contacts: usize,
    /// 复用已有联系人（含仅更新频道名）的频道数。
    existing_contacts: usize,
    /// 建联系人/会话失败的频道数（逐频道记 warn 后继续）。
    failed_contacts: usize,
}

/// 解析 `GET /users/@me/guilds` 响应：兼容裸数组与 `{ "guilds": [...] }` 包裹。
///
/// 缺少可用 `id` 的条目直接跳过（R8 非致命失败），只有响应整体结构不符才返回 Err。
fn qq_official_parse_guild_page(body: &Value) -> Result<QqOfficialGuildPage, String> {
    let items = match body {
        Value::Array(items) => items.as_slice(),
        Value::Object(map) => map
            .get("guilds")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("QQ 频道列表响应格式不符: {body}"))?,
        _ => return Err(format!("QQ 频道列表响应格式不符: {body}")),
    };
    let mut guilds = Vec::with_capacity(items.len());
    for item in items {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        guilds.push(QqOfficialGuildInfo {
            id: id.to_string(),
            name: name.to_string(),
        });
    }
    Ok(QqOfficialGuildPage {
        guilds,
        raw_item_count: items.len(),
    })
}

/// 本页之后的分页游标（`after` = 本页最后一个可用频道 id）。
///
/// 原始条目数不足一页、或没有任何可用 id 都表示没有下一页，返回 None。
fn qq_official_next_guild_cursor(page: &QqOfficialGuildPage) -> Option<String> {
    if page.raw_item_count < QQ_OFFICIAL_GUILD_PAGE_LIMIT {
        return None;
    }
    page.guilds
        .last()
        .map(|guild| guild.id.clone())
        .filter(|id| !id.is_empty())
}

/// 请求一页机器人已加入的频道：`GET {base}/users/@me/guilds`。
async fn qq_official_request_guilds_page(
    credentials: &QqOfficialCredentials,
    access_token: &str,
    after: Option<&str>,
) -> Result<QqOfficialGuildPage, String> {
    let client = qq_official_build_http_client(credentials)?;
    let url = format!("{}/users/@me/guilds", credentials.api_base_url());
    let mut request = client
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("QQBot {access_token}"),
        )
        .query(&[("limit", QQ_OFFICIAL_GUILD_PAGE_LIMIT)]);
    if let Some(after) = after.filter(|value| !value.trim().is_empty()) {
        request = request.query(&[("after", after.trim())]);
    }
    let response = request
        .send()
        .await
        .map_err(|err| format!("请求 QQ 频道列表失败: {err}"))?;
    let status = response.status();
    let body = response
        .json::<Value>()
        .await
        .map_err(|err| format!("解析 QQ 频道列表响应失败: {err}"))?;
    if !status.is_success() {
        return Err(format!("请求 QQ 频道列表失败: HTTP {status}, body={body}"));
    }
    qq_official_parse_guild_page(&body)
}

/// 分页拉取机器人已加入的全部频道并按 id 去重。
async fn qq_official_fetch_joined_guilds(
    credentials: &QqOfficialCredentials,
    access_token: &str,
) -> Result<Vec<QqOfficialGuildInfo>, String> {
    let mut guilds: Vec<QqOfficialGuildInfo> = Vec::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut after: Option<String> = None;
    for page_index in 0..QQ_OFFICIAL_GUILD_MAX_PAGES {
        let page = match qq_official_request_guilds_page(
            credentials,
            access_token,
            after.as_deref(),
        )
        .await
        {
            Ok(page) => page,
            Err(err) => {
                // 首页就失败等于本轮没有任何可用数据，按致命错误上抛；后续页失败保留已拉取的频道继续建联系人。
                if page_index == 0 {
                    return Err(err);
                }
                runtime_log_warn(format!(
                    "[远程IM] QQ官方机器人 频道列表第{}页拉取失败，按已拉取{}个频道继续 原因={}",
                    page_index + 1,
                    guilds.len(),
                    err
                ));
                break;
            }
        };
        for guild in page.guilds.iter() {
            if seen_ids.insert(guild.id.clone()) {
                guilds.push(guild.clone());
            }
        }
        let next = match qq_official_next_guild_cursor(&page) {
            Some(next) => next,
            None => break,
        };
        // 游标没有前进：服务端回了同一页，停止翻页而不是空转到上限。
        if after.as_deref() == Some(next.as_str()) {
            break;
        }
        after = Some(next);
    }
    Ok(guilds)
}

/// 把已拉到的频道逐个建成联系人 + 独立会话（幂等，可重复调用）。
///
/// 联系人与会话写入是阻塞 IO，逐频道交给 `offload_blocking`；单个频道失败只记 warn 继续。
async fn qq_official_apply_guild_contacts(
    state: &AppState,
    channel: &RemoteImChannelConfig,
    guilds: Vec<QqOfficialGuildInfo>,
) -> QqOfficialGuildSyncSummary {
    let mut summary = QqOfficialGuildSyncSummary {
        total_guilds: guilds.len(),
        ..QqOfficialGuildSyncSummary::default()
    };
    for guild in guilds {
        let state_for_contact = state.clone();
        let channel_for_contact = channel.clone();
        let guild_id = guild.id.clone();
        let guild_name = guild.name.clone();
        let result = offload_blocking("qq_official_sync_guild_contacts", move || {
            remote_im_ensure_guild_contact_and_conversation(
                &state_for_contact,
                &channel_for_contact,
                &guild_id,
                &guild_name,
            )
        })
        .await;
        match result {
            Ok((_, _, true)) => summary.created_contacts += 1,
            Ok((_, _, false)) => summary.existing_contacts += 1,
            Err(err) => {
                summary.failed_contacts += 1;
                runtime_log_warn(format!(
                    "[远程IM] QQ官方机器人 同步频道联系人失败 渠道={} 频道={} 原因={}",
                    channel.id, guild.id, err
                ));
            }
        }
    }
    summary
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QqOfficialSyncContactsResult {
    channel_id: String,
    total_guilds: usize,
    created_contacts: usize,
    existing_contacts: usize,
    failed_contacts: usize,
    groups: usize,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QqOfficialSyncContactsInput {
    channel_id: String,
}

/// 手动刷新当前 QQ 官方渠道：同步已加入频道并重新统计已有群聊。
/// 只新增/更新频道联系人，保留人工开关与会话，不发送任何消息。
#[tauri::command]
async fn qq_official_sync_channel_contacts(
    state: tauri::State<'_, AppState>,
    input: QqOfficialSyncContactsInput,
) -> Result<QqOfficialSyncContactsResult, String> {
    qq_official_sync_channel_contacts_inner(&state, input).await
}

pub(crate) async fn qq_official_sync_channel_contacts_inner(
    state: &AppState,
    input: QqOfficialSyncContactsInput,
) -> Result<QqOfficialSyncContactsResult, String> {
    let config = state_read_config_cached(state)?;
    let mut channel = remote_im_channel_by_id(&config, input.channel_id.trim())
        .cloned()
        .ok_or_else(|| "QQ 官方机器人渠道不存在".to_string())?;
    if channel.platform != RemoteImPlatform::QqOfficial {
        return Err("该渠道不是 QQ 官方机器人".to_string());
    }
    if !channel.enabled {
        return Err("QQ 官方机器人渠道未启用".to_string());
    }
    channel.credentials = remote_im_effective_credentials(state, &channel)?;
    let manager = qq_official_manager();
    let summary = qq_official_sync_guild_contacts(state, &channel, &manager).await?;
    let contacts = offload_blocking("qq_official_count_groups", {
        let state = state.clone();
        let channel_id = channel.id.clone();
        move || Ok::<_, String>(state_service_list_remote_im_contacts(&state, None)?
            .into_iter().filter(|c| c.channel_id == channel_id && c.remote_contact_type == "group").count())
    }).await?;
    Ok(QqOfficialSyncContactsResult {
        channel_id: channel.id,
        total_guilds: summary.total_guilds,
        created_contacts: summary.created_contacts,
        existing_contacts: summary.existing_contacts,
        failed_contacts: summary.failed_contacts,
        groups: contacts,
    })
}

/// 同步机器人已加入的频道为「guild 类型联系人 + 独立会话」。
///
/// 只拉列表并建联系人与会话，不伪造入站消息、不写 `last_message_at`、不改任何开关。
pub(crate) async fn qq_official_sync_guild_contacts(
    state: &AppState,
    channel: &RemoteImChannelConfig,
    manager: &std::sync::Arc<QqOfficialManager>,
) -> Result<QqOfficialGuildSyncSummary, String> {
    let credentials = QqOfficialCredentials::from_value(&channel.credentials);
    let access_token = manager.access_token(channel).await?;
    let guilds = qq_official_fetch_joined_guilds(&credentials, &access_token).await?;
    Ok(qq_official_apply_guild_contacts(state, channel, guilds).await)
}

/// 登录 READY 后异步触发频道同步；结果写进渠道日志，不阻塞网关事件循环。
pub(crate) fn qq_official_spawn_guild_sync(
    state: AppState,
    channel: RemoteImChannelConfig,
    manager: std::sync::Arc<QqOfficialManager>,
) {
    tauri::async_runtime::spawn(async move {
        let channel_id = channel.id.clone();
        match qq_official_sync_guild_contacts(&state, &channel, &manager).await {
            Ok(summary) => {
                manager
                    .add_log(
                        &channel_id,
                        "info",
                        &format!(
                            "[远程IM] QQ官方机器人 频道同步完成 共={} 新建联系人={} 复用={} 失败={}",
                            summary.total_guilds,
                            summary.created_contacts,
                            summary.existing_contacts,
                            summary.failed_contacts
                        ),
                    )
                    .await;
            }
            Err(err) => {
                manager
                    .add_log(
                        &channel_id,
                        "warn",
                        &format!("[远程IM] QQ官方机器人 频道同步失败 原因={err}"),
                    )
                    .await;
            }
        }
    });
}

// ==================== QQ 官方机器人：子频道与场景状态 ====================

/// 子频道列表是只读元数据，显式限时，避免慢接口拖住设置页。
const QQ_OFFICIAL_GUILD_BOARDS_TIMEOUT_MS: u64 = 10_000;

/// QQ 频道子频道条目；`kind` 为频道类型，`0` 表示文字子频道。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QqOfficialGuildBoard {
    id: String,
    name: String,
    kind: i64,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QqOfficialListGuildBoardsInput {
    contact_id: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QqOfficialSceneStatusInput {
    channel_id: String,
}

/// 解析 `GET /guilds/{guild_id}/channels` 响应：兼容裸数组与 `{ "channels": [...] }`。
///
/// 缺 id 或重复 id 的条目跳过；保留 `kind`（官方 `type` 字段，`0` 为文字子频道）。
fn qq_official_parse_guild_boards(
    body: &Value,
) -> Result<Vec<QqOfficialGuildBoard>, QqOfficialCommandError> {
    let items = match body {
        Value::Array(items) => items.as_slice(),
        Value::Object(map) => map
            .get("channels")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .ok_or_else(|| QqOfficialCommandError::Remote {
                status: None,
                detail: format!("QQ 子频道列表响应格式不符: {body}"),
            })?,
        _ => {
            return Err(QqOfficialCommandError::Remote {
                status: None,
                detail: format!("QQ 子频道列表响应格式不符: {body}"),
            });
        }
    };
    let mut boards = Vec::with_capacity(items.len());
    let mut seen_ids = std::collections::HashSet::new();
    for item in items {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if id.is_empty() || !seen_ids.insert(id.to_string()) {
            continue;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let kind = item
            .get("type")
            .or_else(|| item.get("kind"))
            .and_then(qq_official_json_i64)
            .unwrap_or(0);
        boards.push(QqOfficialGuildBoard {
            id: id.to_string(),
            name: name.to_string(),
            kind,
        });
    }
    Ok(boards)
}

/// 子频道列表地址；guild_id 只允许安全字符，避免拼接出越界路径。
fn qq_official_guild_boards_url(
    base_url: &str,
    guild_id: &str,
) -> Result<String, QqOfficialCommandError> {
    let guild_id = qq_query_id(guild_id.trim())
        .map_err(|detail| QqOfficialCommandError::InvalidInput { detail })?;
    Ok(format!("{base_url}/guilds/{guild_id}/channels"))
}

/// 只读请求某 guild 的子频道列表（带显式超时上限）。
async fn qq_official_request_guild_boards(
    client: &reqwest::Client,
    base: &str,
    access_token: &str,
    guild_id: &str,
) -> Result<Vec<QqOfficialGuildBoard>, QqOfficialCommandError> {
    let url = qq_official_guild_boards_url(base, guild_id)?;
    let response = client
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("QQBot {access_token}"),
        )
        .timeout(std::time::Duration::from_millis(
            QQ_OFFICIAL_GUILD_BOARDS_TIMEOUT_MS,
        ))
        .send()
        .await
        .map_err(|err| {
            if err.is_timeout() {
                QqOfficialCommandError::Timeout {
                    timeout_ms: QQ_OFFICIAL_GUILD_BOARDS_TIMEOUT_MS,
                    detail: format!(
                        "请求 QQ 子频道列表超时（{}ms）",
                        QQ_OFFICIAL_GUILD_BOARDS_TIMEOUT_MS
                    ),
                }
            } else {
                QqOfficialCommandError::Remote {
                    status: None,
                    detail: format!("请求 QQ 子频道列表失败: {}", err.without_url()),
                }
            }
        })?;
    let status = response.status();
    let body = response
        .json::<Value>()
        .await
        .map_err(|err| QqOfficialCommandError::Remote {
            status: Some(status.as_u16()),
            detail: format!("解析 QQ 子频道列表响应失败: {}", err.without_url()),
        })?;
    if !status.is_success() {
        return Err(QqOfficialCommandError::Remote {
            status: Some(status.as_u16()),
            detail: format!("请求 QQ 子频道列表失败: HTTP {status}, body={body}"),
        });
    }
    qq_official_parse_guild_boards(&body).map_err(|err| match err {
        // 已拿到 HTTP 状态码时补进字段，区别于完全没收到响应的情况。
        QqOfficialCommandError::Remote { detail, .. } => QqOfficialCommandError::Remote {
            status: Some(status.as_u16()),
            detail,
        },
        other => other,
    })
}

/// 只读列出当前 QQ 频道联系人所属 guild 的子频道。
#[tauri::command]
async fn qq_official_list_guild_boards(
    state: tauri::State<'_, AppState>,
    input: QqOfficialListGuildBoardsInput,
) -> Result<Vec<QqOfficialGuildBoard>, QqOfficialCommandError> {
    qq_official_list_guild_boards_core(&state, input).await
}

/// Web/VS Code 桥入口：保持 `Result<_, String>` 边界，错误分类只走结构化 core。
pub(crate) async fn qq_official_list_guild_boards_inner(
    state: &AppState,
    input: QqOfficialListGuildBoardsInput,
) -> Result<Vec<QqOfficialGuildBoard>, String> {
    qq_official_list_guild_boards_core(state, input)
        .await
        .map_err(|err| err.message())
}

async fn qq_official_list_guild_boards_core(
    state: &AppState,
    input: QqOfficialListGuildBoardsInput,
) -> Result<Vec<QqOfficialGuildBoard>, QqOfficialCommandError> {
    let contact_id = input.contact_id.trim().to_string();
    if contact_id.is_empty() {
        return Err(QqOfficialCommandError::InvalidInput {
            detail: "联系人 ID 不能为空".to_string(),
        });
    }
    let state_for_lookup = state.clone();
    let (guild_id, channel) =
        offload_blocking_with_error("qq_official_list_guild_boards", move || {
            let config = state_read_config_cached(&state_for_lookup).map_err(|detail| {
                QqOfficialCommandError::Unavailable { detail }
            })?;
            let contact = state_service_get_remote_im_contact(&state_for_lookup, &contact_id)
                .map_err(|detail| QqOfficialCommandError::Unavailable { detail })?
                .ok_or_else(|| QqOfficialCommandError::NotFound {
                    detail: "联系人不存在".to_string(),
                })?;
            if contact.platform != RemoteImPlatform::QqOfficial {
                return Err(QqOfficialCommandError::InvalidInput {
                    detail: "该联系人不是 QQ 官方机器人联系人".to_string(),
                });
            }
            if contact.remote_contact_type != "guild" {
                return Err(QqOfficialCommandError::InvalidInput {
                    detail: "只有 QQ 频道联系人可以列出子频道".to_string(),
                });
            }
            let guild_id = qq_query_id(contact.remote_contact_id.trim())
                .map_err(|detail| QqOfficialCommandError::InvalidInput { detail })?
                .to_string();
            let mut channel = remote_im_channel_by_id(&config, &contact.channel_id)
                .cloned()
                .ok_or_else(|| QqOfficialCommandError::NotFound {
                    detail: "QQ 官方机器人渠道不存在".to_string(),
                })?;
            if channel.platform != RemoteImPlatform::QqOfficial {
                return Err(QqOfficialCommandError::InvalidInput {
                    detail: "该渠道不是 QQ 官方机器人".to_string(),
                });
            }
            channel.credentials = remote_im_effective_credentials(&state_for_lookup, &channel)
                .map_err(|detail| QqOfficialCommandError::Unavailable { detail })?;
            Ok::<_, QqOfficialCommandError>((guild_id, channel))
        })
        .await?;
    let credentials = QqOfficialCredentials::from_value(&channel.credentials);
    if credentials.normalized_app_id().is_empty()
        || credentials.normalized_app_secret().is_empty()
    {
        return Err(QqOfficialCommandError::Unavailable {
            detail: "QQ 官方机器人渠道缺少 appId/appSecret".to_string(),
        });
    }
    let manager = qq_official_manager();
    let access_token = manager
        .access_token(&channel)
        .await
        .map_err(|detail| QqOfficialCommandError::Remote {
            status: None,
            detail,
        })?;
    let client = qq_official_build_http_client(&credentials)
        .map_err(|detail| QqOfficialCommandError::Internal { detail })?;
    qq_official_request_guild_boards(&client, credentials.api_base_url(), &access_token, &guild_id).await
}

/// 当前渠道的实际场景能力（频道订阅档 + 是否观察到普通群消息），只读。
#[tauri::command]
async fn qq_official_scene_status(
    input: QqOfficialSceneStatusInput,
) -> Result<QqOfficialSceneStatus, QqOfficialCommandError> {
    qq_official_scene_status_core(input).await
}

/// Web/VS Code 桥入口：保持 `Result<_, String>` 边界，错误分类只走结构化 core。
pub(crate) async fn qq_official_scene_status_inner(
    input: QqOfficialSceneStatusInput,
) -> Result<QqOfficialSceneStatus, String> {
    qq_official_scene_status_core(input)
        .await
        .map_err(|err| err.message())
}

async fn qq_official_scene_status_core(
    input: QqOfficialSceneStatusInput,
) -> Result<QqOfficialSceneStatus, QqOfficialCommandError> {
    let channel_id = input.channel_id.trim();
    if channel_id.is_empty() {
        return Err(QqOfficialCommandError::InvalidInput {
            detail: "渠道 ID 不能为空".to_string(),
        });
    }
    Ok(qq_official_manager().scene_status(channel_id).await)
}

#[cfg(test)]
mod qq_official_guild_sync_tests {
    use super::*;
    use serde_json::json;

    fn guild_sync_test_state() -> AppState {
        let root = std::env::temp_dir().join(format!("eca-qq-guild-sync-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create temp test root");
        std::fs::create_dir_all(root.join("llm-workspace")).expect("create temp llm workspace");
        let state = AppState {
            config_path: root.join("app_config.json"),
            data_path: root.join("config_mark"),
            llm_workspace_path: root.join("llm-workspace"),
            ..AppState::default()
        };
        let mut api = ApiConfig::default();
        api.id = "api-a".to_string();
        api.enable_text = true;
        api.model = "gpt-4o-mini".to_string();
        let config = AppConfig {
            // 同步时按真实渠道解析场景负责人，夹具也要先持久化机器人配置。
            remote_im_channels: ["channel-qq", "channel-qq-a", "channel-qq-b"]
                .into_iter()
                .map(guild_sync_test_channel)
                .collect(),
            api_configs: vec![api],
            expert_api_config_id: "api-a".to_string(),
            ..AppConfig::default()
        };
        write_config(&state.config_path, &config).expect("write config");
        state_write_agents_cached(
            &state,
            &[
                AgentProfile {
                    id: DEFAULT_AGENT_ID.to_string(),
                    name: "主助理".to_string(),
                    created_at: now_iso(),
                    updated_at: now_iso(),
                    ..AgentProfile::default()
                },
                default_user_persona(),
            ],
        )
        .expect("write agents");
        state
    }

    fn guild_sync_test_channel(channel_id: &str) -> RemoteImChannelConfig {
        serde_json::from_value(json!({
            "id": channel_id,
            "name": "QQ 官方机器人",
            "platform": "qq_official",
            "enabled": true,
            "credentials": { "appId": "1", "appSecret": "s", "sandbox": true },
        }))
        .expect("构造渠道失败")
    }

    fn test_guild(id: &str, name: &str) -> QqOfficialGuildInfo {
        QqOfficialGuildInfo {
            id: id.to_string(),
            name: name.to_string(),
        }
    }

    #[test]
    fn parse_guild_page_should_accept_array_and_wrapped_shape() {
        let bare = json!([
            { "id": "guild-a", "name": "频道甲" },
            { "name": "缺 id 的条目" },
            { "id": "  ", "name": "空白 id" },
        ]);
        let parsed = qq_official_parse_guild_page(&bare).expect("解析裸数组");
        assert_eq!(parsed.guilds, vec![test_guild("guild-a", "频道甲")]);
        assert_eq!(parsed.raw_item_count, 3);

        let wrapped = json!({ "guilds": [{ "id": "guild-b", "name": "频道乙" }] });
        let parsed = qq_official_parse_guild_page(&wrapped).expect("解析包裹结构");
        assert_eq!(parsed.guilds, vec![test_guild("guild-b", "频道乙")]);
        assert_eq!(parsed.raw_item_count, 1);

        assert!(qq_official_parse_guild_page(&json!({ "items": [] })).is_err());
        assert!(qq_official_parse_guild_page(&json!("bad")).is_err());
    }

    #[test]
    fn next_guild_cursor_should_only_advance_on_full_page() {
        let full_guilds: Vec<QqOfficialGuildInfo> = (0..QQ_OFFICIAL_GUILD_PAGE_LIMIT)
            .map(|index| test_guild(&format!("guild-{index}"), "频道"))
            .collect();
        let full_page = QqOfficialGuildPage {
            guilds: full_guilds.clone(),
            raw_item_count: QQ_OFFICIAL_GUILD_PAGE_LIMIT,
        };
        assert_eq!(
            qq_official_next_guild_cursor(&full_page),
            Some(format!("guild-{}", QQ_OFFICIAL_GUILD_PAGE_LIMIT - 1))
        );

        let short_page = QqOfficialGuildPage {
            guilds: full_guilds[..QQ_OFFICIAL_GUILD_PAGE_LIMIT - 1].to_vec(),
            raw_item_count: QQ_OFFICIAL_GUILD_PAGE_LIMIT - 1,
        };
        assert_eq!(qq_official_next_guild_cursor(&short_page), None);
        let empty_page = QqOfficialGuildPage {
            guilds: Vec::new(),
            raw_item_count: 0,
        };
        assert_eq!(qq_official_next_guild_cursor(&empty_page), None);

        let mut blank_tail = full_page.clone();
        blank_tail.guilds.last_mut().expect("tail").id = String::new();
        assert_eq!(qq_official_next_guild_cursor(&blank_tail), None);

        // 满页原始 100 条但其中含缺 id 条目：有效条目不足 100，仍应按满页继续翻页。
        let mut skipped_item = full_page.clone();
        skipped_item.guilds.truncate(QQ_OFFICIAL_GUILD_PAGE_LIMIT - 1);
        assert_eq!(
            qq_official_next_guild_cursor(&skipped_item),
            Some(format!("guild-{}", QQ_OFFICIAL_GUILD_PAGE_LIMIT - 2))
        );
    }

    #[tokio::test]
    async fn sync_guild_contacts_should_create_once_and_reuse_on_repeat() {
        let state = guild_sync_test_state();
        let channel = guild_sync_test_channel("channel-qq");
        let guilds = vec![
            test_guild("guild-a", "频道甲"),
            test_guild("guild-b", "频道乙"),
        ];

        let first = qq_official_apply_guild_contacts(&state, &channel, guilds.clone()).await;
        assert_eq!(
            first,
            QqOfficialGuildSyncSummary {
                total_guilds: 2,
                created_contacts: 2,
                existing_contacts: 0,
                failed_contacts: 0,
            }
        );
        let contacts = state_service_list_remote_im_contacts(&state, Some("channel-qq"))
            .expect("列出联系人");
        assert_eq!(contacts.len(), 2);

        let contact_a = state_service_find_remote_im_contact_by_identity(
            &state,
            "channel-qq",
            "guild",
            "guild-a",
        )
        .expect("按身份查询")
        .expect("频道甲联系人已建");
        assert_eq!(contact_a.remote_contact_type, "guild");
        assert_eq!(contact_a.remote_contact_id, "guild-a");
        assert_eq!(contact_a.remote_contact_name, "频道甲");
        assert_eq!(contact_a.route_mode, "dedicated_contact_conversation");
        // 开关与激活策略保持默认，不因同步而放开
        assert!(!contact_a.allow_send);
        assert!(!contact_a.allow_send_files);
        assert!(!contact_a.allow_receive);
        assert_eq!(contact_a.activation_mode, "never");
        // 不伪造入站消息
        assert!(contact_a.last_message_at.is_none());
        let conversation_a = contact_a
            .bound_conversation_id
            .clone()
            .expect("联系人已绑定独立会话");
        assert!(!conversation_a.is_empty());
        conversation_service_v2()
            .get_conversation_meta(&state, &conversation_a)
            .expect("独立会话已创建");

        let second = qq_official_apply_guild_contacts(&state, &channel, guilds).await;
        assert_eq!(
            second,
            QqOfficialGuildSyncSummary {
                total_guilds: 2,
                created_contacts: 0,
                existing_contacts: 2,
                failed_contacts: 0,
            }
        );
        let contacts_after = state_service_list_remote_im_contacts(&state, Some("channel-qq"))
            .expect("列出联系人");
        assert_eq!(contacts_after.len(), 2);
        let contact_a_again = state_service_find_remote_im_contact_by_identity(
            &state,
            "channel-qq",
            "guild",
            "guild-a",
        )
        .expect("按身份查询")
        .expect("频道甲联系人仍在");
        assert_eq!(contact_a_again.id, contact_a.id);
        assert_eq!(
            contact_a_again.bound_conversation_id.as_deref(),
            Some(conversation_a.as_str())
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn sync_guild_contacts_should_only_create_newly_joined_guild() {
        let state = guild_sync_test_state();
        let channel = guild_sync_test_channel("channel-qq");

        qq_official_apply_guild_contacts(&state, &channel, vec![test_guild("guild-a", "频道甲")])
            .await;
        let summary = qq_official_apply_guild_contacts(
            &state,
            &channel,
            vec![
                test_guild("guild-a", "频道甲"),
                test_guild("guild-c", "频道丙"),
            ],
        )
        .await;
        assert_eq!(
            summary,
            QqOfficialGuildSyncSummary {
                total_guilds: 2,
                created_contacts: 1,
                existing_contacts: 1,
                failed_contacts: 0,
            }
        );
        let contacts = state_service_list_remote_im_contacts(&state, Some("channel-qq"))
            .expect("列出联系人");
        assert_eq!(contacts.len(), 2);
        assert!(state_service_find_remote_im_contact_by_identity(
            &state,
            "channel-qq",
            "guild",
            "guild-c",
        )
        .expect("按身份查询")
        .is_some());

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn sync_guild_contacts_should_keep_channels_isolated_for_same_guild() {
        let state = guild_sync_test_state();
        let channel_a = guild_sync_test_channel("channel-qq-a");
        let channel_b = guild_sync_test_channel("channel-qq-b");

        qq_official_apply_guild_contacts(&state, &channel_a, vec![test_guild("guild-a", "频道甲")])
            .await;
        qq_official_apply_guild_contacts(&state, &channel_b, vec![test_guild("guild-a", "频道甲")])
            .await;

        let contact_a = state_service_find_remote_im_contact_by_identity(
            &state,
            "channel-qq-a",
            "guild",
            "guild-a",
        )
        .expect("按身份查询")
        .expect("渠道 A 联系人");
        let contact_b = state_service_find_remote_im_contact_by_identity(
            &state,
            "channel-qq-b",
            "guild",
            "guild-a",
        )
        .expect("按身份查询")
        .expect("渠道 B 联系人");
        assert_ne!(contact_a.id, contact_b.id);
        assert_ne!(
            contact_a.bound_conversation_id,
            contact_b.bound_conversation_id,
            "不同渠道的同一频道必须各自独立会话"
        );

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }

    #[tokio::test]
    async fn sync_guild_contacts_should_preserve_manual_switches_and_refresh_name() {
        let state = guild_sync_test_state();
        let channel = guild_sync_test_channel("channel-qq");

        qq_official_apply_guild_contacts(&state, &channel, vec![test_guild("guild-a", "频道甲")])
            .await;
        let mut contact = state_service_find_remote_im_contact_by_identity(
            &state,
            "channel-qq",
            "guild",
            "guild-a",
        )
        .expect("按身份查询")
        .expect("频道甲联系人");
        let conversation_id = contact.bound_conversation_id.clone();
        contact.allow_send = true;
        contact.allow_receive = true;
        contact.activation_mode = "keyword".to_string();
        contact.activation_keywords = vec!["派".to_string()];
        state_service_upsert_remote_im_contact(&state, &contact).expect("写入手动改过的开关");

        let summary = qq_official_apply_guild_contacts(
            &state,
            &channel,
            vec![test_guild("guild-a", "频道甲改名")],
        )
        .await;
        assert_eq!(
            summary,
            QqOfficialGuildSyncSummary {
                total_guilds: 1,
                created_contacts: 0,
                existing_contacts: 1,
                failed_contacts: 0,
            }
        );
        let refreshed = state_service_find_remote_im_contact_by_identity(
            &state,
            "channel-qq",
            "guild",
            "guild-a",
        )
        .expect("按身份查询")
        .expect("频道甲联系人");
        assert_eq!(refreshed.id, contact.id);
        assert_eq!(refreshed.remote_contact_name, "频道甲改名");
        assert!(refreshed.allow_send);
        assert!(refreshed.allow_receive);
        assert_eq!(refreshed.activation_mode, "keyword");
        assert_eq!(refreshed.activation_keywords, vec!["派".to_string()]);
        assert_eq!(refreshed.bound_conversation_id, conversation_id);

        let _ = std::fs::remove_dir_all(app_root_from_data_path(&state.data_path));
    }
}
