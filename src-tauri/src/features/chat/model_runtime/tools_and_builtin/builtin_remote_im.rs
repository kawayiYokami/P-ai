fn qq_bound_tool(platform: &RemoteImPlatform, kind: &str) -> Option<&'static str> {
    match (platform, kind) {
        (RemoteImPlatform::QqOfficial, "group") => Some("qq_group"),
        (RemoteImPlatform::QqOfficial, "guild") => Some("qq_channel"),
        _ => None,
    }
}

fn qq_enabled_tool(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
) -> Option<&'static str> {
    if qq_contact_tool_access(channel, contact) == QqToolAccess::Off {
        return None;
    }
    qq_bound_tool(&channel.platform, &contact.remote_contact_type)
}

fn remote_im_contact_file_tool_enabled(
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
) -> bool {
    if channel.platform == RemoteImPlatform::QqOfficial {
        qq_contact_files_allowed(channel, contact)
    } else {
        contact.allow_send && contact.allow_send_files
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QqQueryArgs {
    #[serde(rename = "boardId")]
    board_id: Option<String>,
    action: String,
    method: Option<String>,
    path: Option<String>,
    query: Option<serde_json::Map<String, Value>>,
    body: Option<serde_json::Map<String, Value>>,
}

macro_rules! qq_query_tool {
    ($ty:ident, $name:literal, $description:literal, [$($action:literal),+]) => {
        #[derive(Debug, Clone)]
        struct $ty {
            app_state: AppState,
            session_id: String,
            turn: RemoteImToolTurn,
        }
        impl RuntimeToolMetadata for $ty {
            fn provider_tool_definition(&self) -> ProviderToolDefinition {
                let mut schema = serde_json::json!({
                    "type":"object", "additionalProperties":false,
                    "properties":{"action":{"type":"string", "enum":["api", $($action),+]},
                        "method":{"type":"string","enum":["GET","POST","PUT","PATCH","DELETE"]},
                        "path":{"type":"string","description":"api 必填，相对路径，不含目标 ID 前缀、域名或 ? 参数"},
                        "query":{"type":"object","description":"URL 查询参数，如分页 after、limit"},
                        "body":{"type":"object","description":"写操作的 JSON 请求体。仅限本机频道对话。"}
                    },
                    "required":["action"]
                });
                if $name == "qq_channel" {
                    schema["properties"]["boardId"] = serde_json::json!({"type":"string","description":"本机操作板块必填，取自 get_guild_channel_list 的 id，不拼进 path。"});
                }
                ProviderToolDefinition::new($name, $description, schema)
            }
        }
        impl RuntimeValueTool for $ty {
            const NAME: &'static str = $name;
            type Args = QqQueryArgs;
            type Error = ToolInvokeError;
            fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
                Box::pin(async move {
                    qq_bound_query(&self.app_state, &self.session_id, &self.turn, $name, args)
                        .await.map_err(ToolInvokeError::from)
                })
            }
        }
    };
}

qq_query_tool!(BuiltinQqGroupTool, "qq_group",
    "只查询本轮 QQ 群，不代发消息。api 使用机器人 OpenAPI，例如 GET members/{member_openid}，公告用 announces；相对当前群根路径。快捷查询：info 群资料、bot_state 机器人权限、announces 群公告、members 首批成员。部分接口需平台授权，拒绝时不要重试。",
    ["info", "bot_state", "announces", "members"]);
qq_query_tool!(BuiltinQqChannelTool, "qq_channel",
    "本机管理当前 QQ 频道。get_guild_info 查频道，get_guild_member_list 查成员，roles 查身份组。先用 get_guild_channel_list 取板块 id，作为 boardId 单独传入。channel 查板块。api 路径：GET channel/threads 或 channel/threads/{帖子ID}、channel/schedules；PUT channel/threads 发帖（title、content、format），POST channel/threads/{帖子ID}/comment 回帖（thread_author、content），DELETE channel/threads/{帖子ID} 删帖，POST channel/messages 发文字（content）。频道管理无需 boardId，使用 guild/roles、guild/members/{用户ID}、guild/mute 等。仅按本机用户指令写入。",
    ["channel", "get_guild_info", "get_guild_channel_list", "get_guild_member_list", "roles"]);

/// 远程只展示能直接执行的查询，不复用含管理动作和写入参数的本机定义。
fn qq_remote_channel_definition() -> ProviderToolDefinition {
    ProviderToolDefinition::new(
        "qq_channel",
        "只读查询本轮 QQ 频道（get_guild_info）和来源板块（channel）。查板块日程或帖子用 api，如 GET channel/schedules 或 channel/threads，可追加一段条目 ID。不能查询其他板块、管理频道或代发消息。",
        serde_json::json!({
            "type": "object", "additionalProperties": false,
            "properties": {
                "action": {"type":"string", "enum":["get_guild_info", "channel", "api"]},
                "method": {"type":"string", "enum":["GET"]},
                "path": {"type":"string", "description":"仅 api 必填，不含目标 ID 前缀、域名或 ? 参数"},
                "query": {"type":"object", "description":"仅分页 after、before、limit 与时间 start_timestamp、end_timestamp"}
            },
            "required": ["action"]
        }),
    )
}

fn qq_query_id(id: &str) -> Result<&str, String> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
        return Err("QQ 会话标识无效".to_string());
    }
    Ok(id)
}

// 参考 tencent-connect/openclaw-qqbot 的 qqbot_platform_api，目标前缀由绑定生成。
fn qq_api_path(name: &str, id: &str, guild: Option<&str>, path: &str) -> Result<String, String> {
    for segment in path.split('/') { qq_query_id(segment)?; }
    match name {
        "qq_group" => Ok(format!("/v2/groups/{id}/{path}")),
        "qq_channel" => {
            let (root, rest) = path.split_once('/').unwrap_or((path, ""));
            let base = match root {
                "channel" => format!("/channels/{id}"),
                "guild" => format!("/guilds/{}", qq_query_id(guild.unwrap_or_default())?),
                _ => return Err("频道路径须以 guild 或 channel 开头".into()),
            };
            Ok(if rest.is_empty() { base } else { format!("{base}/{rest}") })
        }
        _ => Err("不支持的 QQ 会话".into()),
    }
}

