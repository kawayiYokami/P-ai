const MODELS_DEV_CACHE_FILE_NAME: &str = "models_dev_api_cache.json";
const MODELS_DEV_CACHE_MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
const MODELS_DEV_API_URL: &str = "https://models.dev/api.json";

async fn fetch_models_dev_root(state: &AppState) -> Result<Value, String> {
    let resp = state
        .shared_http_client
        .get(MODELS_DEV_API_URL)
        .send()
        .await
        .map_err(|err| format!("Fetch models.dev metadata failed: {err}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let snippet = body.chars().take(400).collect::<String>();
        return Err(format!(
            "Fetch models.dev metadata failed: {status} | {snippet}"
        ));
    }
    resp.json::<Value>()
        .await
        .map_err(|err| format!("Parse models.dev metadata failed: {err}"))
}

async fn ensure_models_dev_cache_current(
    state: &AppState,
) -> Result<RemoteCatalogCacheFile, String> {
    // models.dev 侧不关心数据是否取自本地缓存，只取缓存内容。
    ensure_remote_catalog_cache(
        state,
        MODELS_DEV_CACHE_FILE_NAME,
        MODELS_DEV_CACHE_MAX_AGE_MS,
        "models.dev缓存",
        || fetch_models_dev_root(state),
    )
    .await
    .map(|(cache, _)| cache)
}

fn read_models_dev_cache_only(
    state: &AppState,
) -> Result<Option<RemoteCatalogCacheFile>, String> {
    read_remote_catalog_cache(state, MODELS_DEV_CACHE_FILE_NAME)
}

async fn fetch_models_gemini_native(input: &RefreshModelsInput) -> Result<Vec<String>, String> {
    let base = input.base_url.trim().trim_end_matches('/');
    let has_version_path = base.contains("/v1beta") || base.contains("/v1/");
    let base_with_version = if has_version_path {
        base.to_string()
    } else {
        format!("{base}/v1beta")
    };
    let url = format!("{}/models", base_with_version.trim_end_matches('/'));
    let api_key = input.api_key.trim();

    if api_key.contains('\r') || api_key.contains('\n') {
        return Err("API key contains newline characters. Please paste a single-line token.".to_string());
    }
    if matches!(api_key, "..." | "***" | "•••" | "···") {
        return Err("API key is still a placeholder ('...' / '***'). Please paste the real token.".to_string());
    }

    let api_key_header = HeaderValue::from_str(api_key)
        .map_err(|err| format!("Build x-goog-api-key header failed: {err}"))?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|err| format!("Build HTTP client failed: {err}"))?;

    let resp = client
        .get(&url)
        .header("x-goog-api-key", api_key_header)
        .send()
        .await
        .map_err(|err| format!("Fetch Gemini model list failed ({url}): {err}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let raw = resp.text().await.unwrap_or_default();
        let snippet = raw.chars().take(600).collect::<String>();
        return Err(format!(
            "Fetch Gemini model list failed: {url} -> {status} | {snippet}"
        ));
    }

    let body = resp
        .json::<GeminiNativeModelListResponse>()
        .await
        .map_err(|err| format!("Parse Gemini model list failed ({url}): {err}"))?;

    let mut models = body
        .models
        .into_iter()
        .map(|item| item.name.trim().to_string())
        .filter(|name| !name.is_empty())
        .map(|name| name.trim_start_matches("models/").to_string())
        .collect::<Vec<_>>();
    models.sort();
    models.dedup();
    Ok(models)
}

async fn fetch_models_anthropic(input: &RefreshModelsInput) -> Result<Vec<String>, String> {
    let base = input.base_url.trim().trim_end_matches('/');
    let base_with_version = if base.ends_with("/v1") {
        base.to_string()
    } else {
        format!("{base}/v1")
    };
    let url = format!("{}/models", base_with_version.trim_end_matches('/'));
    let api_key = input.api_key.trim();

    if api_key.contains('\r') || api_key.contains('\n') {
        return Err("API key contains newline characters. Please paste a single-line token.".to_string());
    }
    if matches!(api_key, "..." | "***" | "•••" | "···") {
        return Err("API key is still a placeholder ('...' / '***'). Please paste the real token.".to_string());
    }

    let api_key_header = HeaderValue::from_str(api_key)
        .map_err(|err| format!("Build x-api-key header failed: {err}"))?;
    let anthropic_version = HeaderValue::from_static("2023-06-01");

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|err| format!("Build HTTP client failed: {err}"))?;

    let resp = client
        .get(&url)
        .header("x-api-key", api_key_header)
        .header("anthropic-version", anthropic_version)
        .send()
        .await
        .map_err(|err| format!("Fetch Anthropic model list failed ({url}): {err}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let raw = resp.text().await.unwrap_or_default();
        let snippet = raw.chars().take(600).collect::<String>();
        return Err(format!(
            "Fetch Anthropic model list failed: {url} -> {status} | {snippet}"
        ));
    }

    let body = resp
        .json::<AnthropicModelListResponse>()
        .await
        .map_err(|err| format!("Parse Anthropic model list failed ({url}): {err}"))?;

    let mut models = body
        .data
        .into_iter()
        .map(|item| item.id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect::<Vec<_>>();
    models.sort();
    models.dedup();
    Ok(models)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelRefreshStrategy {
    OpenAi,
    GeminiNative,
    AnthropicNative,
    CodexBuiltin,
    GenaiAdapter(genai::adapter::AdapterKind),
}

fn codex_builtin_models() -> Vec<String> {
    vec![
        "gpt-6-astra".to_string(),
        "gpt-6-sol".to_string(),
        "gpt-6-luna".to_string(),
        "gpt-5.6-sol".to_string(),
        "gpt-5.6-terra".to_string(),
        "gpt-5.6-luna".to_string(),
        "gpt-5.5".to_string(),
        "gpt-5.4".to_string(),
        "gpt-5.4-mini".to_string(),
        "gpt-5.3-codex".to_string(),
    ]
}

#[tauri::command]
async fn codex_get_builtin_models(
    state: State<'_, AppState>,
    input: CodexBuiltinModelsInput,
) -> Result<Vec<String>, String> {
    codex_get_builtin_models_inner(&state, input).await
}

/// 面板下拉用的 Codex 模型清单：官方账号走网络实调，失败回内置。
/// custom_url / 非 Codex / 无可用供应商直接回内置（不发请求）。
async fn codex_get_builtin_models_inner(
    state: &AppState,
    input: CodexBuiltinModelsInput,
) -> Result<Vec<String>, String> {
    let fallback = || codex_builtin_models();
    let auth = match resolve_codex_api_auth_by_id(state, input.provider_id.as_deref()).await {
        Ok(auth) => auth,
        Err(err) => {
            runtime_log_warn(format!("[系统] 凭证不可用，回落内置名单：{err}"));
            return Ok(fallback());
        }
    };
    if auth.is_custom_url {
        return Ok(fallback());
    }
    let models = match fetch_codex_backend_models_with_auth(&state.shared_http_client, &auth).await {
        Ok(models) => models,
        Err(err) => {
            runtime_log_warn(format!("[系统] 实调失败，回落：{err}"));
            let cached = codex_backend_models_cache_read(&codex_backend_models_cache_key(&auth));
            return Ok(cached.unwrap_or_else(fallback));
        }
    };
    codex_backend_models_cache_write(&codex_backend_models_cache_key(&auth), models.clone());
    Ok(models)
}

/// 带账号维度的内存缓存键：account_id 优先，否则 token 指纹（Plus/Pro 模型集不同）。
fn codex_backend_models_cache_key(auth: &CodexImageAuth) -> String {
    auth.account_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            use base64::Engine as _;
            use sha2::Digest;
            let digest = sha2::Sha256::digest(auth.access_token.as_bytes());
            format!(
                "tok:{}",
                base64::engine::general_purpose::STANDARD.encode(digest)
            )
        })
}

/// 纯网络层：GET {base}/models?client_version + 解析。缓存命中直接返回，不发请求。
/// 不碰 AppState/config，测试用本地假服务器直调。
async fn fetch_codex_backend_models_with_auth(
    client: &reqwest::Client,
    auth: &CodexImageAuth,
) -> Result<Vec<String>, String> {
    let cache_key = codex_backend_models_cache_key(auth);
    if let Some(hit) = codex_backend_models_cache_read(&cache_key) {
        return Ok(hit);
    }
    let base = auth.base_url.trim().trim_end_matches('/');
    let url = format!("{base}/models?client_version={CODEX_PRESET_VERSION}");
    let mut request = client
        .get(&url)
        .bearer_auth(auth.access_token.trim())
        .timeout(std::time::Duration::from_secs(20));
    for (name, value) in codex_backend_identity_headers(auth)
        .map_err(|err| format!("请求头构造失败：{err}"))?
    {
        request = request.header(name, value);
    }
    let resp = request
        .send()
        .await
        .map_err(|err| format!("网络失败：{err}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let snippet = resp.text().await.unwrap_or_default().chars().take(300).collect::<String>();
        return Err(format!("后端返回 {status}：{snippet}"));
    }
    let value = resp
        .json::<Value>()
        .await
        .map_err(|err| format!("响应解析失败：{err}"))?;
    let models = parse_codex_backend_models(&value);
    if models.is_empty() {
        return Err("后端返回空清单".to_string());
    }
    codex_backend_models_cache_write(&cache_key, models.clone());
    Ok(models)
}

/// 解析 magpie parseCodexModels 结构（codex_models.go:185）：
/// visibility=="hide" 跳过，按 priority 排序，取 slug；spark 模型按既有口径丢弃。
fn parse_codex_backend_models(value: &Value) -> Vec<String> {
    let mut scored = value
        .get("models")
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter_map(|item| {
                    let slug = item.get("slug").and_then(Value::as_str)?.trim().to_string();
                    if slug.is_empty() {
                        return None;
                    }
                    if item
                        .get("visibility")
                        .and_then(Value::as_str)
                        .map(|visibility| visibility.trim().eq_ignore_ascii_case("hide"))
                        .unwrap_or(false)
                    {
                        return None;
                    }
                    if is_codex_spark_model(&slug) {
                        return None;
                    }
                    let priority = item.get("priority").and_then(Value::as_i64).unwrap_or(i64::MAX);
                    Some((priority, slug))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    scored.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    scored.into_iter().map(|(_, slug)| slug).collect()
}

fn codex_backend_models_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<String>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Vec<String>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn codex_backend_models_cache_read(key: &str) -> Option<Vec<String>> {
    codex_backend_models_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.get(key).cloned())
}

fn codex_backend_models_cache_write(key: &str, models: Vec<String>) {
    if let Ok(mut cache) = codex_backend_models_cache().lock() {
        cache.insert(key.to_string(), models);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodexBuiltinModelsInput {
    #[serde(default)]
    provider_id: Option<String>,
}

fn push_unique_refresh_strategy(
    strategies: &mut Vec<ModelRefreshStrategy>,
    strategy: ModelRefreshStrategy,
) {
    if !strategies.contains(&strategy) {
        strategies.push(strategy);
    }
}

fn inferred_model_refresh_strategy_from_base_url(base_url: &str) -> Option<ModelRefreshStrategy> {
    let adapter_kind = resolve_adapter_kind_from_base_url(base_url)?;
    Some(match adapter_kind {
        genai::adapter::AdapterKind::OpenAIResp => ModelRefreshStrategy::CodexBuiltin,
        genai::adapter::AdapterKind::Gemini => ModelRefreshStrategy::GeminiNative,
        genai::adapter::AdapterKind::Anthropic => ModelRefreshStrategy::AnthropicNative,
        genai::adapter::AdapterKind::OpenAI | genai::adapter::AdapterKind::DeepSeek => {
            ModelRefreshStrategy::OpenAi
        }
        adapter_kind => ModelRefreshStrategy::GenaiAdapter(adapter_kind),
    })
}

fn model_refresh_strategies(input: &RefreshModelsInput) -> Vec<ModelRefreshStrategy> {
    let mut strategies = Vec::<ModelRefreshStrategy>::new();
    let inferred = inferred_model_refresh_strategy_from_base_url(&input.base_url);
    match input.request_format {
        RequestFormat::Gemini => {
            push_unique_refresh_strategy(&mut strategies, ModelRefreshStrategy::GeminiNative);
        }
        RequestFormat::Anthropic => {
            push_unique_refresh_strategy(&mut strategies, ModelRefreshStrategy::AnthropicNative);
        }
        RequestFormat::Codex => {
            push_unique_refresh_strategy(&mut strategies, ModelRefreshStrategy::CodexBuiltin);
        }
        RequestFormat::MimoAsr => {
            push_unique_refresh_strategy(
                &mut strategies,
                ModelRefreshStrategy::GenaiAdapter(genai::adapter::AdapterKind::Mimo),
            );
            push_unique_refresh_strategy(&mut strategies, ModelRefreshStrategy::OpenAi);
        }
        RequestFormat::Baidu | RequestFormat::BedrockApi | RequestFormat::OpenCodeGo => {
            if let Some(adapter_kind) = input.request_format.genai_adapter_kind() {
                push_unique_refresh_strategy(&mut strategies, ModelRefreshStrategy::GenaiAdapter(adapter_kind));
            }
        }
        RequestFormat::Auto => {
            if let Some(strategy) = inferred {
                push_unique_refresh_strategy(&mut strategies, strategy);
            }
        }
        _ => {
            push_unique_refresh_strategy(&mut strategies, ModelRefreshStrategy::OpenAi);
        }
    }
    for strategy in [
        ModelRefreshStrategy::OpenAi,
        ModelRefreshStrategy::GeminiNative,
        ModelRefreshStrategy::AnthropicNative,
    ] {
        push_unique_refresh_strategy(&mut strategies, strategy);
    }
    if let Some(adapter_kind) = input.request_format.genai_adapter_kind() {
        push_unique_refresh_strategy(&mut strategies, ModelRefreshStrategy::GenaiAdapter(adapter_kind));
    }
    if matches!(input.request_format, RequestFormat::Codex)
        || matches!(inferred, Some(ModelRefreshStrategy::CodexBuiltin))
    {
        push_unique_refresh_strategy(&mut strategies, ModelRefreshStrategy::CodexBuiltin);
    }
    strategies
}

async fn fetch_models_with_strategy(
    input: &RefreshModelsInput,
    strategy: ModelRefreshStrategy,
) -> Result<Vec<String>, String> {
    match strategy {
        ModelRefreshStrategy::OpenAi => fetch_models_openai(input).await,
        ModelRefreshStrategy::GeminiNative => fetch_models_gemini_native(input).await,
        ModelRefreshStrategy::AnthropicNative => fetch_models_anthropic(input).await,
        ModelRefreshStrategy::CodexBuiltin => Ok(codex_builtin_models()),
        ModelRefreshStrategy::GenaiAdapter(adapter_kind) => fetch_models_genai(input, adapter_kind).await,
    }
}

async fn fetch_models_genai(
    input: &RefreshModelsInput,
    adapter_kind: genai::adapter::AdapterKind,
) -> Result<Vec<String>, String> {
    let api_key = input.api_key.trim().to_string();
    if api_key.contains('\r') || api_key.contains('\n') {
        return Err("API key contains newline characters. Please paste a single-line token.".to_string());
    }
    if matches!(api_key.as_str(), "..." | "***" | "•••" | "···") {
        return Err("API key is still a placeholder ('...' / '***'). Please paste the real token.".to_string());
    }
    let mut provider_config = genai::resolver::ProviderConfig::from_auth(
        genai::resolver::AuthData::from_single(api_key),
    );
    let endpoint = normalize_provider_genai_base_url(adapter_kind, &input.base_url);
    if !endpoint.trim().is_empty() {
        provider_config = provider_config.with_endpoint(genai::resolver::Endpoint::from_owned(endpoint));
    }
    let client = genai::Client::builder()
        .with_adapter_kind(adapter_kind)
        .build()
        .map_err(|err| format!("构建 genai 客户端失败: {err}"))?;
    let mut models = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        client.all_model_names(adapter_kind, provider_config),
    )
    .await
    .map_err(|_| format!("Fetch genai model list timed out: {adapter_kind}"))?
    .map_err(|err| format!("Fetch genai model list failed ({adapter_kind}): {err}"))?;
    models.sort();
    models.dedup();
    Ok(models)
}

fn model_id_exact_match(requested_model: &str, candidate_model: &str) -> bool {
    let requested = requested_model.trim();
    let candidate = candidate_model.trim();
    if requested.is_empty() || candidate.is_empty() {
        return false;
    }
    if candidate == requested || candidate.eq_ignore_ascii_case(requested) {
        return true;
    }
    for sep in ['/', ':'] {
        if let Some((_, suffix)) = candidate.split_once(sep) {
            let suffix = suffix.trim();
            if suffix == requested || suffix.eq_ignore_ascii_case(requested) {
                return true;
            }
        }
    }
    let requested_norm = normalize_model_id(requested);
    let candidate_norm = normalize_model_id(candidate);
    if requested_norm.is_empty() || candidate_norm.is_empty() {
        return false;
    }
    if candidate_norm == requested_norm {
        return true;
    }
    for sep in ['/', ':'] {
        if let Some((_, suffix)) = candidate.split_once(sep) {
            let suffix_norm = normalize_model_id(suffix.trim());
            if suffix_norm == requested_norm {
                return true;
            }
        }
    }
    false
}

fn normalize_model_id(input: &str) -> String {
    input
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect::<String>()
}

/// 模型名带命名空间前缀（`codex/gpt-6.2-sol`、`cn:deepseek-v4.1-flash`）时，
/// 取前缀与裸模型名：优先按 `/` 切，没有 `/` 再按 `:` 切（`:free` 这种网关后缀不算命名空间）。
fn split_model_namespace_prefix(requested_model: &str) -> Option<(&str, &str)> {
    let trimmed = requested_model.trim();
    if let Some((prefix, bare)) = trimmed.rsplit_once('/') {
        let prefix = prefix.trim();
        let bare = bare.trim();
        if !prefix.is_empty() && !bare.is_empty() {
            return Some((prefix, bare));
        }
    }
    let (prefix, bare) = trimmed.rsplit_once(':')?;
    let prefix = prefix.trim();
    let bare = bare.trim();
    if prefix.is_empty() || bare.is_empty() || bare.eq_ignore_ascii_case("free") {
        return None;
    }
    Some((prefix, bare))
}

fn normalize_provider_key(value: &str) -> String {
    normalize_model_id(value)
}

/// 官方模型 provider 列表：models.dev 里至少有两个模型的 `canonical_model_id` 指回自己的 provider，
/// 即模型方自己运营的官方端点（OpenAI、DeepSeek、Google、Meta、Alibaba/Qwen、MiniMax 等），
/// 而不是 OpenRouter、Cortecs 这类网关或聚合商。
fn official_model_provider_ids(
    providers: &serde_json::Map<String, Value>,
) -> std::collections::HashSet<String> {
    let mut official = std::collections::HashSet::new();
    for (provider_id, provider_value) in providers {
        let Some(models_obj) = provider_value
            .as_object()
            .and_then(|provider_obj| provider_obj.get("models"))
            .and_then(Value::as_object)
        else {
            continue;
        };
        let provider_key = normalize_provider_key(provider_id);
        if provider_key.is_empty() {
            continue;
        }
        let mut self_canonical_count = 0usize;
        for model_value in models_obj.values() {
            let Some(model_obj) = model_value.as_object() else {
                continue;
            };
            let Some(canonical) = model_obj.get("canonical_model_id").and_then(Value::as_str) else {
                continue;
            };
            let Some((canonical_provider, _)) = canonical.trim().split_once('/') else {
                continue;
            };
            if normalize_provider_key(canonical_provider) == provider_key {
                self_canonical_count += 1;
            }
        }
        if self_canonical_count >= 2 {
            official.insert(provider_id.clone());
        }
    }
    official
}

/// OpenRouter 是全量聚合方：官方列表里也没有同名模型时，最后到它这里按同名模型兜底。
fn openrouter_model_provider_ids(
    providers: &serde_json::Map<String, Value>,
) -> std::collections::HashSet<String> {
    let mut ids = std::collections::HashSet::new();
    for (provider_id, provider_value) in providers {
        let key_matches = normalize_provider_key(provider_id) == "openrouter";
        let name_matches = provider_value
            .as_object()
            .and_then(|provider_obj| provider_obj.get("name"))
            .and_then(Value::as_str)
            .map(|name| normalize_provider_key(name) == "openrouter")
            .unwrap_or(false);
        if key_matches || name_matches {
            ids.insert(provider_id.clone());
        }
    }
    ids
}

/// 去掉网关给模型加的 `-free` / `:free` 后缀（如 `mimo-v2.6-flash-free`、`minimax-m2.7:free`）。
fn strip_free_model_suffix(model: &str) -> Option<&str> {
    let trimmed = model.trim();
    let lower = trimmed.to_ascii_lowercase();
    for suffix in ["-free", ":free"] {
        if lower.ends_with(suffix) {
            let stripped = trimmed[..trimmed.len() - suffix.len()].trim();
            if !stripped.is_empty() && stripped != trimmed {
                return Some(stripped);
            }
        }
    }
    None
}

/// 精准匹配失败时的候选名字变体：去命名空间前缀、去 `-free` / `:free` 后缀及两者的组合，按顺序去重。
fn model_name_fallback_variants(requested_model: &str) -> Vec<String> {
    let requested = requested_model.trim();
    let mut variants = Vec::<String>::new();
    let mut push = |value: Option<&str>| {
        let Some(value) = value.map(str::trim) else {
            return;
        };
        if value.is_empty() || value == requested || variants.iter().any(|item| item == value) {
            return;
        }
        variants.push(value.to_string());
    };
    let bare = split_model_namespace_prefix(requested).map(|(_, bare)| bare);
    push(bare);
    if let Some(without_free) = strip_free_model_suffix(requested) {
        push(Some(without_free));
        push(split_model_namespace_prefix(without_free).map(|(_, bare)| bare));
    }
    if let Some(bare) = bare {
        push(strip_free_model_suffix(bare));
    }
    variants
}

fn collect_model_metadata_candidates(
    providers: &serde_json::Map<String, Value>,
    requested_model: &str,
    allowed_providers: Option<&std::collections::HashSet<String>>,
) -> Vec<ModelMetadataCandidate> {
    let mut candidates = Vec::<ModelMetadataCandidate>::new();
    for (provider_id, provider_value) in providers {
        if let Some(allowed) = allowed_providers {
            if !allowed.contains(provider_id) {
                continue;
            }
        }
        let Some(provider_obj) = provider_value.as_object() else {
            continue;
        };
        let Some(models_obj) = provider_obj.get("models").and_then(Value::as_object) else {
            continue;
        };
        let provider_api = provider_obj
            .get("api")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let provider_name = provider_obj
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        for (model_id, model_value) in models_obj
            .iter()
            .filter(|(model_id, _)| model_id_exact_match(requested_model, model_id))
        {
            let Some(model_obj) = model_value.as_object() else {
                continue;
            };
            let limit_obj = model_obj.get("limit").and_then(Value::as_object);
            let context_window_tokens = limit_obj
                .and_then(|limit| limit.get("context"))
                .and_then(Value::as_u64)
                .map(|v| v.min(u64::from(u32::MAX)) as u32);
            let max_output_tokens = limit_obj
                .and_then(|limit| limit.get("output"))
                .and_then(Value::as_u64)
                .map(|v| v.min(u64::from(u32::MAX)) as u32);
            let input_modalities = model_obj
                .get("modalities")
                .and_then(Value::as_object)
                .and_then(|modalities| modalities.get("input"))
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.to_ascii_lowercase())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let enable_image = input_modalities.iter().any(|item| item.contains("image"));
            let enable_audio = input_modalities.iter().any(|item| item.contains("audio"));
            let enable_video = input_modalities.iter().any(|item| item.contains("video"));
            let enable_tools = model_obj
                .get("tool_call")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let reasoning = model_obj.get("reasoning").and_then(Value::as_bool);
            let reasoning_effort_options = parse_reasoning_effort_options(model_obj);
            let documentation_url = parse_documentation_url(provider_obj)
                .or_else(|| parse_documentation_url(model_obj));
            candidates.push(ModelMetadataCandidate {
                provider_id: provider_id.clone(),
                provider_name: provider_name.clone(),
                provider_api: provider_api.clone(),
                model_id: model_id.to_string(),
                context_window_tokens,
                max_output_tokens,
                enable_image,
                enable_tools,
                enable_audio,
                enable_video,
                reasoning,
                reasoning_effort_options,
                documentation_url,
            });
        }
    }
    candidates
}

/// 在 models.dev 里按名字找模型元数据候选：
/// 1. 先按完整名字精准命中（全部 provider）；
/// 2. 找不到时降级到官方模型列表，用去前缀 / 去 `-free` 后的同名模型对齐官方能力；
/// 3. 官方列表也没有同名模型时，直接到 OpenRouter 里找同名模型。
fn lookup_model_metadata_candidates(
    providers: &serde_json::Map<String, Value>,
    requested_model: &str,
) -> Vec<ModelMetadataCandidate> {
    let exact_candidates = collect_model_metadata_candidates(providers, requested_model, None);
    if !exact_candidates.is_empty() {
        return exact_candidates;
    }
    let variants = model_name_fallback_variants(requested_model);
    if variants.is_empty() {
        return exact_candidates;
    }
    let official_providers = official_model_provider_ids(providers);
    for variant in &variants {
        let official_candidates =
            collect_model_metadata_candidates(providers, variant, Some(&official_providers));
        if !official_candidates.is_empty() {
            return official_candidates;
        }
    }
    let openrouter_providers = openrouter_model_provider_ids(providers);
    for variant in &variants {
        let openrouter_candidates =
            collect_model_metadata_candidates(providers, variant, Some(&openrouter_providers));
        if !openrouter_candidates.is_empty() {
            return openrouter_candidates;
        }
    }
    exact_candidates
}

#[derive(Debug, Clone)]
struct ModelMetadataCandidate {
    provider_id: String,
    provider_name: String,
    provider_api: String,
    model_id: String,
    context_window_tokens: Option<u32>,
    max_output_tokens: Option<u32>,
    enable_image: bool,
    enable_tools: bool,
    enable_audio: bool,
    enable_video: bool,
    reasoning: Option<bool>,
    reasoning_effort_options: Vec<String>,
    documentation_url: Option<String>,
}

fn normalize_model_metadata_base_url(value: &str) -> String {
    let raw = value.trim();
    let Ok(mut parsed) = reqwest::Url::parse(raw) else {
        return raw
            .trim_end_matches('/')
            .trim_end_matches("/v1")
            .to_string();
    };
    let scheme = parsed.scheme().to_ascii_lowercase();
    let _ = parsed.set_scheme(&scheme);
    if let Some(host) = parsed.host_str() {
        let _ = parsed.set_host(Some(&host.to_ascii_lowercase()));
    }
    let normalized_path = parsed.path().trim_end_matches('/').to_string();
    if normalized_path.eq_ignore_ascii_case("/v1") || normalized_path == "/" {
        parsed.set_path("");
    } else {
        parsed.set_path(&normalized_path);
    }
    parsed.to_string().trim_end_matches('/').to_string()
}

fn select_model_metadata_candidates<'a>(
    candidates: &'a [ModelMetadataCandidate],
    requested_base_url: &str,
) -> (Vec<&'a ModelMetadataCandidate>, Vec<&'a ModelMetadataCandidate>, bool) {
    let url_matched = candidates
        .iter()
        .filter(|candidate| {
            !requested_base_url.is_empty()
                && normalize_model_metadata_base_url(&candidate.provider_api) == requested_base_url
        })
        .collect::<Vec<_>>();
    if url_matched.is_empty() {
        (candidates.iter().collect(), Vec::new(), false)
    } else {
        (url_matched.clone(), url_matched, true)
    }
}

fn parse_documentation_url(model_obj: &serde_json::Map<String, Value>) -> Option<String> {
    for key in [
        "documentation_url",
        "documentationUrl",
        "docs_url",
        "docsUrl",
        "doc_url",
        "docUrl",
        "docs",
        "doc",
        "website",
        "reference",
        "url",
    ] {
        if let Some(value) = model_obj.get(key).and_then(Value::as_str) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn parse_reasoning_effort_options(model_obj: &serde_json::Map<String, Value>) -> Vec<String> {
    let mut values = Vec::<String>::new();
    let mut has_toggle = false;
    let Some(items) = model_obj.get("reasoning_options").and_then(Value::as_array) else {
        return values;
    };
    for item in items {
        let Some(entry) = item.as_object() else {
            continue;
        };
        let option_type = entry
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        // toggle 表示思考可开关（如 DeepSeek 的 non-thinking mode），映射为可关闭档位 none。
        if option_type == "toggle" {
            has_toggle = true;
            continue;
        }
        if option_type != "effort" {
            continue;
        }
        let Some(raw_values) = entry.get("values") else {
            continue;
        };
        let Some(raw_values) = raw_values.as_array() else {
            continue;
        };
        for raw_value in raw_values {
            let normalized = raw_value
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if normalized.is_empty() || values.iter().any(|item| item == &normalized) {
                continue;
            }
            values.push(normalized);
        }
    }
    // 思考可开关的模型在无 none 档位时补充 none，让前端可以显式关闭思考。
    if has_toggle && !values.iter().any(|item| item == "none") {
        values.insert(0, "none".to_string());
    }
    values
}

fn merge_reasoning_flag(selected_candidates: &[&ModelMetadataCandidate]) -> Option<bool> {
    if selected_candidates.iter().any(|candidate| candidate.reasoning == Some(true)) {
        Some(true)
    } else if selected_candidates
        .iter()
        .any(|candidate| candidate.reasoning == Some(false))
    {
        Some(false)
    } else {
        None
    }
}

fn merge_reasoning_effort_options(selected_candidates: &[&ModelMetadataCandidate]) -> Vec<String> {
    let mut merged = Vec::<String>::new();
    for candidate in selected_candidates {
        for value in &candidate.reasoning_effort_options {
            if merged.iter().any(|item| item == value) {
                continue;
            }
            merged.push(value.clone());
        }
    }
    merged
}

fn merge_documentation_url(selected_candidates: &[&ModelMetadataCandidate]) -> Option<String> {
    selected_candidates
        .iter()
        .filter_map(|candidate| candidate.documentation_url.as_ref())
        .map(|value| value.trim())
        .find(|value| !value.is_empty())
        .map(|value| value.to_string())
}

fn merge_model_metadata_candidates(
    selected_candidates: &[&ModelMetadataCandidate],
    documentation_candidates: &[&ModelMetadataCandidate],
    exact_match: bool,
) -> FetchModelMetadataOutput {
    let provider = selected_candidates
        .first()
        .map(|candidate| candidate.provider_name.clone())
        .filter(|value| !value.is_empty());
    let api = selected_candidates
        .first()
        .map(|candidate| candidate.provider_api.clone())
        .filter(|value| !value.is_empty());
    FetchModelMetadataOutput {
        found: true,
        fuzzy_match: !exact_match,
        provider_name: if exact_match { provider } else { None },
        provider_api: if exact_match { api } else { None },
        matched_model_id: selected_candidates
            .first()
            .map(|candidate| candidate.model_id.clone()),
        context_window_tokens: selected_candidates
            .iter()
            .filter_map(|candidate| candidate.context_window_tokens)
            .max(),
        max_output_tokens: selected_candidates
            .iter()
            .filter_map(|candidate| candidate.max_output_tokens)
            .max(),
        enable_image: Some(selected_candidates.iter().any(|candidate| candidate.enable_image)),
        enable_tools: Some(selected_candidates.iter().any(|candidate| candidate.enable_tools)),
        enable_audio: Some(selected_candidates.iter().any(|candidate| candidate.enable_audio)),
        enable_video: Some(selected_candidates.iter().any(|candidate| candidate.enable_video)),
        reasoning: merge_reasoning_flag(selected_candidates),
        reasoning_effort_options: merge_reasoning_effort_options(selected_candidates),
        documentation_url: merge_documentation_url(documentation_candidates),
    }
}

#[tauri::command]
async fn fetch_model_metadata(
    state: State<'_, AppState>,
    input: FetchModelMetadataInput,
) -> Result<FetchModelMetadataOutput, String> {
    fetch_model_metadata_inner(&state, input).await
}

async fn fetch_model_metadata_inner(
    state: &AppState,
    input: FetchModelMetadataInput,
) -> Result<FetchModelMetadataOutput, String> {
    let requested_model = input.model.trim();
    if requested_model.is_empty() {
        return Err("Model is empty.".to_string());
    }
    let Some(cache) = read_models_dev_cache_only(&state)? else {
        return Ok(FetchModelMetadataOutput {
            found: false,
            fuzzy_match: false,
            provider_name: None,
            provider_api: None,
            matched_model_id: None,
            context_window_tokens: None,
            max_output_tokens: None,
            enable_image: None,
            enable_tools: None,
            enable_audio: None,
            enable_video: None,
            reasoning: None,
            reasoning_effort_options: Vec::new(),
            documentation_url: None,
        });
    };
    let root = cache.payload;
    let providers = root
        .as_object()
        .ok_or_else(|| "Invalid models.dev payload: expected root object.".to_string())?;
    let requested_base_url = normalize_model_metadata_base_url(&input.base_url);
    let candidates = lookup_model_metadata_candidates(providers, requested_model);
    if candidates.is_empty() {
        return Ok(FetchModelMetadataOutput {
            found: false,
            fuzzy_match: false,
            provider_name: None,
            provider_api: None,
            matched_model_id: None,
            context_window_tokens: None,
            max_output_tokens: None,
            enable_image: None,
            enable_tools: None,
            enable_audio: None,
            enable_video: None,
            reasoning: None,
            reasoning_effort_options: Vec::new(),
            documentation_url: None,
        });
    }
    let (selected_candidates, documentation_candidates, exact_match) =
        select_model_metadata_candidates(&candidates, &requested_base_url);
    let merged = merge_model_metadata_candidates(&selected_candidates, &documentation_candidates, exact_match);
    Ok(merged)
}

#[tauri::command]
async fn refresh_models(
    state: State<'_, AppState>,
    input: RefreshModelsInput,
) -> Result<Vec<String>, String> {
    refresh_models_inner(&state, input).await
}

async fn refresh_models_inner(
    state: &AppState,
    mut input: RefreshModelsInput,
) -> Result<Vec<String>, String> {
    if input.login_provider.trim() == "grok" && input.api_key.trim().is_empty() {
        let provider_id = input.provider_id.clone().unwrap_or_default();
        let (token, stored_base_url) = resolve_grok_access_token(Path::new(""), &provider_id).await?;
        input.api_key = token;
        input.base_url = grok_oauth_chat_endpoint(&stored_base_url);
    }
    let inferred_strategy = inferred_model_refresh_strategy_from_base_url(&input.base_url);
    let can_refresh_without_api_key = input.request_format.is_codex()
        || matches!(inferred_strategy, Some(ModelRefreshStrategy::CodexBuiltin));
    if !can_refresh_without_api_key && input.api_key.trim().is_empty() {
        return Err("API key is empty.".to_string());
    }
    if input.base_url.trim().is_empty() {
        return Err("Base URL is empty.".to_string());
    }

    if let Err(err) = ensure_models_dev_cache_current(&state).await {
        runtime_log_error(format!(
            "[系统] 刷新模型时更新元数据缓存失败 错误={}",
            err
        ));
    }

    match input.request_format {
        RequestFormat::OpenAITts => Err(
            "Request format 'openai_tts' is for TTS and does not support model list refresh."
                .to_string(),
        ),
        RequestFormat::OpenAIStt => Err(
            "Request format 'openai_stt' is for STT and does not support model list refresh."
                .to_string(),
        ),
        RequestFormat::OpenAIEmbedding => Err(
            "Request format 'openai_embedding' is for embedding and does not support model list refresh."
                .to_string(),
        ),
        RequestFormat::OpenAIRerank | RequestFormat::GeminiEmbedding => Err(
            "Request format is for embedding/rerank and does not support model list refresh."
                .to_string(),
        ),
        _ => {
            let mut errors = Vec::<String>::new();
            for strategy in model_refresh_strategies(&input) {
                match fetch_models_with_strategy(&input, strategy).await {
                    Ok(models) => return Ok(models),
                    Err(err) => {
                        errors.push(format!("{strategy:?}: {err}"));
                    }
                }
            }
            Err(format!("Refresh model list failed: {}", errors.join(" | ")))
        }
    }
}

#[tauri::command]
async fn quick_genai_chat(
    state: State<'_, AppState>,
    input: QuickGenaiChatInput,
) -> Result<String, String> {
    quick_genai_chat_inner(&state, input).await
}

async fn quick_genai_chat_inner(
    state: &AppState,
    input: QuickGenaiChatInput,
) -> Result<String, String> {
    let uses_grok_login = input.login_provider.trim() == "grok";
    // 连接测试也带真实预设：按 providerId 查配置里选中的客户端标识，
    // 与正式对话走同一套注入逻辑，否则测出来的头与真实请求不一致。
    let client_user_agent = input.provider_id.as_deref().and_then(|provider_id| {
        state_read_config_cached(state).ok().and_then(|config| {
            config
                .api_providers
                .into_iter()
                .find(|provider| provider.id == provider_id)
                .and_then(|provider| provider.client_user_agent)
        })
    });
    let base_url = input.base_url.trim();
    let api_key = input.api_key.trim();
    let model = input.model.trim();
    let prompt = input.prompt.trim();
    if base_url.is_empty() && !uses_grok_login {
        return Err("Base URL is empty.".to_string());
    }
    if api_key.is_empty() && !uses_grok_login {
        return Err("API key is empty.".to_string());
    }
    if model.is_empty() {
        return Err("Model is empty.".to_string());
    }
    if prompt.is_empty() {
        return Err("Prompt is empty.".to_string());
    }
    if !input.request_format.is_chat_text() {
        return Err(format!(
            "Request format '{}' is not a chat text format.",
            input.request_format
        ));
    }

    let resolved_api = ResolvedApiConfig {
        login_provider: if uses_grok_login { "grok".to_string() } else { String::new() },
        provider_id: input.provider_id,
        provider_api_keys: vec![api_key.to_string()],
        provider_key_cursor: 0,
        request_format: input.request_format,
        allow_concurrent_requests: true,
        max_concurrent_requests: None,
        base_url: base_url.to_string(),
        api_key: api_key.to_string(),
        model: model.to_string(),
        reasoning_effort: None,
        temperature: None,
        max_output_tokens: Some(16),
        prompt_cache_key: None,
        extra_headers: Vec::new(),
        client_user_agent,
        codex_auth: None,
        codex_custom_api_key: None,
        codex_originator: None,
        codex_residency_requirement: None,
    };
    let prepared = PreparedPrompt {
        preamble: String::new(),
        history_messages: Vec::new(),
        latest_user_text: prompt.to_string(),
        latest_user_meta_text: String::new(),
        latest_user_extra_text: String::new(),
        latest_user_extra_blocks: Vec::new(),
        latest_user_trailing_blocks: Vec::new(),
        latest_images: Vec::new(),
        latest_audios: Vec::new(),
    };
    let started_at = std::time::Instant::now();
    let reply = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        call_model_genai_non_stream(&resolved_api, model, prepared, Some(&state), None, 1),
    )
    .await
    .map_err(|_| "Quick setup connectivity test timed out.".to_string())??;
    // 已切换至调度事件：旧 quick setup 日志不再写入
    let _ = (&reply, &started_at);
    let final_text = reply.final_response_text.trim();
    let text = if final_text.is_empty() {
        reply.assistant_text.trim().to_string()
    } else {
        final_text.to_string()
    };
    Ok(text)
}

fn resolve_model_adapter_kind_label(
    request_format: RequestFormat,
    base_url: &str,
    model_name: &str,
) -> String {
    resolve_model_protocol(
        request_format,
        base_url,
        model_name,
        genai::adapter::AdapterKind::OpenAI,
    )
    .adapter_kind
    .to_string()
}

#[tauri::command]
async fn resolve_model_adapter_kind(
    model_name: String,
    base_url: Option<String>,
    request_format: Option<RequestFormat>,
) -> Result<String, String> {
    Ok(resolve_model_adapter_kind_label(
        request_format.unwrap_or(RequestFormat::Auto),
        base_url.as_deref().unwrap_or_default(),
        &model_name,
    ))
}

#[cfg(test)]
mod model_adapter_kind_tests {
    use super::*;

    #[test]
    fn resolve_model_adapter_kind_label_should_follow_auto_url_then_model() {
        assert_eq!(
            resolve_model_adapter_kind_label(
                RequestFormat::Auto,
                "https://opencode.ai/zen/go/v1",
                "qwen3.7-plus",
            ),
            "OpenCodeGo"
        );
        assert_eq!(
            resolve_model_adapter_kind_label(
                RequestFormat::Auto,
                "https://example.com/v1",
                "minimax-m3:free",
            ),
            "MiniMax"
        );
    }
}

#[cfg(test)]
mod codex_backend_models_tests {
    use super::*;
    use crate::tests::test_chat_runtime_state;
    use httpmock::Method::GET;

    fn test_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build tokio runtime")
    }

    #[test]
    fn parse_should_skip_hide_and_sort_by_priority() {
        let value = serde_json::json!({
            "models": [
                {"slug": "gpt-6-sol", "display_name": "Sol", "visibility": "show", "priority": 20},
                {"slug": "gpt-6-hidden", "display_name": "H", "visibility": "hide", "priority": 1},
                {"slug": "gpt-6-astra", "display_name": "Astra", "visibility": "show", "priority": 5},
                {"slug": "", "display_name": "Empty", "visibility": "show", "priority": 0},
                {"slug": "gpt-5.3-codex-spark", "display_name": "Spark", "visibility": "show", "priority": 0}
            ]
        });
        assert_eq!(
            parse_codex_backend_models(&value),
            vec!["gpt-6-astra".to_string(), "gpt-6-sol".to_string()]
        );
    }

    fn write_test_state_with_codex_provider(
        base_url: &str,
        provider_id: &str,
        auth_file: &std::path::Path,
    ) -> AppState {
        let state = test_chat_runtime_state();
        let config = AppConfig {
            api_providers: vec![ApiProviderConfig {
                id: provider_id.to_string(),
                short_id: None,
                name: "codex-test".to_string(),
                deprecated: false,
                request_format: RequestFormat::Codex,
                allow_concurrent_requests: true,
                max_concurrent_requests: None,
                enable_text: true,
                enable_image: true,
                enable_audio: false,
                enable_video: false,
                enable_tools: true,
                base_url: base_url.to_string(),
                login_provider: String::new(),
                codex_auth_mode: "read_local".to_string(),
                codex_local_auth_path: auth_file.to_string_lossy().to_string(),
                codex_custom_url: None,
                codex_custom_api_key: None,
                codex_originator: default_codex_originator(),
                codex_residency_requirement: None,
                api_keys: Vec::new(),
                key_cursor: 0,
                cached_model_options: Vec::new(),
                models: Vec::new(),
                client_user_agent: None,
                failure_retry_count: 0,
            }],
            ..AppConfig::default()
        };
        state_write_config_cached(&state, &config).expect("write test config");
        state
    }

    fn write_test_auth_file(account_id: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("eca-codex-auth-{}.json", Uuid::new_v4()));
        std::fs::write(
            &path,
            serde_json::json!({
                "tokens": {
                    "access_token": "test-access-token",
                    "account_id": account_id,
                    "expires_at_ms": 9_999_999_999_999i64
                }
            })
            .to_string(),
        )
        .expect("write test auth file");
        path
    }

    fn codex_input(provider_id: &str) -> CodexBuiltinModelsInput {
        CodexBuiltinModelsInput {
            provider_id: Some(provider_id.to_string()),
        }
    }

    #[test]
    fn fetch_should_sort_and_cache() {
        use httpmock::MockServer;
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(GET)
                .path("/models")
                .query_param("client_version", CODEX_PRESET_VERSION)
                .header("originator", "codex_cli_rs");
            then.status(200).json_body(serde_json::json!({
                "models": [
                    {"slug": "gpt-6-sol", "visibility": "show", "priority": 20},
                    {"slug": "gpt-6-hidden", "visibility": "hide", "priority": 1},
                    {"slug": "gpt-6-astra", "visibility": "show", "priority": 5}
                ]
            }));
        });
        let auth = CodexImageAuth {
            access_token: "test-token-cache".to_string(),
            account_id: Some("acct-fetch-cache".to_string()),
            base_url: server.base_url(),
            is_custom_url: false,
        };
        let client = reqwest::Client::new();
        let models = test_runtime()
            .block_on(fetch_codex_backend_models_with_auth(&client, &auth))
            .expect("fetch should succeed");
        mock.assert();
        assert_eq!(models, vec!["gpt-6-astra".to_string(), "gpt-6-sol".to_string()]);

        // 第二次命中内存缓存，不再发请求。
        let cached = test_runtime()
            .block_on(fetch_codex_backend_models_with_auth(&client, &auth))
            .expect("cache should hit");
        assert_eq!(cached, models);
        mock.assert_hits(1);
    }

    #[test]
    fn fetch_should_error_on_backend_failure() {
        use httpmock::MockServer;
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(GET).path("/models");
            then.status(500).body("boom");
        });
        let auth = CodexImageAuth {
            access_token: "test-token-error".to_string(),
            account_id: Some("acct-fetch-error".to_string()),
            base_url: server.base_url(),
            is_custom_url: false,
        };
        let result = test_runtime()
            .block_on(fetch_codex_backend_models_with_auth(&reqwest::Client::new(), &auth));
        mock.assert();
        assert!(result.is_err(), "后端失败必须返回 Err，交由上层回落");
    }

    #[test]
    fn inner_should_fallback_without_request_for_custom_url() {
        // custom_url 中转只代理 /responses，模型清单不发请求，直接回内置。
        let auth_file = write_test_auth_file("acct-custom-url");
        let state = write_test_state_with_codex_provider(
            "https://relay.example/v1",
            "codex-p-custom",
            &auth_file,
        );
        let mut config = state_read_config_cached(&state).expect("read config");
        if let Some(provider) = config.api_providers.first_mut() {
            provider.codex_auth_mode = "custom_url".to_string();
            provider.codex_custom_url = Some("https://relay.example/v1".to_string());
            provider.codex_custom_api_key = Some("relay-key".to_string());
        }
        state_write_config_cached(&state, &config).expect("write config");
        let models = test_runtime()
            .block_on(codex_get_builtin_models_inner(&state, codex_input("codex-p-custom")))
            .expect("custom_url should not fail");
        assert_eq!(models, codex_builtin_models());
        std::fs::remove_file(&auth_file).ok();
    }

    #[test]
    fn inner_should_fallback_without_request_when_provider_missing() {
        // 没有任何可用 Codex 供应商：不发请求，直接回内置。
        let state = test_chat_runtime_state();
        let models = test_runtime()
            .block_on(codex_get_builtin_models_inner(&state, codex_input("missing-provider")))
            .expect("missing provider should not fail");
        assert_eq!(models, codex_builtin_models());
    }
}

