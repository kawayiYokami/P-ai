// ==================== 配置多文件布局（JSON） ====================
//
// 磁盘布局（相对 config 目录）：
//   app_config.json                   其余全部全局设置
//   providers/<供应商id>.json          每个供应商一个文件，`kind` 区分 api / image / search
//   remote_contacts/<渠道id>.json      每个远程联系人一个文件
//
// 内存里仍是单份 `AppConfig`；本模块只做「边界转换 + 按文件原子写」。
// 模型没有 id：供应商文件里 `models` 是 map，键是模型名，值里不再重复模型名。

const CONFIG_PROVIDERS_DIR_NAME: &str = "providers";
const CONFIG_REMOTE_CONTACTS_DIR_NAME: &str = "remote_contacts";
const CONFIG_KIND_API: &str = "api";
const CONFIG_KIND_IMAGE: &str = "image";
const CONFIG_KIND_SEARCH: &str = "search";

pub(crate) fn config_providers_dir(config_path: &PathBuf) -> PathBuf {
    config_path.with_file_name(CONFIG_PROVIDERS_DIR_NAME)
}

pub(crate) fn config_remote_contacts_dir(config_path: &PathBuf) -> PathBuf {
    config_path.with_file_name(CONFIG_REMOTE_CONTACTS_DIR_NAME)
}

fn read_json_file_value(path: &PathBuf) -> Result<Value, String> {
    let content =
        fs::read_to_string(path).map_err(|err| format!("读取 {} 失败：{err}", path.display()))?;
    serde_json::from_str::<Value>(&content)
        .map_err(|err| format!("解析 {} 失败：{err}", path.display()))
}

/// 写文本到目标文件：先写同目录临时文件再原子替换，避免半截文件被当成有效配置。
fn write_config_file_atomic(path: &PathBuf, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建目录 {} 失败：{err}", parent.display()))?;
    }
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| format!("配置文件路径非法：{}", path.display()))?;
    let tmp = path.with_file_name(format!("{file_name}.tmp"));
    fs::write(&tmp, body).map_err(|err| format!("写临时文件 {} 失败：{err}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        format!("替换 {} 失败：{err}", path.display())
    })
}

/// 内容没变就不写：既避免无谓 IO，也让目录签名只在真有变化时改变。
fn write_json_value_if_changed(path: &PathBuf, value: &Value) -> Result<(), String> {
    let mut body = serde_json::to_string_pretty(value)
        .map_err(|err| format!("序列化 {} 失败：{err}", path.display()))?;
    body.push('\n');
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == body {
            return Ok(());
        }
    }
    write_config_file_atomic(path, &body)
}

/// 供应商落盘形状：顶层加只读 `kind`，`models` 数组转成「模型名 → 模型对象」的 map。
fn provider_file_value<T: Serialize>(kind: &str, provider: &T) -> Result<Value, String> {
    let mut value =
        serde_json::to_value(provider).map_err(|err| format!("序列化供应商失败：{err}"))?;
    let Some(object) = value.as_object_mut() else {
        return Err("供应商序列化结果不是对象".to_string());
    };
    let models = object
        .remove("models")
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let mut models_map = serde_json::Map::new();
    for entry in models.as_array().cloned().unwrap_or_default() {
        let Some(mut entry_object) = entry.as_object().cloned() else {
            continue;
        };
        let model_name = entry_object
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        // 图像生成里的 ComfyUI 工作流可以没有模型名，此时用展示名做键。
        let key = if model_name.is_empty() {
            entry_object
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        } else {
            model_name
        };
        // 只把与键同值的 `model` 省掉；模型名为空时（ComfyUI 工作流）那个空值有语义，
        // 删掉之后读回会把它补成展示名，等于偷偷改了配置。
        if !key.is_empty()
            && entry_object
                .get("model")
                .and_then(Value::as_str)
                .map(|value| !value.trim().is_empty())
                .unwrap_or(false)
        {
            entry_object.remove("model");
        }
        models_map.insert(key, Value::Object(entry_object));
    }
    object.insert("kind".to_string(), Value::String(kind.to_string()));
    object.insert("models".to_string(), Value::Object(models_map));
    Ok(value)
}