fn qq_api_response(status: reqwest::StatusCode, bytes: &[u8]) -> Result<Value, String> {
    if status.is_success() && bytes.is_empty() { return Ok(serde_json::json!({"status":status.as_u16()})); }
    let body: Value = serde_json::from_slice(bytes).map_err(|_| format!("QQ 返回非 JSON 响应：{status}"))?;
    let code = body.get("err_code").or_else(|| body.get("code")).filter(|v| !v.is_null());
    if !status.is_success() || code.is_some_and(|c| c != 0 && c != "0") {
        return Err(format!("QQ 请求失败：HTTP {status}，错误码 {}，{}", code.unwrap_or(&Value::Null), body["message"]));
    }
    Ok(body)
}

/// 快捷动作先转换成相对路径，再与 api 共用同一张允许清单。
fn qq_authorized_path(
    target: &RemoteImToolTarget,
    name: &str,
    args: &QqQueryArgs,
) -> Result<String, String> {
    let RemoteImToolTarget {
        channel,
        contact,
        source,
        ..
    } = target;
    if qq_enabled_tool(channel, contact) != Some(name) {
        return Err("当前 QQ 会话未授权该工具".into());
    }
    let method = args.method.as_deref().unwrap_or("GET");
    let write = method != "GET";
    let local = source.is_none() && contact.remote_contact_type == "guild";
    if write && !local {
        return Err("只有本机频道对话可以修改 QQ 数据".into());
    }
    let relative = match (name, args.action.as_str()) {
        (_, "api") => args.path.as_deref().ok_or("api 缺少 path")?,
        _ if write || args.path.is_some() => return Err("指定路径或修改数据请使用 api".into()),
        ("qq_group", action @ ("info" | "announces" | "members" | "bot_state")) => action,
        ("qq_channel", "channel") => "channel",
        ("qq_channel", "get_guild_info") => "guild",
        ("qq_channel", "get_guild_channel_list") => "guild/channels",
        ("qq_channel", "get_guild_member_list") => "guild/members",
        ("qq_channel", "roles") => "guild/roles",
        _ => return Err("不支持的 QQ 操作".into()),
    };
    // 不转发任意路径、嵌套对象或目标参数，避免代发、代选板块或跨群。
    let segments = relative.split('/').collect::<Vec<_>>();
    let board_path = segments.first() == Some(&"channel");
    if args.board_id.is_some() && !(local && board_path) {
        return Err("只有本机板块操作可以指定 boardId".into());
    }
    let allowed_body: &[&str] = match (name, method, segments.as_slice()) {
        ("qq_group", "GET", ["info" | "announces" | "members" | "bot_state"] | ["members", _]) => {
            &[]
        }
        (
            "qq_channel",
            "GET",
            ["guild"]
            | ["channel"]
            | ["channel", "schedules" | "threads"]
            | ["channel", "schedules" | "threads", _],
        ) => &[],
        (
            "qq_channel",
            "GET",
            ["guild", "channels" | "members" | "roles"] | ["guild", "members", _],
        ) if local => &[],
        ("qq_channel", "PUT", ["channel", "threads"]) => &["title", "content", "format"],
        ("qq_channel", "DELETE", ["channel", "threads", _]) => &[],
        ("qq_channel", "POST", ["channel", "threads", _, "comment"]) => {
            &["thread_author", "content", "thread_create_time", "image"]
        }
        ("qq_channel", "POST", ["channel", "messages"]) => &["content"],
        ("qq_channel", "GET" | "DELETE", ["channel", "messages", _]) if local => &[],
        ("qq_channel", "POST", ["guild", "roles"])
        | ("qq_channel", "PATCH", ["guild", "roles", _]) => &["name", "color", "hoist"],
        ("qq_channel", "DELETE", ["guild", "roles", _]) => &[],
        ("qq_channel", "PUT" | "DELETE", ["guild", "members", _, "roles", _]) => &[],
        ("qq_channel", "DELETE", ["guild", "members", _]) => {
            &["add_blacklist", "delete_history_msg_days"]
        }
        ("qq_channel", "PATCH", ["guild", "mute"] | ["guild", "members", _, "mute"]) => {
            &["mute_end_timestamp", "mute_seconds"]
        }
        _ => return Err("该接口不在本轮 QQ 权限范围内，不能代发消息或操作其他板块".into()),
    };
    if let Some(query) = &args.query {
        if query.iter().any(|(key, value)| {
            write
                || !matches!(
                    key.as_str(),
                    "after" | "before" | "limit" | "start_timestamp" | "end_timestamp"
                )
                || !(value.is_string() || value.is_number())
        }) {
            return Err("QQ 查询只接受分页和时间参数".into());
        }
    }
    if let Some(body) = &args.body {
        if !write
            || body.iter().any(|(key, value)| {
                !allowed_body.contains(&key.as_str())
                    || !(value.is_string() || value.is_number() || value.is_boolean())
            })
        {
            return Err("当前接口不支持这些 QQ 请求字段".into());
        }
    }
    let id = qq_query_id(&contact.remote_contact_id)?;
    let board = if local && board_path {
        qq_query_id(args.board_id.as_deref().ok_or("先用 get_guild_channel_list 选取板块，再单独传 boardId")?)?
    } else if board_path {
        let board = source
            .as_ref()
            .and_then(|s| s.qq_board_id.as_deref())
            .ok_or("缺少本轮来源板块")?;
        if !qq_board_allowed(channel, contact, board) {
            return Err("本轮来源板块已停止接管".into());
        }
        qq_query_id(board)?
    } else {
        id
    };
    qq_api_path(name, board, Some(id), relative)
}

fn qq_require_guild_board(boards: &[QqOfficialGuildBoard], id: &str) -> Result<(), String> {
    if boards.iter().any(|board| board.id == id) { return Ok(()); }
    Err("该板块不在当前频道可见列表中，请重新查询 get_guild_channel_list".into())
}