#[tauri::command]
async fn test_embedding_connection(
    _state: State<'_, AppState>,
    input: TestEmbeddingConnectionInput,
) -> Result<TestEmbeddingConnectionResult, String> {
    test_embedding_connection_inner(input).await
}

async fn test_embedding_connection_inner(
    input: TestEmbeddingConnectionInput,
) -> Result<TestEmbeddingConnectionResult, String> {
    let base_url = input.base_url.trim();
    let api_key = input.api_key.trim();
    let model = input.model.trim();
    if base_url.is_empty() {
        return Err("Base URL is empty.".to_string());
    }
    if api_key.is_empty() {
        return Err("API key is empty.".to_string());
    }
    if model.is_empty() {
        return Err("Model name is empty.".to_string());
    }
    let kind = match input.request_format {
        RequestFormat::GeminiEmbedding => MemoryProviderKind::GeminiEmbedding,
        RequestFormat::OpenAIRerank => {
            return Err("Rerank format cannot be tested as embedding.".to_string());
        }
        _ => MemoryProviderKind::OpenAIEmbedding,
    };
    let cfg = MemoryProviderApiConfig {
        base_url: base_url.to_string(),
        api_key: api_key.to_string(),
        model: model.to_string(),
    };
    let provider = memory_create_embedding_provider(kind, &cfg, Some(model))?;
    let started = std::time::Instant::now();
    let text = input
        .text
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("embedding connectivity test")
        .to_string();
    let vectors = tokio::task::spawn_blocking(move || provider.embed_batch(&[text]))
        .await
        .map_err(|err| format!("Embedding test failed: {err}"))?
        .map_err(|err| format!("Embedding test failed: {err}"))?;
    let dim = vectors.first().map(|v| v.len()).unwrap_or(0);
    if dim == 0 {
        return Err("Embedding returned zero-dim vector.".to_string());
    }
    let elapsed_ms = started.elapsed().as_millis();
    runtime_log_info(format!(
        "[系统] 类型=嵌入 模型={} 向量维度={} 耗时={}ms",
        model, dim, elapsed_ms
    ));
    Ok(TestEmbeddingConnectionResult {
        vector_dim: dim,
        elapsed_ms,
    })
}