/// 供应商读回形状：`models` map 转回数组，模型名回填成元素自己的字段。
fn provider_value_from_disk(value: &mut Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    let Some(Value::Object(models_map)) = object.remove("models") else {
        return;
    };
    let mut models = Vec::new();
    for (model_name, mut entry) in models_map {
        if let Some(entry_object) = entry.as_object_mut() {
            if !entry_object.contains_key("model") {
                entry_object.insert("model".to_string(), Value::String(model_name.clone()));
            }
            if !entry_object.contains_key("name") {
                entry_object.insert("name".to_string(), Value::String(model_name));
            }
        }
        models.push(entry);
    }
    object.insert("models".to_string(), Value::Array(models));
}

/// 供应商文件的解析结果。三类共用 `providers/` 目录，靠只读 `kind` 分派。
enum ParsedProviderFile {
    Api(ApiProviderConfig),
    Image(ImageGenerationProviderConfig),
    Search(SearchEngineConfig),
}

/// 单个供应商文件的解析：与读路径唯一的实现。删除判据也走这里，
/// 两边一旦分叉就会出现「读不进来却被当成已删除」把文件物理清掉。
fn parse_provider_file_value(mut value: Value) -> Result<ParsedProviderFile, String> {
    let Some(object) = value.as_object_mut() else {
        return Err("顶层不是对象".to_string());
    };
    let kind = object
        .remove("kind")
        .and_then(|kind| kind.as_str().map(str::to_string))
        .unwrap_or_default();
    provider_value_from_disk(&mut value);
    match kind.as_str() {
        CONFIG_KIND_API => serde_json::from_value::<ApiProviderConfig>(value)
            .map(ParsedProviderFile::Api)
            .map_err(|err| err.to_string()),
        CONFIG_KIND_IMAGE => serde_json::from_value::<ImageGenerationProviderConfig>(value)
            .map(ParsedProviderFile::Image)
            .map_err(|err| err.to_string()),
        CONFIG_KIND_SEARCH => serde_json::from_value::<SearchEngineConfig>(value)
            .map(ParsedProviderFile::Search)
            .map_err(|err| err.to_string()),
        other => Err(format!("未知的 kind：{other}")),
    }
}

fn provider_file_is_readable(path: &PathBuf) -> Result<(), String> {
    parse_provider_file_value(read_json_file_value(path)?).map(|_| ())
}

fn contact_file_is_readable(path: &PathBuf) -> Result<(), String> {
    let value = read_json_file_value(path)?;
    serde_json::from_value::<RemoteImChannelConfig>(value)
        .map(|_| ())
        .map_err(|err| err.to_string())
}

/// 清掉「已经从配置里移除」的条目文件。
///
/// 只删**读得进来**的文件：新布局正是开放给人手改的位置，一次语法错误加一次保存
/// 就足以把用户写的文件永久清掉。读不进来的文件一律跳过，留给用户自己发现。
fn remove_stale_json_files(
    dir: &PathBuf,
    wanted: &std::collections::HashSet<String>,
    is_readable: fn(&PathBuf) -> Result<(), String>,
) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => return Err(format!("读取目录 {} 失败：{err}", dir.display())),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if !name.ends_with(".json") || wanted.contains(name) {
            continue;
        }
        if let Err(err) = is_readable(&path) {
            runtime_log_warn(format!(
                "[存储] 配置 跳过删除配置文件 来源={} 原因=文件读不进来 错误={err}",
                path.display()
            ));
            continue;
        }
        fs::remove_file(&path)
            .map_err(|err| format!("删除已失效的配置文件 {} 失败：{err}", path.display()))?;
    }
    Ok(())
}