async fn qq_bound_query(
    state: &AppState,
    session: &str,
    turn: &RemoteImToolTurn,
    name: &str,
    mut args: QqQueryArgs,
) -> Result<Value, String> {
    let target = qq_load_query_target(state, session, turn).await?;
    turn.check_target(&target)?;
    if args.action == "get_guild_member_list" {
        args.query
            .get_or_insert_with(Default::default)
            .entry("limit")
            .or_insert(Value::from(30));
    }
    let path = qq_authorized_path(&target, name, &args)?;
    let token = qq_official_manager().access_token(&target.channel).await?;
    let credentials = QqOfficialCredentials::from_value(&target.channel.credentials);
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_millis(
            credentials.normalized_api_timeout_ms(),
        ))
        .build()
        .map_err(|e| e.to_string())?;
    let endpoint = QqBoundEndpoint { client: &client, base: credentials.api_base_url(), token: &token };
    endpoint.execute(&target, name, &args, &path, qq_load_query_target(state, session, turn)).await
}

struct QqBoundEndpoint<'a> {
    client: &'a reqwest::Client,
    base: &'a str,
    token: &'a str,
}

impl QqBoundEndpoint<'_> {
    async fn execute(
        &self,
        target: &RemoteImToolTarget,
        name: &str,
        args: &QqQueryArgs,
        path: &str,
        reload: impl std::future::Future<Output = Result<RemoteImToolTarget, String>>,
    ) -> Result<Value, String> {
        if let Some(board) = args.board_id.as_deref() {
            let boards = qq_official_request_guild_boards(self.client, self.base, self.token, &target.contact.remote_contact_id)
                .await.map_err(|err| err.message())?;
            qq_require_guild_board(&boards, board)?;
        }
        // 取令牌和校验归属期间可能撤权或切换轮次，发请求前重新核对。
        let latest = reload.await?;
        target.check_same_qq_turn(&latest)?;
        if qq_authorized_path(&latest, name, args)? != path {
            return Err("QQ 操作目标已变更".into());
        }
        let method = reqwest::Method::from_bytes(args.method.as_deref().unwrap_or("GET").as_bytes())
            .map_err(|_| "不支持的 QQ 请求方法")?;
        let token = self.token;
        let mut request = self.client.request(method, format!("{}{path}", self.base));
        if let Some(query) = &args.query {
            request = request.query(query);
        }
        if let Some(body) = &args.body {
            request = request.json(body);
        }
        let response = request
            .header(reqwest::header::AUTHORIZATION, format!("QQBot {token}"))
            .send()
            .await
            .map_err(|e| format!("QQ 请求未得到确认：{}", e.without_url()))?;
        let status = response.status();
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        qq_api_response(status, &bytes)
    }
}

#[cfg(test)]
#[test]
fn qq_official_gateway_routes_and_responses() {
    assert_eq!(qq_api_path("qq_group", "A", None, "members/B").unwrap(), "/v2/groups/A/members/B");
    assert_eq!(qq_api_path("qq_channel", "1", Some("2"), "guild/roles").unwrap(), "/guilds/2/roles");
    assert_eq!(qq_api_path("qq_channel", "1", None, "channel/threads").unwrap(), "/channels/1/threads");
    for bad in ["../groups/B", "/guilds/2", "members/%2e%2e", "https://example.org", "info?x=y"] {
        assert!(qq_api_path("qq_group", "A", None, bad).is_err());
    }
    assert!(qq_api_path("qq_channel", "1", None, "guild/roles").is_err());
    assert!(qq_api_response(reqwest::StatusCode::NO_CONTENT, b"").is_ok());
    assert!(qq_api_response(reqwest::StatusCode::OK, br#"{"code":11241}"#).is_err());
    assert!(qq_api_response(reqwest::StatusCode::FORBIDDEN, b"").is_err());
}

#[cfg(test)]
#[test]
fn qq_official_tools_follow_only_bound_scope() {
    for (platform, kind, expected) in [
        (RemoteImPlatform::QqOfficial, "group", Some("qq_group")),
        (RemoteImPlatform::QqOfficial, "guild", Some("qq_channel")),
        (RemoteImPlatform::QqOfficial, "channel", None),
        (RemoteImPlatform::QqOfficial, "private", None),
        (RemoteImPlatform::OnebotV11, "group", None),
        (RemoteImPlatform::Feishu, "channel", None),
    ] {
        let policy = RuntimeToolPolicy { qq_tool: qq_bound_tool(&platform, kind), ..Default::default() };
        for name in ["qq_group", "qq_channel"] {
            assert_eq!(policy.tool_unavailable_reason(name).is_none(), expected == Some(name));
        }
    }
    assert!(qq_query_id("../another").is_err());
}

#[derive(Debug, Clone)]
struct BuiltinContactSendFilesTool {
    app_state: AppState,
    session_id: String,
}

const REMOTE_IM_URL_ATTACHMENT_MAX_BYTES: u64 = 100 * 1024 * 1024;

impl RuntimeToolMetadata for BuiltinContactSendFilesTool {
    fn provider_tool_definition(&self) -> ProviderToolDefinition {
        ProviderToolDefinition::new(
            "contact_send_files",
            CONTACT_SEND_FILES_TOOL_DESCRIPTION,
            serde_json::json!({
              "type": "object",
              "properties": {
                "file_paths": {
                  "type": "array",
                  "items": { "type": "string" },
                  "description": CONTACT_SEND_FILES_TOOL_FILE_PATHS_DESCRIPTION
                }
              },
              "required": ["file_paths"]
            }),
        )
    }
}

impl RuntimeValueTool for BuiltinContactSendFilesTool {
    const NAME: &'static str = "contact_send_files";
    type Args = ContactSendFilesToolArgs;
    type Error = ToolInvokeError;

    fn call_typed(&self, args: Self::Args) -> RuntimeToolValueFuture<'_, Self::Error> {
        Box::pin(async move {
            runtime_log_debug(format!(
                "[工具] 内置工具执行开始 工具=contact_send_files 参数={}",
                debug_value_snippet(&serde_json::to_value(&args).unwrap_or(Value::Null), 240)
            ));
            let result = builtin_contact_send_files(&self.app_state, &self.session_id, args)
                .await
                .map_err(ToolInvokeError::from);
            match &result {
                Ok(v) => runtime_log_debug(format!(
                    "[工具] 内置工具执行完成 工具=contact_send_files 结果={}",
                    debug_value_snippet(v, 240)
                )),
                Err(err) => runtime_log_debug(format!(
                    "[工具] 内置工具执行失败 工具=contact_send_files 原因={err}"
                )),
            }
            result
        })
    }
}

async fn remote_im_resolve_file_path(state: &AppState, raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("file_paths 包含空路径".to_string());
    }
    let direct = PathBuf::from(trimmed);
    let workspace_root = configured_workspace_root_path(state)
        .unwrap_or_else(|_| state.llm_workspace_path.clone());
    let candidate = if direct.is_absolute() {
        direct
    } else {
        workspace_root.join(direct)
    };
    let metadata = tokio::fs::metadata(candidate.clone())
        .await
        .map_err(|_| format!("附件路径不存在: {}", candidate.to_string_lossy()))?;
    if !metadata.is_file() {
        return Err(format!("附件路径不是文件: {}", candidate.to_string_lossy()));
    }
    Ok(candidate)
}