#[tauri::command]
async fn test_rerank_connection(
    _state: State<'_, AppState>,
    input: TestRerankConnectionInput,
) -> Result<TestRerankConnectionResult, String> {
    test_rerank_connection_inner(input).await
}

async fn test_rerank_connection_inner(
    input: TestRerankConnectionInput,
) -> Result<TestRerankConnectionResult, String> {
    let base_url = input.base_url.trim();
    let api_key = input.api_key.trim();
    let model = input.model.trim();
    if base_url.is_empty() {
        return Err("Base URL is empty.".to_string());
    }
    if model.is_empty() {
        return Err("Model name is empty.".to_string());
    }
    if !matches!(input.request_format, RequestFormat::OpenAIRerank) {
        return Err("Request format is not rerank.".to_string());
    }
    let cfg = MemoryProviderApiConfig {
        base_url: base_url.to_string(),
        api_key: api_key.to_string(),
        model: model.to_string(),
    };
    let provider = memory_create_rerank_provider(MemoryProviderKind::VllmRerank, &cfg, Some(model))?;
    let query = input
        .query
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("rerank connectivity test")
        .to_string();
    let documents = input.documents.unwrap_or_else(|| {
        vec![
            "The user prefers concise answers with direct conclusions.".to_string(),
            "The weather forecast is unrelated to the current test.".to_string(),
            "Memory retrieval and rerank settings are being configured.".to_string(),
        ]
    });
    if documents.is_empty() {
        return Err("Rerank documents are empty.".to_string());
    }
    let started = std::time::Instant::now();
    let results = tokio::task::spawn_blocking(move || provider.rerank(&query, &documents, Some(3)))
        .await
        .map_err(|err| format!("Rerank test failed: {err}"))?
        .map_err(|err| format!("Rerank test failed: {err}"))?;
    if results.is_empty() {
        return Err("Rerank returned empty results.".to_string());
    }
    let elapsed_ms = started.elapsed().as_millis();
    runtime_log_info(format!(
        "[系统] 类型=重排 模型={} 结果数={} 耗时={}ms",
        model,
        results.len(),
        elapsed_ms
    ));
    Ok(TestRerankConnectionResult {
        result_count: results.len(),
        elapsed_ms,
    })
}