fn write_provider_files(config_path: &PathBuf, config: &AppConfig) -> Result<(), String> {
    let dir = config_providers_dir(config_path);
    fs::create_dir_all(&dir).map_err(|err| format!("创建供应商目录失败：{err}"))?;
    let mut wanted = std::collections::HashSet::<String>::new();
    for provider in &config.api_providers {
        let file_name = format!("{}.json", provider.id);
        let value = provider_file_value(CONFIG_KIND_API, provider)?;
        write_json_value_if_changed(&dir.join(&file_name), &value)?;
        wanted.insert(file_name);
    }
    for provider in &config.image_providers {
        let file_name = format!("{}.json", provider.id);
        let value = provider_file_value(CONFIG_KIND_IMAGE, provider)?;
        write_json_value_if_changed(&dir.join(&file_name), &value)?;
        wanted.insert(file_name);
    }
    for engine in &config.search_engines {
        let file_name = format!("{}.json", engine.id);
        let value = provider_file_value(CONFIG_KIND_SEARCH, engine)?;
        write_json_value_if_changed(&dir.join(&file_name), &value)?;
        wanted.insert(file_name);
    }
    remove_stale_json_files(&dir, &wanted, provider_file_is_readable)
}

fn write_remote_contact_files(config_path: &PathBuf, config: &AppConfig) -> Result<(), String> {
    let dir = config_remote_contacts_dir(config_path);
    fs::create_dir_all(&dir).map_err(|err| format!("创建远程联系人目录失败：{err}"))?;
    let mut wanted = std::collections::HashSet::<String>::new();
    for channel in &config.remote_im_channels {
        let file_name = format!("{}.json", channel.id);
        let mut value = serde_json::to_value(channel)
            .map_err(|err| format!("序列化远程联系人失败：{err}"))?;
        // 启动补号可能早于应用版本迁移，不在这里丢弃仍需搬迁的渠道行为。
        if let Some(fields) = value.as_object_mut() {
            if channel.platform != RemoteImPlatform::QqOfficial {
                fields.remove("qqScenes");
            } else if channel.behavior_settings == RemoteImChannelBehaviorSettings::default() {
                fields.remove("behaviorSettings");
            }
        }
        write_json_value_if_changed(&dir.join(&file_name), &value)?;
        wanted.insert(file_name);
    }
    remove_stale_json_files(&dir, &wanted, contact_file_is_readable)
}

fn read_provider_file_values(config_path: &PathBuf) -> Vec<(String, Value)> {
    let dir = config_providers_dir(config_path);
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return out;
    };
    let mut paths = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("json"))
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        match read_json_file_value(&path) {
            Ok(value) => out.push((path.display().to_string(), value)),
            Err(err) => runtime_log_warn(format!(
                "[存储] 配置 跳过无法解析的供应商文件 来源={} 错误={err}",
                path.display()
            )),
        }
    }
    out
}

fn read_remote_contact_file_values(config_path: &PathBuf) -> Vec<(String, Value)> {
    let dir = config_remote_contacts_dir(config_path);
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return out;
    };
    let mut paths = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("json"))
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        match read_json_file_value(&path) {
            Ok(value) => out.push((path.display().to_string(), value)),
            Err(err) => runtime_log_warn(format!(
                "[存储] 配置 跳过无法解析的远程联系人文件 来源={} 错误={err}",
                path.display()
            )),
        }
    }
    out
}

