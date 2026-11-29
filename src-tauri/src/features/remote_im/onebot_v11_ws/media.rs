fn mime_from_name_or_hint(file_name: &str, mime_hint: Option<&str>) -> String {
    if let Some(hint) = mime_hint
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_ascii_lowercase())
    {
        return hint;
    }
    media_mime_from_path(std::path::Path::new(file_name))
        .unwrap_or("application/octet-stream")
        .to_string()
}

fn onebot_guess_name_from_ref(file_ref: &str, fallback: &str) -> String {
    if let Some(pos) = file_ref.rfind('/') {
        let candidate = file_ref[(pos + 1)..].trim();
        if !candidate.is_empty() && !candidate.contains('?') {
            return candidate.to_string();
        }
    }
    if let Some(pos) = file_ref.rfind('\\') {
        let candidate = file_ref[(pos + 1)..].trim();
        if !candidate.is_empty() {
            return candidate.to_string();
        }
    }
    fallback.to_string()
}

async fn onebot_read_media_bytes(file_ref: &str) -> Result<(Vec<u8>, Option<String>), String> {
    let raw = file_ref.trim();
    if raw.is_empty() {
        return Err("empty file ref".to_string());
    }
    if let Some(b64) = raw.strip_prefix("base64://") {
        let bytes = B64
            .decode(b64.trim())
            .map_err(|err| format!("decode onebot base64 media failed: {err}"))?;
        return Ok((bytes, None));
    }
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return onebot_download_media_by_url(raw, None).await;
    }

    let local_path = if let Some(without_scheme) = raw.strip_prefix("file://") {
        if let Some(win) = without_scheme.strip_prefix('/') {
            std::path::Path::new(win).to_path_buf()
        } else {
            std::path::Path::new(without_scheme).to_path_buf()
        }
    } else {
        std::path::Path::new(raw).to_path_buf()
    };
    if !local_path.is_absolute() {
        return Err(format!(
            "onebot local media ref is relative, unsupported: {}",
            local_path.to_string_lossy()
        ));
    }
    let bytes = tokio::fs::read(&local_path)
        .await
        .map_err(|err| format!("read onebot local media failed: path={}, err={err}", local_path.to_string_lossy()))?;
    Ok((bytes, None))
}