#[tauri::command]
async fn test_voice_connection(input: TestVoiceConnectionInput) -> Result<TestVoiceConnectionResult, String> {
    test_voice_connection_inner(input).await
}

async fn test_voice_connection_inner(input: TestVoiceConnectionInput) -> Result<TestVoiceConnectionResult, String> {
    let base_url = input.base_url.trim();
    let api_key = input.api_key.trim();
    if base_url.is_empty() {
        return Err("Base URL is empty.".to_string());
    }
    if api_key.is_empty() {
        return Err("API key is empty.".to_string());
    }
    let is_tts = matches!(input.request_format, RequestFormat::OpenAITts);
    let models_url = {
        let base = base_url.trim_end_matches('/');
        let lower = base.to_ascii_lowercase();
        if lower.ends_with("/v1") {
            format!("{base}/models")
        } else if lower.ends_with("/audio/transcriptions") || lower.ends_with("/audio/speech") {
            let prefix = lower
                .rfind("/v1/")
                .map(|idx| &base[..idx])
                .unwrap_or_else(|| {
                    let suffix = if lower.ends_with("/audio/transcriptions") {
                        "/audio/transcriptions"
                    } else {
                        "/audio/speech"
                    };
                    &base[..base.len().saturating_sub(suffix.len())]
                })
                .trim_end_matches('/');
            format!("{prefix}/v1/models")
        } else {
            format!("{base}/v1/models")
        }
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|err| format!("Build HTTP client failed: {err}"))?;
    let started = std::time::Instant::now();
    let resp = client
        .get(&models_url)
        .bearer_auth(api_key)
        .send()
        .await
        .map_err(|err| format!("Voice endpoint unreachable: {err}"))?;
    let elapsed_ms = started.elapsed().as_millis();
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let snippet = body.chars().take(300).collect::<String>();
        return Err(format!("{status}: {snippet}"));
    }
    let kind = if is_tts { "TTS" } else { "STT" };
    runtime_log_info(format!(
        "[系统] 类型={} 耗时={}ms",
        kind, elapsed_ms
    ));
    Ok(TestVoiceConnectionResult { elapsed_ms })
}

