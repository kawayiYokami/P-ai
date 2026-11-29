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

/// 段类型决定内容项种类，`mime` 只作提示。
///
/// 图片/语音段进消息时由 `mime` 前缀判成 `Image`/`Audio`，而文件名没有可识别后缀、
/// 段里又没带 `mime` 时只能推断出 `application/octet-stream`，整张图就会被丢成一行文本，
/// 草稿和下载入口一起消失。所以没有可信 `mime` 时按段类型补一个真实取值。
fn mime_for_media_segment(
    segment: OnebotMediaSegmentKind,
    file_name: &str,
    mime_hint: Option<&str>,
) -> String {
    let mime = mime_from_name_or_hint(file_name, mime_hint);
    let (kind_prefix, default_mime) = match segment {
        OnebotMediaSegmentKind::Image => ("image/", "image/png"),
        OnebotMediaSegmentKind::Record => ("audio/", "audio/amr"),
        OnebotMediaSegmentKind::File | OnebotMediaSegmentKind::Video => return mime,
    };
    if mime.starts_with(kind_prefix) {
        mime
    } else {
        default_mime.to_string()
    }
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

/// 入站不再下载字节，只把取用地址带进内容项：
/// - 图片 / 语音段产出 `@remote:<地址>` 的附件项，字节留到真正用到时再取。
/// - 文件 / 视频段只给一行链接文本，由模型或用户自行决定是否下载。
async fn onebot_unmaterialized_media_parts(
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
        let file_name = item
            .file_name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| onebot_guess_name_from_ref(&item.file_ref, &fallback_name));
        let mime = mime_for_media_segment(item.segment, &file_name, item.mime_hint.as_deref());
        match onebot_segment_media_ref(manager, channel_id, group_id, user_id, item).await {
            Ok(media_ref) => match item.segment {
                OnebotMediaSegmentKind::Image | OnebotMediaSegmentKind::Record => {
                    parts.push(ChatIngressPart::Attachment {
                        path: None,
                        bytes_base64: Some(media_ref),
                        mime,
                        name: file_name,
                    });
                }
                OnebotMediaSegmentKind::File | OnebotMediaSegmentKind::Video => {
                    parts.push(ChatIngressPart::Text {
                        text: format!("[附件] {}（{}）：{}", file_name, mime, media_ref),
                    });
                }
            },
            Err(err) => {
                runtime_log_warn(format!(
                    "[远程IM] 媒体取地址失败，已跳过 段类型={:?} 段内引用={} 文件ID={} 原因={}",
                    item.segment,
                    item.file_ref,
                    item.file_id.clone().unwrap_or_default(),
                    err
                ));
                notices.push(format!(
                    "[附件不可用：{} 取不到下载地址，已跳过该附件并继续处理消息]",
                    file_name
                ));
            }
        }
    }
    (parts, notices)
}

/// 段级取用地址，不下载字节：
/// 段内 http url 直接用它；没有就问一次接口要地址（`file` 段用 `get_*_file_url`，
/// 其余段用 `get_file` 的 url 形态）；再没有才退回段内原始引用（base64 / 本地绝对路径）。
async fn onebot_segment_media_ref(
    manager: &OnebotV11WsManager,
    channel_id: &str,
    group_id: Option<u64>,
    user_id: Option<u64>,
    item: &OnebotInboundMediaRef,
) -> Result<String, String> {
    let segment_ref = item.file_ref.trim();
    if segment_ref.starts_with("http://") || segment_ref.starts_with("https://") {
        return Ok(format!("{REMOTE_MEDIA_REF_PREFIX}{segment_ref}"));
    }
    let file_id = item
        .file_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(file_id) = file_id {
        let url = match item.segment {
            OnebotMediaSegmentKind::File => {
                let (url, _name, _headers) = onebot_request_file_download_url(
                    manager, channel_id, file_id, group_id, user_id,
                )
                .await?;
                url
            }
            _ => onebot_request_media_url(manager, channel_id, file_id).await?,
        };
        return Ok(format!("{REMOTE_MEDIA_REF_PREFIX}{url}"));
    }
    if !segment_ref.is_empty() {
        return Ok(format!("{REMOTE_MEDIA_REF_PREFIX}{segment_ref}"));
    }
    Err("段内既没有地址也没有 file_id".to_string())
}

/// 只问 `get_file` 要下载地址，不下字节（`get_file` 的 url 形态）。
async fn onebot_request_media_url(
    manager: &OnebotV11WsManager,
    channel_id: &str,
    file_id: &str,
) -> Result<String, String> {
    let value = onebot_call_action_try_params(
        manager,
        channel_id,
        "get_file",
        &[
            serde_json::json!({ "file_id": file_id, "type": "url" }),
            serde_json::json!({ "file": file_id, "type": "url" }),
            serde_json::json!({ "id": file_id, "type": "url" }),
        ],
    )
    .await?;
    onebot_extract_string_field(&value, "url")
        .or_else(|| onebot_extract_string_field(&value, "download_url"))
        .or_else(|| onebot_extract_file_ref_from_get_file_response(&value))
        .ok_or_else(|| format!("get_file(url) 没有返回地址，响应={value}"))
}

// 入站取地址与 file 段取源的用例见 media_tests.rs。
include!("media_tests.rs");