async fn onebot_download_media_by_url(
    url: &str,
    headers: Option<reqwest::header::HeaderMap>,
) -> Result<(Vec<u8>, Option<String>), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|err| format!("build onebot media download client failed: {err}"))?;
    let mut request = client.get(url);
    if let Some(h) = headers {
        request = request.headers(h);
    }
    let response = request
        .send()
        .await
        .map_err(|err| format!("download onebot media failed: {err}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("download onebot media rejected http {}", status.as_u16()));
    }
    if let Some(content_len) = response.content_length() {
        if content_len > NAPCAT_MAX_MEDIA_DOWNLOAD_SIZE_BYTES {
            return Err(format!(
                "onebot media too large: {} > {}",
                content_len, NAPCAT_MAX_MEDIA_DOWNLOAD_SIZE_BYTES
            ));
        }
    }
    let header_mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned);
    let mut stream = response.bytes_stream();
    let mut total = 0u64;
    let mut bytes = Vec::<u8>::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| format!("read onebot media stream failed: {err}"))?;
        total = total.saturating_add(chunk.len() as u64);
        if total > NAPCAT_MAX_MEDIA_DOWNLOAD_SIZE_BYTES {
            return Err(format!(
                "onebot media too large while streaming: {} > {}",
                total, NAPCAT_MAX_MEDIA_DOWNLOAD_SIZE_BYTES
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((bytes, header_mime))
}

fn onebot_extract_file_ref_from_get_file_response(value: &Value) -> Option<String> {
    let direct = value
        .get("url")
        .and_then(Value::as_str)
        .or_else(|| value.get("download_url").and_then(Value::as_str))
        .or_else(|| value.get("path").and_then(Value::as_str))
        .or_else(|| value.get("file").and_then(Value::as_str))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned);
    if direct.is_some() {
        return direct;
    }
    let nested = value.get("data").and_then(Value::as_object)?;
    nested
        .get("url")
        .and_then(Value::as_str)
        .or_else(|| nested.get("download_url").and_then(Value::as_str))
        .or_else(|| nested.get("path").and_then(Value::as_str))
        .or_else(|| nested.get("file").and_then(Value::as_str))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
}

fn onebot_extract_string_field(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .or_else(|| value.get("data").and_then(|v| v.get(key)).and_then(Value::as_str))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
}

fn onebot_extract_headers_field(value: &Value) -> Option<reqwest::header::HeaderMap> {
    let raw_headers = value
        .get("headers")
        .or_else(|| value.get("data").and_then(|v| v.get("headers")))?;
    let mut out = reqwest::header::HeaderMap::new();
    if let Some(obj) = raw_headers.as_object() {
        for (k, v) in obj {
            let key = k.trim();
            let val = v.as_str().map(str::trim).unwrap_or("");
            if key.is_empty() || val.is_empty() {
                continue;
            }
            let Ok(name) = reqwest::header::HeaderName::from_bytes(key.as_bytes()) else {
                continue;
            };
            let Ok(value) = reqwest::header::HeaderValue::from_str(val) else {
                continue;
            };
            out.insert(name, value);
        }
    } else if let Some(arr) = raw_headers.as_array() {
        for item in arr {
            let Some(pair) = item.as_array() else {
                continue;
            };
            if pair.len() != 2 {
                continue;
            }
            let key = pair[0].as_str().map(str::trim).unwrap_or("");
            let val = pair[1].as_str().map(str::trim).unwrap_or("");
            if key.is_empty() || val.is_empty() {
                continue;
            }
            let Ok(name) = reqwest::header::HeaderName::from_bytes(key.as_bytes()) else {
                continue;
            };
            let Ok(value) = reqwest::header::HeaderValue::from_str(val) else {
                continue;
            };
            out.insert(name, value);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

async fn onebot_get_file_with_type(
    manager: &OnebotV11WsManager,
    channel_id: &str,
    file_id: &str,
    group_id: Option<u64>,
    user_id: Option<u64>,
) -> Result<(Vec<u8>, Option<String>), String> {
    let file_id = file_id.trim();
    if file_id.is_empty() {
        return Err("onebot file_id is empty".to_string());
    }

    let try_url = onebot_call_action_try_params(
        manager,
        channel_id,
        "get_file",
        &[
            serde_json::json!({ "file_id": file_id, "type": "url" }),
            serde_json::json!({ "file": file_id, "type": "url" }),
            serde_json::json!({ "id": file_id, "type": "url" }),
            serde_json::json!({ "file_id": file_id }),
            serde_json::json!({ "file": file_id }),
        ],
    )
    .await;
    if let Ok(value) = try_url {
        if let Some(url) = onebot_extract_string_field(&value, "url")
            .or_else(|| onebot_extract_string_field(&value, "download_url"))
            .or_else(|| onebot_extract_file_ref_from_get_file_response(&value))
        {
            let headers = onebot_extract_headers_field(&value);
            if let Ok(ok) = onebot_download_media_by_url(&url, headers).await {
                return Ok(ok);
            }
        }
    }

    let try_path = onebot_call_action_try_params(
        manager,
        channel_id,
        "get_file",
        &[
            serde_json::json!({ "file_id": file_id, "type": "path" }),
            serde_json::json!({ "file": file_id, "type": "path" }),
            serde_json::json!({ "id": file_id, "type": "path" }),
        ],
    )
    .await;
    if let Ok(value) = try_path {
        if let Some(path) = onebot_extract_string_field(&value, "path")
            .or_else(|| onebot_extract_string_field(&value, "file"))
            .or_else(|| onebot_extract_file_ref_from_get_file_response(&value))
        {
            if let Ok(ok) = onebot_read_media_bytes(&path).await {
                return Ok(ok);
            }
        }
    }

    let try_data = onebot_call_action_try_params(
        manager,
        channel_id,
        "get_file",
        &[
            serde_json::json!({ "file_id": file_id, "type": "data" }),
            serde_json::json!({ "file": file_id, "type": "data" }),
            serde_json::json!({ "id": file_id, "type": "data" }),
        ],
    )
    .await;
    if let Ok(value) = try_data {
        if let Some(data_raw) = onebot_extract_string_field(&value, "data")
            .or_else(|| onebot_extract_string_field(&value, "base64"))
        {
            let data_raw = data_raw.trim();
            let data_raw = data_raw.strip_prefix("base64://").unwrap_or(data_raw);
            let bytes = B64
                .decode(data_raw)
                .map_err(|err| format!("decode onebot get_file(data) base64 failed: {err}"))?;
            let mime = onebot_extract_string_field(&value, "mime");
            return Ok((bytes, mime));
        }
    }

    if let Some(gid) = group_id {
        let try_group_url = onebot_call_action_try_params(
            manager,
            channel_id,
            "get_group_file_url",
            &[serde_json::json!({ "group_id": gid, "file_id": file_id })],
        )
        .await;
        if let Ok(value) = try_group_url {
            if let Some(url) = onebot_extract_string_field(&value, "url")
                .or_else(|| onebot_extract_string_field(&value, "download_url"))
                .or_else(|| onebot_extract_file_ref_from_get_file_response(&value))
            {
                let headers = onebot_extract_headers_field(&value);
                if let Ok(ok) = onebot_download_media_by_url(&url, headers).await {
                    return Ok(ok);
                }
            }
        }
    }

    if let Some(uid) = user_id {
        let try_private_url = onebot_call_action_try_params(
            manager,
            channel_id,
            "get_private_file_url",
            &[
                serde_json::json!({ "user_id": uid, "file_id": file_id }),
                serde_json::json!({ "file_id": file_id }),
            ],
        )
        .await;
        if let Ok(value) = try_private_url {
            if let Some(url) = onebot_extract_string_field(&value, "url")
                .or_else(|| onebot_extract_string_field(&value, "download_url"))
                .or_else(|| onebot_extract_file_ref_from_get_file_response(&value))
            {
                let headers = onebot_extract_headers_field(&value);
                if let Ok(ok) = onebot_download_media_by_url(&url, headers).await {
                    return Ok(ok);
                }
            }
        }
    }

    Err(format!(
        "onebot get_file unresolved for file_id={}",
        file_id
    ))
}

/// file 类段的取源。段内给了地址就用它，没给才问接口。
///
/// 判据按段类型分：`file` 段只有 http url 会进 `file_ref`（AstrBot 的实现二分）；
/// `record` / `video` 段沿用改动前的顺序，`url` 或 `file` 谁先有值就是谁——所以这里
/// 只要求 `file_ref` 非空，不再做 http 前缀判断。
async fn onebot_resolve_file_segment_media(
    manager: &OnebotV11WsManager,
    channel_id: &str,
    group_id: Option<u64>,
    user_id: Option<u64>,
    item: &OnebotInboundMediaRef,
    fallback_name: &str,
) -> Result<(Vec<u8>, Option<String>, String), String> {
    let segment_name = item
        .file_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(fallback_name)
        .to_string();
    let segment_ref = item.file_ref.trim();
    let mut segment_err: Option<String> = None;
    if !segment_ref.is_empty() {
        match onebot_read_media_bytes(segment_ref).await {
            Ok((raw, mime)) => return Ok((raw, mime, segment_name)),
            Err(err) => {
                // file 段不回退：段内地址就是唯一来源，回退会把「拿错东西」藏起来。
                if !item.allow_api_fallback {
                    return Err(err);
                }
                segment_err = Some(err);
            }
        }
    }

    // 走到这里要么段内没给地址，要么是 record/video 的段内地址读不到（NapCat 常给相对文件名）。
    // 两种情况都去问接口要 url。
    let file_id = item
        .file_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| match segment_err.as_deref() {
            Some(err) => format!("段内地址读取失败且没有 file_id 可回退：{err}"),
            None => "file 段既无段内地址也无 file_id，无法取文件".to_string(),
        })?;
    let api_result =
        onebot_request_file_download_url(manager, channel_id, file_id, group_id, user_id).await;
    let (url, api_name, headers) = match api_result {
        Ok(value) => value,
        Err(api_err) => {
            return Err(match segment_err.as_deref() {
                Some(err) => format!("段内地址读取失败：{err}；接口取文件也失败：{api_err}"),
                None => api_err,
            })
        }
    };
    let name = api_name
        .or_else(|| {
            item.napcat_file_name
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| segment_name.clone());
    let (raw, mime) = onebot_download_media_by_url(&url, headers).await?;
    Ok((raw, mime, name))
}

/// NapCat 分支的接口调用：群聊走 `get_group_file_url`，私聊走 `get_private_file_url`。
/// 返回下载地址、接口给的文件名（没有就 None）与响应里带的请求头。
async fn onebot_request_file_download_url(
    manager: &OnebotV11WsManager,
    channel_id: &str,
    file_id: &str,
    group_id: Option<u64>,
    user_id: Option<u64>,
) -> Result<(String, Option<String>, Option<reqwest::header::HeaderMap>), String> {
    let (action, params) = match (group_id, user_id) {
        (Some(gid), _) => (
            "get_group_file_url",
            serde_json::json!({ "group_id": gid, "file_id": file_id }),
        ),
        (None, Some(uid)) => (
            "get_private_file_url",
            serde_json::json!({ "user_id": uid, "file_id": file_id }),
        ),
        (None, None) => {
            return Err("file 段既没有群号也没有发送者号，无法推断取文件接口".to_string())
        }
    };
    let value = manager.call_api(channel_id, action, params, 5000).await?;
    let url = onebot_extract_string_field(&value, "url")
        .or_else(|| onebot_extract_string_field(&value, "download_url"))
        .ok_or_else(|| format!("{action} 没有返回 url，响应={value}"))?;
    let name = onebot_extract_string_field(&value, "file_name")
        .or_else(|| onebot_extract_string_field(&value, "name"));
    Ok((url, name, onebot_extract_headers_field(&value)))
}

async fn onebot_resolve_inbound_media(
    manager: &OnebotV11WsManager,
    channel_id: &str,
    group_id: Option<u64>,
    user_id: Option<u64>,
    media_refs: &[OnebotInboundMediaRef],
) -> (Vec<ChatIngressPart>, Vec<String>) {
    let mut parts = Vec::<ChatIngressPart>::new();
    let mut notices = Vec::<String>::new();
    for (idx, item) in media_refs.iter().enumerate() {
        let fallback_name = match item.kind {
            OnebotInboundMediaKind::Image => format!("onebot-image-{}.png", idx + 1),
            OnebotInboundMediaKind::File => format!("onebot-file-{}", idx + 1),
        };
        let resolved: Result<(Vec<u8>, Option<String>, String), String> = match item.kind {
            OnebotInboundMediaKind::File => {
                onebot_resolve_file_segment_media(
                    manager,
                    channel_id,
                    group_id,
                    user_id,
                    item,
                    &fallback_name,
                )
                .await
            }
            // 图片段逻辑不动：先取段内地址，取不到再问 get_file。
            OnebotInboundMediaKind::Image => {
                let file_name = item
                    .file_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| onebot_guess_name_from_ref(&item.file_ref, &fallback_name));
                match onebot_read_media_bytes(&item.file_ref).await {
                    Ok((raw, mime)) => Ok((raw, mime, file_name)),
                    Err(first_err) => match item.file_id.as_deref() {
                        Some(file_id) => onebot_get_file_with_type(
                            manager, channel_id, file_id, group_id, user_id,
                        )
                        .await
                        .map(|(raw, mime)| (raw, mime, file_name)),
                        None => Err(first_err),
                    },
                }
            }
        };
        let (raw, resolved_mime, file_name) = match resolved {
            Ok(value) => value,
            Err(err) => {
                runtime_log_warn(format!(
                    "[远程IM] 媒体下载失败，已跳过 类型={} 段内引用={} 文件ID={} 原因={}",
                    item.kind.as_str(),
                    item.file_ref,
                    item.file_id.clone().unwrap_or_default(),
                    err
                ));
                notices.push(format!(
                    "[附件不可用：{} 下载失败，已跳过该附件并继续处理消息]",
                    fallback_name
                ));
                continue;
            }
        };
        let hint = resolved_mime.as_deref().or(item.mime_hint.as_deref());
        let mime = if matches!(item.kind, OnebotInboundMediaKind::Image) {
            image_mime_from_bytes(&raw)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| mime_from_name_or_hint(&file_name, hint))
        } else {
            mime_from_name_or_hint(&file_name, hint)
        };

        parts.push(ChatIngressPart::Attachment {
            path: None,
            bytes_base64: Some(B64.encode(raw)),
            mime,
            name: file_name,
        });
    }
    (parts, notices)
}

// file 段取源（Lagrange / NapCat / 两者都无）的三支用例见 media_tests.rs。
include!("media_tests.rs");