fn remote_im_is_http_url(raw: &str) -> bool {
    reqwest::Url::parse(raw.trim())
        .ok()
        .map(|url| matches!(url.scheme(), "http" | "https"))
        .unwrap_or(false)
}

fn remote_im_content_disposition_file_name(raw: &str) -> Option<String> {
    raw.split(';').find_map(|part| {
        let trimmed = part.trim();
        let value = trimmed
            .strip_prefix("filename*=")
            .or_else(|| trimmed.strip_prefix("filename="))?
            .trim()
            .trim_matches('"');
        let value = value
            .strip_prefix("UTF-8''")
            .or_else(|| value.strip_prefix("utf-8''"))
            .unwrap_or(value);
        urlencoding::decode(value)
            .ok()
            .map(|decoded| sanitize_download_file_name(&decoded))
            .filter(|name| !name.trim().is_empty())
    })
}

fn remote_im_file_name_from_url(url: &reqwest::Url, content_disposition: Option<&str>) -> String {
    if let Some(name) = content_disposition.and_then(remote_im_content_disposition_file_name) {
        return name;
    }
    url.path_segments()
        .and_then(|mut segments| segments.next_back())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| urlencoding::decode(value).ok().map(|decoded| decoded.to_string()))
        .map(|value| sanitize_download_file_name(&value))
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "attachment.bin".to_string())
}

fn remote_im_mime_from_name_or_bytes(file_name: &str, raw: &[u8], header_mime: Option<&str>) -> String {
    if let Some(mime) = image_mime_from_bytes(raw) {
        return mime.to_string();
    }
    header_mime
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.split(';').next().unwrap_or(value).trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| media_mime_from_path(std::path::Path::new(file_name)).map(str::to_string))
        .unwrap_or_else(|| "application/octet-stream".to_string())
}

fn remote_im_image_content_item_from_bytes(
    file_name: &str,
    mime: &str,
    raw: &[u8],
) -> Result<Value, String> {
    let normalized = normalize_image_bytes_for_llm_request(raw, Some(mime))
        .map_err(|err| format!("规范化网络图片失败: file_name={file_name}, err={err}"))?;
    let send_name = remote_im_local_image_send_name(file_name, &normalized.mime);
    Ok(serde_json::json!({
        "type": "image",
        "mime": normalized.mime,
        "name": send_name,
        "bytesBase64": B64.encode(&normalized.bytes)
    }))
}

async fn remote_im_download_url_content_item(state: &AppState, raw: &str) -> Result<Value, String> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|err| format!("附件 URL 无效: {err}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("附件 URL 协议不支持: {}", url.scheme()));
    }
    let response = state
        .shared_http_client
        .get(url.clone())
        .send()
        .await
        .map_err(|err| format!("下载附件失败: url={url}, err={err}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("下载附件失败: url={url}, status={status}"));
    }
    if let Some(length) = response.content_length() {
        if length > REMOTE_IM_URL_ATTACHMENT_MAX_BYTES {
            return Err(format!(
                "网络附件过大: url={}, bytes={}, max_bytes={}",
                url, length, REMOTE_IM_URL_ATTACHMENT_MAX_BYTES
            ));
        }
    }
    let headers = response.headers().clone();
    let header_mime = headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let content_disposition = headers
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let bytes = response
        .bytes()
        .await
        .map_err(|err| format!("读取网络附件失败: url={url}, err={err}"))?;
    if bytes.len() as u64 > REMOTE_IM_URL_ATTACHMENT_MAX_BYTES {
        return Err(format!(
            "网络附件过大: url={}, bytes={}, max_bytes={}",
            url,
            bytes.len(),
            REMOTE_IM_URL_ATTACHMENT_MAX_BYTES
        ));
    }
    let file_name = remote_im_file_name_from_url(&url, content_disposition.as_deref());
    let mime = remote_im_mime_from_name_or_bytes(&file_name, &bytes, header_mime.as_deref());
    if mime.starts_with("image/") {
        return remote_im_image_content_item_from_bytes(&file_name, &mime, &bytes);
    }
    Ok(serde_json::json!({
        "type": "file",
        "name": file_name,
        "mime": mime,
        "bytesBase64": B64.encode(&bytes)
    }))
}