#[cfg(test)]
mod model_metadata_selection_tests {
    use super::*;

    fn candidate(
        provider_api: &str,
        context_window_tokens: u32,
        max_output_tokens: u32,
        enable_audio: bool,
        enable_video: bool,
    ) -> ModelMetadataCandidate {
        ModelMetadataCandidate {
            provider_id: "mimo".to_string(),
            provider_name: "mimo".to_string(),
            provider_api: provider_api.to_string(),
            model_id: "mimo-v2.5".to_string(),
            context_window_tokens: Some(context_window_tokens),
            max_output_tokens: Some(max_output_tokens),
            enable_image: true,
            enable_tools: true,
            enable_audio,
            enable_video,
            reasoning: None,
            reasoning_effort_options: Vec::new(),
            documentation_url: None,
        }
    }

    #[test]
    fn codex_builtin_models_should_keep_gpt_55_and_gpt_56_models() {
        let models = codex_builtin_models();

        for model in [
            "gpt-6-astra",
            "gpt-6-sol",
            "gpt-6-luna",
            "gpt-5.6-sol",
            "gpt-5.6-terra",
            "gpt-5.6-luna",
            "gpt-5.5",
            "gpt-5.4",
            "gpt-5.4-mini",
            "gpt-5.3-codex",
        ] {
            assert!(models.iter().any(|item| item == model), "missing model: {model}");
        }
    }