fn read_app_config_from_files(config_path: &PathBuf) -> Result<AppConfig, String> {
    if !config_path.exists() {
        // 全新安装：没有 `app_config.json` 就是默认配置，不去读目录（目录里不会有东西）。
        // 旧的单文件 TOML 只有迁移模块认得，这里一次也不碰。
        let mut config = AppConfig::default();
        normalize_app_config(&mut config);
        return Ok(config);
    }
    let mut root = read_json_file_value(config_path)?;
    let Some(root_object) = root.as_object_mut() else {
        return Err(format!(
            "{} 的顶层不是 JSON 对象",
            config_path.display()
        ));
    };
    if root_object.contains_key("kind") {
        return Err(format!(
            "{} 里出现了 kind 字段，这是供应商文件的形状",
            config_path.display()
        ));
    }

    let mut api_providers = Vec::new();
    let mut image_providers = Vec::new();
    let mut search_engines = Vec::new();
    for (source, value) in read_provider_file_values(config_path) {
        // 与删除判据共用 `parse_provider_file_value`：两边分叉就会出现
        // 「读不进来却被当成已删除」的物理清除。
        match parse_provider_file_value(value) {
            Ok(ParsedProviderFile::Api(provider)) => api_providers.push(provider),
            Ok(ParsedProviderFile::Image(provider)) => image_providers.push(provider),
            Ok(ParsedProviderFile::Search(engine)) => search_engines.push(engine),
            Err(err) => {
                runtime_log_warn(format!(
                    "[存储] 配置 跳过供应商文件 来源={source} 错误={err}"
                ));
            }
        }
    }
    root_object.insert(
        "apiProviders".to_string(),
        serde_json::to_value(&api_providers)
            .map_err(|err| format!("序列化供应商列表失败：{err}"))?,
    );
    root_object.insert(
        "imageProviders".to_string(),
        serde_json::to_value(&image_providers)
            .map_err(|err| format!("序列化图像供应商列表失败：{err}"))?,
    );
    root_object.insert(
        "searchEngines".to_string(),
        serde_json::to_value(&search_engines)
            .map_err(|err| format!("序列化搜索引擎列表失败：{err}"))?,
    );

    let mut remote_im_channels = Vec::new();
    for (source, value) in read_remote_contact_file_values(config_path) {
        match serde_json::from_value::<RemoteImChannelConfig>(value) {
            Ok(channel) => remote_im_channels.push(channel),
            Err(err) => runtime_log_warn(format!(
                "[存储] 配置 跳过远程联系人文件 来源={source} 错误={err}"
            )),
        }
    }
    root_object.insert(
        "remoteImChannels".to_string(),
        serde_json::to_value(&remote_im_channels)
            .map_err(|err| format!("序列化远程联系人列表失败：{err}"))?,
    );

    let mut config = serde_json::from_value::<AppConfig>(root)
        .map_err(|err| format!("解析 {} 失败：{err}", config_path.display()))?;
    normalize_app_config(&mut config);
    Ok(config)
}

fn write_app_config_to_files(config_path: &PathBuf, config: &AppConfig) -> Result<(), String> {
    let disk = config_snapshot_for_disk(config);
    write_provider_files(config_path, &disk)?;
    write_remote_contact_files(config_path, &disk)?;
    let mut root =
        serde_json::to_value(&disk).map_err(|err| format!("序列化配置失败：{err}"))?;
    if let Some(object) = root.as_object_mut() {
        // 这三个集合（外加远程联系人）已经住在各自文件里，主配置不再重复写。
        object.remove("apiProviders");
        object.remove("imageProviders");
        object.remove("searchEngines");
        object.remove("remoteImChannels");
    }
    write_json_value_if_changed(config_path, &root)
}

fn fold_config_signature_entry(
    path: &PathBuf,
    count: &mut u64,
    newest: &mut Option<std::time::SystemTime>,
) {
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    *count += 1;
    let Ok(modified) = metadata.modified() else {
        return;
    };
    *newest = Some(match *newest {
        Some(current) if current >= modified => current,
        _ => modified,
    });
}

/// 配置失效签名：主文件与两个目录、以及目录内每个文件的 mtime 取最新，外加文件计数。
///
/// 单文件 mtime 不够用了：改一个供应商只动它自己那个文件。目录 mtime 覆盖新增/删除，
/// 逐文件 mtime 覆盖就地改写；计数再兜住「同秒内换了一个文件」这种 mtime 相同的情形。
fn config_files_signature(config_path: &PathBuf) -> (u64, Option<std::time::SystemTime>) {
    let mut count = 0u64;
    let mut newest = None;
    fold_config_signature_entry(config_path, &mut count, &mut newest);
    for dir in [
        config_providers_dir(config_path),
        config_remote_contacts_dir(config_path),
    ] {
        fold_config_signature_entry(&dir, &mut count, &mut newest);
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                fold_config_signature_entry(&entry.path(), &mut count, &mut newest);
            }
        }
    }
    (count, newest)
}