async fn remote_im_build_file_content_items(
    state: &AppState,
    file_paths: &[String],
) -> Result<Vec<Value>, String> {
    let mut out = Vec::<Value>::new();
    for raw in file_paths {
        if remote_im_is_http_url(raw) {
            out.push(remote_im_download_url_content_item(state, raw).await?);
            continue;
        }
        let path = remote_im_resolve_file_path(state, raw).await?;
        let file_name = path
            .file_name()
            .and_then(|v| v.to_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("attachment")
            .to_string();
        let mime = media_mime_from_path(path.as_path())
            .unwrap_or("application/octet-stream")
            .to_string();
        if mime.starts_with("image/") {
            let render = local_image_read_for_display(&path, LOCAL_IMAGE_REMOTE_MAX_EDGE)?;
            let send_name = remote_im_local_image_send_name(&file_name, &render.mime);
            out.push(serde_json::json!({
                "type": "image",
                "mime": render.mime,
                "name": send_name,
                "bytesBase64": B64.encode(&render.bytes)
            }));
        } else {
            out.push(serde_json::json!({
                "type": "file",
                "name": file_name,
                "path": path.to_string_lossy().replace('\\', "/")
            }));
        }
    }
    Ok(out)
}

fn remote_im_content_contains_file(content: &[Value]) -> bool {
    content.iter().any(|item| {
        item.get("type")
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(|value| value == "file")
    })
}

fn remote_im_local_image_send_name(file_name: &str, mime: &str) -> String {
    let trimmed = file_name.trim();
    if mime.trim().eq_ignore_ascii_case("image/webp")
        && !trimmed.to_ascii_lowercase().ends_with(".webp")
    {
        let stem = std::path::Path::new(trimmed)
            .file_stem()
            .and_then(|value| value.to_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("image");
        return format!("{stem}.webp");
    }
    if trimmed.is_empty() {
        "image".to_string()
    } else {
        trimmed.to_string()
    }
}

fn remote_im_is_generated_image_source_text(text: &str) -> bool {
    let trimmed = text.trim();
    let file_name = ["来源：", "来源:"]
        .iter()
        .find_map(|prefix| trimmed.strip_prefix(prefix))
        .map(str::trim)
        .unwrap_or_default();
    file_name.len() >= 3 && file_name.starts_with('`') && file_name.ends_with('`')
}

async fn inline_segments_to_remote_im_content_items(
    segments: &[PersistedInlineMessageSegment],
) -> Result<Vec<Value>, String> {
    let mut out = Vec::<Value>::new();
    let mut previous_was_image = false;
    for segment in segments {
        match segment {
            PersistedInlineMessageSegment::Text { text } => {
                if !text.is_empty()
                    && !(previous_was_image && remote_im_is_generated_image_source_text(text))
                {
                    out.push(serde_json::json!({ "type": "text", "text": text }));
                }
                previous_was_image = false;
            }
            PersistedInlineMessageSegment::Meme {
                name,
                mime,
                relative_path: _,
                bytes_base64,
            } => {
                let file_name = name.clone();
                // sticker=true：表情走表情通道（OneBot image 段 sub_type=1），不当普通图片发。
                out.push(serde_json::json!({
                    "type": "image",
                    "sticker": true,
                    "mime": mime,
                    "name": file_name,
                    "bytesBase64": bytes_base64,
                }));
                previous_was_image = true;
            }
            PersistedInlineMessageSegment::LocalImage {
                path,
                file_name,
                mime: _,
                alt: _,
                width: _,
                height: _,
            } => {
                let resolved = PathBuf::from(path);
                let render = local_image_read_for_display(&resolved, LOCAL_IMAGE_REMOTE_MAX_EDGE)?;
                let send_name = remote_im_local_image_send_name(file_name, &render.mime);
                out.push(serde_json::json!({
                    "type": "image",
                    "mime": render.mime,
                    "name": send_name,
                    "bytesBase64": B64.encode(&render.bytes),
                }));
                previous_was_image = true;
            }
        }
    }
    Ok(out)
}

async fn remote_im_build_text_content_items(
    state: &AppState,
    agent_id: &str,
    text: &str,
) -> Result<Vec<Value>, String> {
    if let Some(segments) = resolve_text_to_persisted_inline_segments(state, agent_id, text)? {
        let items = inline_segments_to_remote_im_content_items(&segments).await?;
        if !items.is_empty() {
            return Ok(items);
        }
    }
    if text.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![serde_json::json!({
        "type": "text",
        "text": text,
    })])
}


/// 剥掉正文最前面一个 `[#n]` / `【#n】` 标记并返回编号。
///
/// 无论后面查没查到目标，标记都必须消失：它只是给模型的约定，不能发到群里。
fn remote_im_strip_leading_quote_marker(content: &mut Vec<Value>) -> Option<u64> {
    let text_item = content
        .iter_mut()
        .find(|item| item.get("type").and_then(Value::as_str) == Some("text"))?;
    let text = text_item.get("text").and_then(Value::as_str)?.to_string();
    let trimmed = text.trim_start();
    let open = trimmed.chars().next()?;
    let close = match open {
        '[' => ']',
        '【' => '】',
        _ => return None,
    };
    let inner_start = open.len_utf8();
    let inner_end = trimmed[inner_start..].find(close)? + inner_start;
    let inner = trimmed[inner_start..inner_end].trim();
    let digits = inner.strip_prefix('#')?.trim();
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let quote_no = digits.parse::<u64>().ok()?;
    let rest = trimmed[inner_end + close.len_utf8()..].trim_start().to_string();
    if let Some(object) = text_item.as_object_mut() {
        object.insert("text".to_string(), Value::String(rest));
    }
    Some(quote_no)
}

/// 按编号在当前压缩段里查回指目标的平台消息 id。
///
/// 从最新往前翻页，先到先停：命中即返回；遇到压缩边界、或编号比目标小，都判未命中。
pub(crate) fn remote_im_lookup_quote_target(
    state: &AppState,
    contact: &RemoteImContact,
    quote_no: u64,
) -> Result<Option<String>, String> {
    let conversation_id = contact
        .bound_conversation_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| remote_im_contact_conversation_key(contact));
    let paths = message_store::message_store_paths(&state.data_path, &conversation_id)?;
    let mut requested_block_id: Option<u32> = None;
    let mut before_message_id: Option<String> = None;
    loop {
        let Some(page) = message_store::chat_store_read_block_messages_before(
            &paths,
            requested_block_id,
            before_message_id.as_deref(),
            100,
        )?
        else {
            break;
        };
        requested_block_id = Some(page.selected_block_id);
        let Some(oldest) = page.messages.first() else {
            break;
        };
        before_message_id = Some(oldest.id.clone());
        for message in page.messages.iter().rev() {
            if is_context_compaction_message(message, message.role.trim()) {
                return Ok(None);
            }
            let Some(origin) = remote_im_origin_from_message(message) else {
                continue;
            };
            let Some(no) = origin.get("quote_no").and_then(Value::as_u64) else {
                continue;
            };
            if no == quote_no {
                return Ok(remote_im_origin_string(origin, "platform_message_id")
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string));
            }
            // 编号永久递增：比目标小的都更老，目标不可能在它后面。
            if no < quote_no {
                return Ok(None);
            }
        }
        if !page.has_more {
            break;
        }
    }
    Ok(None)
}