    #[test]
    fn model_metadata_should_prefer_candidates_with_exact_provider_api_url() {
        let candidates = vec![
            candidate("", 1_050_000, 131_100, false, false),
            candidate(
                "https://token-plan-cn.xiaomimimo.com/v1",
                1_048_576,
                131_072,
                true,
                true,
            ),
        ];
        let requested_base_url =
            normalize_model_metadata_base_url("https://token-plan-cn.xiaomimimo.com/v1/");

        let (selected, documentation_candidates, strategy) =
            select_model_metadata_candidates(&candidates, &requested_base_url);
        let merged = merge_model_metadata_candidates(&selected, &documentation_candidates, strategy);

        assert!(strategy, "URL 精准匹配时应为 exact_match");
        assert_eq!(selected.len(), 1);
        assert_eq!(
            selected[0].provider_api,
            "https://token-plan-cn.xiaomimimo.com/v1"
        );
        assert_eq!(merged.context_window_tokens, Some(1_048_576));
        assert_eq!(merged.enable_audio, Some(true));
        assert_eq!(merged.enable_video, Some(true));
    }

    #[test]
    fn model_metadata_should_treat_root_and_v1_as_same_provider_api() {
        let candidates = vec![candidate(
            "https://api.deepseek.com",
            256_000,
            8_192,
            true,
            false,
        )];
        let requested_base_url =
            normalize_model_metadata_base_url("https://api.deepseek.com/v1");

        let (selected, _documentation_candidates, strategy) =
            select_model_metadata_candidates(&candidates, &requested_base_url);

        assert!(strategy, "根路径与 v1 视为同一 provider 时应为 exact_match");
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].provider_api, "https://api.deepseek.com");
    }

    #[test]
    fn model_metadata_should_keep_documentation_url_from_selected_candidate() {
        let mut exact = candidate(
            "https://api.deepseek.com",
            256_000,
            8_192,
            true,
            false,
        );
        exact.documentation_url = Some("https://api-docs.deepseek.com".to_string());
        let mut fallback = candidate("", 512_000, 16_384, false, false);
        fallback.documentation_url = Some("https://fallback.invalid".to_string());
        let requested_base_url =
            normalize_model_metadata_base_url("https://api.deepseek.com/v1");

        let binding = [fallback, exact];
        let (selected, documentation_candidates, strategy) =
            select_model_metadata_candidates(&binding, &requested_base_url);
        let merged = merge_model_metadata_candidates(&selected, &documentation_candidates, strategy);

        assert_eq!(
            merged.documentation_url.as_deref(),
            Some("https://api-docs.deepseek.com")
        );
    }

    #[test]
    fn model_metadata_should_merge_all_candidates_when_provider_api_url_is_unknown() {
        let mut first = candidate("", 1_050_000, 131_100, false, false);
        first.documentation_url = Some("https://wrong.example.com/docs".to_string());
        let mut second = candidate(
            "https://api.xiaomimimo.com/v1",
            1_048_576,
            131_072,
            true,
            true,
        );
        second.documentation_url = Some("https://api.xiaomimimo.com/docs".to_string());
        let candidates = vec![first, second];
        let requested_base_url = normalize_model_metadata_base_url("https://proxy.example.com/v1");

        let (selected, documentation_candidates, strategy) =
            select_model_metadata_candidates(&candidates, &requested_base_url);
        let merged = merge_model_metadata_candidates(&selected, &documentation_candidates, strategy);

        assert!(!strategy, "URL 未匹配时应为模糊合并");
        assert_eq!(selected.len(), 2);
        assert_eq!(merged.context_window_tokens, Some(1_050_000));
        assert_eq!(merged.max_output_tokens, Some(131_100));
        assert_eq!(merged.enable_audio, Some(true));
        assert_eq!(merged.enable_video, Some(true));
        assert_eq!(merged.documentation_url, None);
    }

    #[test]
    fn model_metadata_base_url_should_treat_v1_and_root_as_same_provider_api() {
        assert_eq!(
            normalize_model_metadata_base_url("https://api.example.com/V1"),
            normalize_model_metadata_base_url("https://api.example.com/v1"),
        );
    }

    #[test]
    fn parse_reasoning_effort_options_should_add_none_when_toggle_present() {
        // DeepSeek 声明：toggle(可关闭思考) + effort(low/high/max)
        let obj = serde_json::json!({
            "reasoning_options": [
                { "type": "toggle" },
                { "type": "effort", "values": ["low", "high", "max"] }
            ]
        });
        let map = obj.as_object().unwrap().clone();
        let options = parse_reasoning_effort_options(&map);
        assert_eq!(options, vec!["none", "low", "high", "max"]);
    }

    #[test]
    fn parse_reasoning_effort_options_should_not_duplicate_none() {
        let obj = serde_json::json!({
            "reasoning_options": [
                { "type": "toggle" },
                { "type": "effort", "values": ["none", "high"] }
            ]
        });
        let map = obj.as_object().unwrap().clone();
        let options = parse_reasoning_effort_options(&map);
        assert_eq!(options, vec!["none", "high"]);
    }

    #[test]
    fn parse_reasoning_effort_options_without_toggle_should_keep_effort_values() {
        let obj = serde_json::json!({
            "reasoning_options": [
                { "type": "effort", "values": ["low", "high"] }
            ]
        });
        let map = obj.as_object().unwrap().clone();
        let options = parse_reasoning_effort_options(&map);
        assert_eq!(options, vec!["low", "high"]);
    }

    #[test]
    fn split_model_namespace_prefix_should_strip_leading_gateway_prefix() {
        assert_eq!(
            split_model_namespace_prefix("codex/gpt-6.2-sol"),
            Some(("codex", "gpt-6.2-sol"))
        );
        assert_eq!(
            split_model_namespace_prefix("opencode-go/mimo-v2.6-flash"),
            Some(("opencode-go", "mimo-v2.6-flash"))
        );
        // 无前缀或两段有一端为空都不算带前缀
        assert_eq!(split_model_namespace_prefix("gpt-6.2-sol"), None);
        assert_eq!(split_model_namespace_prefix("/gpt-6.2-sol"), None);
        assert_eq!(split_model_namespace_prefix("codex/"), None);
        // 冒号命名空间（区域前缀）同样剥离，`:free` 后缀不算命名空间
        assert_eq!(
            split_model_namespace_prefix("cn:deepseek-v4.1-flash"),
            Some(("cn", "deepseek-v4.1-flash"))
        );
        assert_eq!(split_model_namespace_prefix("mimo-v2.5:free"), None);
    }

    #[test]
    fn model_name_fallback_variants_should_strip_namespace_and_free_suffix() {
        assert_eq!(
            model_name_fallback_variants("codex/gpt-6.2-sol"),
            vec!["gpt-6.2-sol"]
        );
        let variants = model_name_fallback_variants("opencode-go/mimo-v2.6-flash-free");
        assert!(variants.iter().any(|item| item == "mimo-v2.6-flash-free"));
        assert!(variants.iter().any(|item| item == "mimo-v2.6-flash"));
        assert_eq!(
            model_name_fallback_variants("minimax/minimax-m2.7:free").last().map(String::as_str),
            Some("minimax-m2.7")
        );
        assert_eq!(strip_free_model_suffix("gpt-6.2-sol"), None);
        assert_eq!(strip_free_model_suffix("mimo-v2.6-flash-free"), Some("mimo-v2.6-flash"));
    }

    #[test]
    fn official_model_provider_ids_should_keep_vendors_and_drop_gateways() {
        let providers = serde_json::json!({
            "openai": {
                "name": "OpenAI",
                "models": {
                    "gpt-a": { "canonical_model_id": "openai/gpt-a" },
                    "gpt-b": { "canonical_model_id": "openai/gpt-b" }
                }
            },
            "xiaomi": {
                "name": "Xiaomi",
                "models": {
                    "mimo-a": { "canonical_model_id": "xiaomi/mimo-a" },
                    "mimo-b": { "canonical_model_id": "xiaomi/mimo-b" }
                }
            },
            "opencode-go": {
                "name": "OpenCode Go",
                "models": {
                    "gpt-a": { "canonical_model_id": "openai/gpt-a" },
                    "mimo-a": { "canonical_model_id": "xiaomi/mimo-a" }
                }
            },
            "vivgrid": {
                "name": "Vivgrid",
                "models": {
                    "own-model": { "canonical_model_id": "vivgrid/own-model" },
                    "gpt-a": { "canonical_model_id": "openai/gpt-a" }
                }
            }
        });
        let official = official_model_provider_ids(providers.as_object().unwrap());
        assert!(official.contains("openai"));
        assert!(official.contains("xiaomi"));
        assert!(!official.contains("opencode-go"));
        assert!(!official.contains("vivgrid"), "只有一个自归模型的聚合商不算官方");
    }

    #[test]
    fn model_metadata_fallback_should_match_prefixed_model_against_official_list() {
        let providers = serde_json::json!({
            "openai": {
                "name": "OpenAI",
                "models": {
                    "gpt-6.2-sol": {
                        "id": "gpt-6.2-sol",
                        "canonical_model_id": "openai/gpt-6.2-sol",
                        "reasoning": true,
                        "tool_call": true,
                        "modalities": { "input": ["text", "image"] },
                        "limit": { "context": 1050000, "output": 128000 }
                    },
                    "gpt-6.1-sol": { "canonical_model_id": "openai/gpt-6.1-sol" }
                }
            },
            "cortecs": {
                "name": "Cortecs",
                "api": "https://api.cortecs.ai/v1",
                "models": {
                    "gpt-6.2-sol": {
                        "id": "gpt-6.2-sol",
                        "canonical_model_id": "openai/gpt-6.2-sol",
                        "reasoning": true,
                        "tool_call": true,
                        "modalities": { "input": ["text", "image", "audio"] },
                        "limit": { "context": 2000000, "output": 100000 }
                    }
                }
            }
        });
        let providers = providers.as_object().unwrap();

        // 全名 `codex/gpt-6.2-sol` 精准匹配不到，降级到官方列表按裸模型名 gpt-6.2-sol 找
        assert!(collect_model_metadata_candidates(providers, "codex/gpt-6.2-sol", None).is_empty());
        let candidates = lookup_model_metadata_candidates(providers, "codex/gpt-6.2-sol");
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].provider_id, "openai");
        let merged = merge_model_metadata_candidates(&candidates.iter().collect::<Vec<_>>(), &[], false);
        assert_eq!(merged.context_window_tokens, Some(1_050_000));
        assert_eq!(merged.enable_audio, Some(false));
    }

    #[test]
    fn model_metadata_fallback_should_align_prefixed_model_to_official_not_gateway() {
        let providers = serde_json::json!({
            "xiaomi": {
                "name": "Xiaomi",
                "api": "https://api.xiaomimimo.com/v1",
                "models": {
                    "mimo-v2.6-flash": {
                        "id": "mimo-v2.6-flash",
                        "canonical_model_id": "xiaomi/mimo-v2.6-flash",
                        "reasoning": true,
                        "tool_call": true,
                        "modalities": { "input": ["text", "image", "audio", "video"] },
                        "limit": { "context": 1048576, "output": 131072 }
                    },
                    "mimo-v2.6-pro": { "canonical_model_id": "xiaomi/mimo-v2.6-pro" }
                }
            },
            "opencode-go": {
                "name": "OpenCode Go",
                "api": "https://opencode.ai/inference/go/openai/v1",
                "models": {
                    "mimo-v2.6-flash": {
                        "id": "mimo-v2.6-flash",
                        "canonical_model_id": "xiaomi/mimo-v2.6-flash",
                        "reasoning": true,
                        "tool_call": true,
                        "modalities": { "input": ["text", "image", "audio", "video"] },
                        "limit": { "context": 524288, "output": 65536 }
                    },
                    "mimo-v2.6-pro": { "canonical_model_id": "xiaomi/mimo-v2.6-pro" }
                }
            }
        });
        let providers = providers.as_object().unwrap();
        let candidates = lookup_model_metadata_candidates(providers, "opencode-go/mimo-v2.6-flash");
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].provider_id, "xiaomi");
        assert_eq!(candidates[0].provider_api, "https://api.xiaomimimo.com/v1");
        assert_eq!(candidates[0].context_window_tokens, Some(1_048_576));
        assert_eq!(candidates[0].max_output_tokens, Some(131_072));
    }

    #[test]
    fn model_metadata_fallback_should_strip_free_suffix_before_matching_official_list() {
        let providers = serde_json::json!({
            "deepseek": {
                "name": "DeepSeek",
                "api": "https://api.deepseek.com",
                "models": {
                    "deepseek-v4-flash": {
                        "id": "deepseek-v4-flash",
                        "canonical_model_id": "deepseek/deepseek-v4-flash",
                        "reasoning": true,
                        "tool_call": true,
                        "modalities": { "input": ["text"] },
                        "limit": { "context": 1000000, "output": 65536 }
                    },
                    "deepseek-v4-pro": { "canonical_model_id": "deepseek/deepseek-v4-pro" }
                }
            },
            "opencode-go": {
                "name": "OpenCode Go",
                "api": "https://opencode.ai/inference/go/openai/v1",
                "models": {
                    "deepseek-v4-flash-free": {
                        "id": "deepseek-v4-flash-free",
                        "canonical_model_id": "deepseek/deepseek-v4-flash",
                        "limit": { "context": 200000, "output": 32768 }
                    },
                    "deepseek-v4-pro-free": { "canonical_model_id": "deepseek/deepseek-v4-pro" }
                }
            }
        });
        let providers = providers.as_object().unwrap();
        let candidates = lookup_model_metadata_candidates(providers, "opencode-go/deepseek-v4-flash-free");
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].provider_id, "deepseek");
        assert_eq!(candidates[0].context_window_tokens, Some(1_000_000));
        assert!(!candidates[0].enable_audio);
    }

    #[test]
    fn model_metadata_fallback_should_use_openrouter_when_official_list_misses() {
        let providers = serde_json::json!({
            "openai": {
                "name": "OpenAI",
                "models": {
                    "gpt-a": { "canonical_model_id": "openai/gpt-a" },
                    "gpt-b": { "canonical_model_id": "openai/gpt-b" }
                }
            },
            "openrouter": {
                "name": "OpenRouter",
                "api": "https://openrouter.ai/api/v1",
                "models": {
                    "deepseek/deepseek-v4.1-flash": {
                        "id": "deepseek/deepseek-v4.1-flash",
                        "canonical_model_id": "deepseek/deepseek-v4.1-flash",
                        "reasoning": true,
                        "tool_call": true,
                        "modalities": { "input": ["text", "image"] },
                        "limit": { "context": 1048576, "output": 65536 }
                    }
                }
            },
            "cortecs": {
                "name": "Cortecs",
                "models": {
                    "deepseek-v4.1-flash": {
                        "id": "deepseek-v4.1-flash",
                        "limit": { "context": 1 }
                    }
                }
            }
        });
        let providers = providers.as_object().unwrap();

        // 官方列表没有 deepseek-v4.1-flash，直接到 OpenRouter 找同名模型（不取随机网关）
        let candidates = lookup_model_metadata_candidates(providers, "cn:deepseek-v4.1-flash");
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].provider_id, "openrouter");
        assert_eq!(candidates[0].model_id, "deepseek/deepseek-v4.1-flash");
        assert_eq!(candidates[0].context_window_tokens, Some(1_048_576));
        assert!(candidates[0].enable_image);
    }
}