async fn remote_im_send_content_payload(
    state: &AppState,
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    content: Vec<Value>,
    stop_tool_loop: bool,
    action: &str,
) -> Result<Value, String> {
    remote_im_send_content_payload_for_source(
        state,
        channel,
        contact,
        content,
        stop_tool_loop,
        action,
        None,
    )
    .await
}

async fn remote_im_send_content_payload_for_source(
    state: &AppState,
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    content: Vec<Value>,
    stop_tool_loop: bool,
    action: &str,
    source: Option<&RemoteImActivationSource>,
) -> Result<Value, String> {
    remote_im_send_content_typed(state, channel, contact, content, stop_tool_loop, action, source).await.map_err(|err| err.message)
}

async fn remote_im_send_content_typed(
    state: &AppState,
    channel: &RemoteImChannelConfig,
    contact: &RemoteImContact,
    content: Vec<Value>,
    stop_tool_loop: bool,
    action: &str,
    source: Option<&RemoteImActivationSource>,
) -> Result<Value, RemoteImSdkSendError> {
    let mut reply_target_platform_message_id = None;
    let delivery;
    let contact = if channel.platform == RemoteImPlatform::QqOfficial
        || contact.platform == RemoteImPlatform::QqOfficial
        || source.is_some_and(|s| s.platform == RemoteImPlatform::QqOfficial)
    {
        let source = source.ok_or("QQ 只允许回复本轮激活消息，不能主动代发")?;
        let conversation_id = source
            .qq_conversation_id
            .as_deref()
            .ok_or("QQ 缺少触发会话")?;
        qq_check_remote_source(channel, contact, conversation_id, source)?;
        reply_target_platform_message_id = source.qq_message_id.clone();
        // 只变换传输副本。联系人、权限和会话始终按顶层频道核对。
        delivery = qq_reply_delivery(contact, source)?;
        &delivery
    } else {
        contact
    };
    let mut content = content;
    if content.is_empty() {
        return Err("发送内容不能为空".to_string().into());
    }
    let muted = remote_im_contact_is_muted(state, &contact.id)?;
    if muted {
        remote_im_append_contact_log_async(
            contact,
            "info",
            format!(
                "[远程IM] 外发 跳过: contact={}, action={}, 原因=联系人处于闭嘴状态",
                remote_im_contact_log_label(contact),
                action.trim()
            ),
        )
        .await;
        return Err(format!(
            "联系人“{}”处于闭嘴状态，已拦截外发",
            remote_im_contact_log_label(contact)
        ).into());
    }
    // 群聊消息引用：只有 OneBot v11 群聊处理 `[#n]` 标记，其他渠道原样透传。
    if matches!(contact.platform, RemoteImPlatform::OnebotV11)
        && contact
            .remote_contact_type
            .trim()
            .eq_ignore_ascii_case("group")
    {
        if let Some(quote_no) = remote_im_strip_leading_quote_marker(&mut content) {
            match remote_im_lookup_quote_target(state, contact, quote_no) {
                Ok(Some(target)) => reply_target_platform_message_id = Some(target),
                Ok(None) => runtime_log_warn(format!(
                    "[远程IM] 跳过 任务=群聊消息引用 联系人={} 编号={quote_no} 原因=编号未命中（可能已被压缩） 处理=剥标记后照发正文",
                    remote_im_contact_log_label(contact)
                )),
                Err(err) => runtime_log_warn(format!(
                    "[远程IM] 跳过 任务=群聊消息引用 联系人={} 编号={quote_no} 原因=查表失败 错误={err} 处理=剥标记后照发正文",
                    remote_im_contact_log_label(contact)
                )),
            }
        }
    }
    let content_digest = remote_im_outbound_content_digest(&content);
    let mut payload = serde_json::json!({
        "channel_id": contact.channel_id,
        "contact_record_id": contact.id,
        "platform": channel.platform,
        "contact_type": contact.remote_contact_type,
        "contact_id": contact.remote_contact_id,
        "content": content,
    });
    if let Some(target) = reply_target_platform_message_id {
        payload["reply_target_platform_message_id"] = serde_json::json!(target);
    }
    let send_channel = remote_im_channel_with_effective_credentials(state, channel)?;
    let platform_message_id = match remote_im_send_via_sdk(&send_channel, contact, &payload).await {
        Ok(value) => value,
        Err(err) => {
            remote_im_append_contact_log_async(
                contact,
                "warn",
                format!(
                    "[远程IM] 外发 失败: contact={}, action={}, preview={}, 错误={}",
                    remote_im_contact_log_label(contact),
                    action.trim(),
                    content_digest.text_preview,
                    err.message
                ),
            )
            .await;
            return Err(err);
        }
    };
    if let Some(source) = source.filter(|s| s.platform == RemoteImPlatform::QqOfficial
        && matches!(s.remote_contact_type.as_str(), "guild" | "group")) {
        let filtered = remote_im_payload_with_channel_markdown_filtered(&send_channel, &payload);
        let text = qq_sent_history_text(&filtered);
        if let Err(err) = qq_append_sent_history(state, source, &text).await {
            runtime_log_warn(format!("[QQ] 回复已送达，记录历史失败：{err}"));
        }
    }
    remote_im_append_contact_log_async(
        contact,
        "info",
        format!(
            "[远程IM] 外发 完成: {}{}",
            content_digest.text_preview,
            if content_digest.image_count + content_digest.file_count + content_digest.other_count
                == 0
            {
                String::new()
            } else {
                format!(
                    "（图片{}，文件{}，其他{}）",
                    content_digest.image_count,
                    content_digest.file_count,
                    content_digest.other_count
                )
            }
        ),
    )
    .await;
    Ok(serde_json::json!({
        "ok": true,
        "action": action.trim(),
        "done": stop_tool_loop,
        "continue": !stop_tool_loop,
        "stop_tool_loop": stop_tool_loop,
        "channel_id": contact.channel_id,
        "contact_id": contact.remote_contact_id,
        "contact_name": contact.remote_contact_name,
        "contact_type": contact.remote_contact_type,
        "platform_message_id": platform_message_id
    }))
}

fn contact_tool_target_conversation_id(session_id: &str) -> Result<String, String> {
    delegate_session_conversation_id(session_id)
        .ok_or_else(|| "联系人专用工具缺少 conversation_id，无法定位当前联系人".to_string())
}

struct RemoteImToolTarget {
    channel: RemoteImChannelConfig,
    contact: RemoteImContact,
    source: Option<RemoteImActivationSource>,
    round_owner: String,
}

impl RemoteImToolTarget {
    fn check_same_qq_turn(&self, latest: &Self) -> Result<(), String> {
        if self.round_owner != latest.round_owner
            || self.source != latest.source
            || self.channel.id != latest.channel.id
            || self.channel.credentials != latest.channel.credentials
            || self.contact.id != latest.contact.id
            || self.contact.remote_contact_type != latest.contact.remote_contact_type
            || self.contact.remote_contact_id != latest.contact.remote_contact_id
        {
            return Err("QQ 轮次、机器人或绑定已变更，已取消操作".into());
        }
        Ok(())
    }
}

/// 来源与轮次令牌同时取快照。远端频道即使已撤权、改绑或混入其他来源，仍须限制整个工具面。
#[derive(Debug, Clone, Default)]
struct RemoteImToolTurn {
    sources: Vec<RemoteImActivationSource>,
    round_owner: String,
}

impl RemoteImToolTurn {
    fn current(state: &AppState, conversation_id: &str) -> Result<Self, String> {
        let slots = lock_conversation_runtime_slots(state)?;
        Ok(slots
            .get(conversation_id.trim())
            .map(|slot| Self {
                sources: slot.active_remote_im_activation_sources.clone(),
                round_owner: slot.round_owner.clone(),
            })
            .unwrap_or_default())
    }

    /// 直接与当前工具装配取同一个来源快照，不允许旧执行器接管后续轮次。
    fn check_target(&self, target: &RemoteImToolTarget) -> Result<(), String> {
        if target.round_owner != self.round_owner || target.source.as_slice() != self.sources.as_slice() {
            return Err("QQ 工具所属轮次已结束，已取消操作".into());
        }
        Ok(())
    }

    fn is_remote_qq_guild(&self) -> bool {
        self.sources.iter().any(is_qq_guild_activation)
    }
}

fn remote_im_bound_contact_context_from_runtime(
    state: &AppState,
    session_id: &str,
) -> Result<RemoteImToolTarget, String> {
    let conversation_id = contact_tool_target_conversation_id(session_id)?;
    let turn = RemoteImToolTurn::current(state, &conversation_id)?;
    remote_im_bound_contact_for_turn(state, &conversation_id, &turn)
}

fn remote_im_bound_contact_for_turn(
    state: &AppState,
    conversation_id: &str,
    turn: &RemoteImToolTurn,
) -> Result<RemoteImToolTarget, String> {
    let sources = &turn.sources;
    let source = resolve_bound_remote_im_activation_source(sources);
    let contact = if let Some(active) = &source {
        state_service_find_remote_im_contact_by_identity(
            state,
            &active.channel_id,
            &active.remote_contact_type,
            &active.remote_contact_id,
        )?
    } else {
        remote_im_contact_bound_to_conversation(state, conversation_id)?
    }
    .ok_or("本轮未找到绑定联系人")?;
    let config = state_read_config_cached(state)?;
    let channel = remote_im_channel_by_id(&config, &contact.channel_id)
        .cloned()
        .ok_or("远程 IM 渠道不存在")?;
    if !channel.enabled {
        return Err(format!("远程 IM 渠道未启用: {}", contact.channel_id));
    }
    if channel.platform == RemoteImPlatform::QqOfficial
        || contact.platform == RemoteImPlatform::QqOfficial
        || sources
            .iter()
            .any(|s| s.platform == RemoteImPlatform::QqOfficial)
    {
        match sources.as_slice() {
            [] if qq_is_local_guild_turn(state, conversation_id)
                && contact.remote_contact_type == "guild"
                && qq_contact_enabled(&channel, &contact) => {}
            [active] => qq_check_remote_source(&channel, &contact, conversation_id, active)?,
            _ => return Err("需要本轮唯一的 QQ 来源或本机频道对话".into()),
        }
    }
    Ok(RemoteImToolTarget {
        channel,
        contact,
        source,
        round_owner: turn.round_owner.clone(),
    })
}

async fn remote_im_load_tool_target(
    state: &AppState,
    session: &str,
) -> Result<RemoteImToolTarget, String> {
    let state = state.clone();
    let session = session.to_owned();
    // 联系人查询读取本地存储，不能阻塞异步工作线程。
    tokio::task::spawn_blocking(move || {
        remote_im_bound_contact_context_from_runtime(&state, &session)
    })
    .await
    .map_err(|err| format!("读取联系人上下文失败：{err}"))?
}

async fn builtin_contact_send_files(
    state: &AppState,
    session_id: &str,
    args: ContactSendFilesToolArgs,
) -> Result<Value, String> {
    let file_paths = args
        .file_paths
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    if file_paths.is_empty() {
        return Err("contact_send_files.file_paths 不能为空".to_string());
    }
    let target = remote_im_load_tool_target(state, session_id).await?;
    let qq = target.channel.platform == RemoteImPlatform::QqOfficial;
    let may_send = if qq {
        qq_contact_files_allowed(&target.channel, &target.contact)
    } else {
        target.contact.allow_send
    };
    if !may_send {
        return Err("当前联系人不允许发送文件".into());
    }
    let content = remote_im_build_file_content_items(state, &file_paths).await?;
    let target = if qq {
        let latest = remote_im_load_tool_target(state, session_id).await?;
        target.check_same_qq_turn(&latest)?;
        if !qq_contact_files_allowed(&latest.channel, &latest.contact) {
            return Err("QQ 文件发送权限已关闭".into());
        }
        latest
    } else {
        if !target.contact.allow_send_files && remote_im_content_contains_file(&content) {
            return Err("当前联系人已禁止接收非图片文件".into());
        }
        target
    };
    let RemoteImToolTarget {
        channel,
        contact,
        source,
        ..
    } = target;
    let mut result = remote_im_send_content_payload_for_source(
        state,
        &channel,
        &contact,
        content,
        false,
        "send_files",
        source.as_ref(),
    )
    .await?;
    remote_im_writeback_group_files_to_secretary(state, &contact, &file_paths).await;
    if let Some(obj) = result.as_object_mut() {
        obj.insert(
            "file_count".to_string(),
            serde_json::json!(file_paths.len()),
        );
    }
    Ok(result)
}

#[cfg(test)]
mod remote_im_local_image_tests {
    use super::*;

    #[test]
    fn remote_im_local_image_send_name_should_match_webp_mime() {
        assert_eq!(
            remote_im_local_image_send_name("result.png", "image/webp"),
            "result.webp"
        );
        assert_eq!(
            remote_im_local_image_send_name("result.webp", "image/webp"),
            "result.webp"
        );
        assert_eq!(
            remote_im_local_image_send_name("result.png", "image/png"),
            "result.png"
        );
    }

    #[test]
    fn remote_im_file_name_from_url_should_decode_path_or_content_disposition() {
        let url = reqwest::Url::parse("https://example.com/files/http%20502.png?token=1")
            .expect("valid url");
        assert_eq!(
            remote_im_file_name_from_url(&url, None),
            "http 502.png"
        );
        assert_eq!(
            remote_im_file_name_from_url(
                &url,
                Some("attachment; filename*=UTF-8''cat%20502.jpg")
            ),
            "cat 502.jpg"
        );
    }

    #[test]
    fn remote_im_image_content_item_from_bytes_should_emit_image_payload() {
        let mut png = Vec::<u8>::new();
        {
            let image = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
                1,
                1,
                image::Rgba([1, 2, 3, 255]),
            ));
            let mut cursor = std::io::Cursor::new(&mut png);
            image
                .write_to(&mut cursor, image::ImageFormat::Png)
                .expect("write png");
        }

        let item = remote_im_image_content_item_from_bytes("cat.png", "image/png", &png)
            .expect("image item");

        assert_eq!(item.get("type").and_then(Value::as_str), Some("image"));
        assert_eq!(item.get("mime").and_then(Value::as_str), Some("image/webp"));
        assert_eq!(item.get("name").and_then(Value::as_str), Some("cat.webp"));
        assert!(item
            .get("bytesBase64")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty()));
    }

    #[test]
    fn remote_im_generated_image_source_text_should_only_match_source_line() {
        assert!(remote_im_is_generated_image_source_text(
            "\n来源：`我觉得这就是一种自信.png`\n"
        ));
        assert!(remote_im_is_generated_image_source_text("来源:`image.webp`"));
        assert!(!remote_im_is_generated_image_source_text("来源：图片来自群友"));
        assert!(!remote_im_is_generated_image_source_text(
            "这里是图片的来源：`image.webp`"
        ));
    }

    #[test]
    fn remote_im_inline_image_should_omit_generated_source_text() {
        let segments = vec![
            PersistedInlineMessageSegment::Meme {
                name: "image.webp".to_string(),
                mime: "image/webp".to_string(),
                relative_path: "memes/image.webp".to_string(),
                bytes_base64: "aGVsbG8=".to_string(),
            },
            PersistedInlineMessageSegment::Text {
                text: "\n来源：`image.webp`\n".to_string(),
            },
        ];

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("create test runtime");
        let items = runtime
            .block_on(inline_segments_to_remote_im_content_items(&segments))
            .expect("build remote image payload");

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].get("type").and_then(Value::as_str), Some("image"));
    }
}

#[cfg(test)]
mod quote_marker_tests {
    use super::*;

    #[test]
    fn strip_marker_should_remove_leading_quote_no_from_first_text_segment() {
        let mut content = vec![
            serde_json::json!({"type": "text", "text": "[#3] 这条我来说"}),
            serde_json::json!({"type": "image", "bytesBase64": "x"}),
        ];
        assert_eq!(remote_im_strip_leading_quote_marker(&mut content), Some(3));
        assert_eq!(
            content[0].get("text").and_then(Value::as_str),
            Some("这条我来说")
        );
        // 图片段不受影响
        assert_eq!(content[1].get("type").and_then(Value::as_str), Some("image"));
    }

    #[test]
    fn strip_marker_should_accept_fullwidth_brackets_and_leading_spaces() {
        let mut content = vec![serde_json::json!({"type": "text", "text": "  【#12】 你好"})];
        assert_eq!(remote_im_strip_leading_quote_marker(&mut content), Some(12));
        assert_eq!(content[0].get("text").and_then(Value::as_str), Some("你好"));
    }

    #[test]
    fn strip_marker_should_leave_plain_text_untouched() {
        let mut content = vec![serde_json::json!({"type": "text", "text": "普通正文 [#3] 在中间"})];
        assert_eq!(remote_im_strip_leading_quote_marker(&mut content), None);
        assert_eq!(
            content[0].get("text").and_then(Value::as_str),
            Some("普通正文 [#3] 在中间")
        );
    }
}
