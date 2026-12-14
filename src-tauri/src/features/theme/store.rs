use std::fs;
use std::path::Path;

use super::types::{ThemeCustomPayload, ThemeManifest};
use crate::{runtime_log_info, runtime_log_warn};

const THEME_MANIFEST_FILE: &str = "theme.json";
const THEME_STYLE_FILE: &str = "theme.css";
/// `theme.json` 体积上限：只放元信息，64 KiB 足够。
pub(super) const THEME_MANIFEST_MAX_BYTES: u64 = 64 * 1024;
/// 单份主题 CSS 上限：整份皮肤一次注入，超过就说明不是一份皮肤。
pub(super) const THEME_STYLE_MAX_BYTES: u64 = 512 * 1024;
/// 主题 id 只允许小写 kebab：首字符字母或数字，其余字母/数字/`-`，总长 1..=48。
const THEME_ID_MAX_LEN: usize = 48;

/// 读取数据根目录下全部可用自定义主题；坏主题逐个跳过并记 warn，不整批失败（R8）。
pub(crate) fn load_custom_themes(theme_root: &Path) -> Vec<ThemeCustomPayload> {
    let entries = match fs::read_dir(theme_root) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(err) => {
            runtime_log_warn(format!(
                "[主题] 自定义主题 读取 失败 目录={}：{err}",
                theme_root.display()
            ));
            return Vec::new();
        }
    };
    let mut themes = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                runtime_log_warn(format!("[主题] 自定义主题 读取 跳过 目录项不可读：{err}"));
                continue;
            }
        };
        // 只认真实子目录：符号链接可能把读取引到数据根之外。
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(err) => {
                runtime_log_warn(format!(
                    "[主题] 自定义主题 读取 跳过 目录项类型不可读：{err}"
                ));
                continue;
            }
        };
        if !file_type.is_dir() {
            continue;
        }
        if let Some(theme) = load_one_theme(&entry.path()) {
            themes.push(theme);
        }
    }
    themes.sort_by(|left, right| left.id.cmp(&right.id));
    runtime_log_info(format!(
        "[主题] 自定义主题 读取 完成 数量={} 目录={}",
        themes.len(),
        theme_root.display()
    ));
    themes
}

fn load_one_theme(dir: &Path) -> Option<ThemeCustomPayload> {
    let dir_name = dir.file_name().and_then(|name| name.to_str())?;

    let manifest_path = dir.join(THEME_MANIFEST_FILE);
    let manifest_text =
        read_bounded_text(&manifest_path, THEME_MANIFEST_MAX_BYTES, THEME_MANIFEST_FILE)?;
    let manifest: ThemeManifest = match serde_json::from_str(&manifest_text) {
        Ok(manifest) => manifest,
        Err(err) => {
            runtime_log_warn(format!(
                "[主题] 自定义主题 读取 跳过 原因=theme.json 解析失败 目录={dir_name}：{err}"
            ));
            return None;
        }
    };

    let manifest_id = manifest
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let id = manifest_id.unwrap_or(dir_name);
    if !is_valid_theme_id(id) {
        runtime_log_warn(format!(
            "[主题] 自定义主题 读取 跳过 原因=非法 id 目录={dir_name} id={id}"
        ));
        return None;
    }
    if let Some(manifest_id) = manifest_id {
        if manifest_id != dir_name {
            runtime_log_warn(format!(
                "[主题] 自定义主题 读取 警告 原因=目录名与清单 id 不一致 目录={dir_name} 清单={manifest_id}：以清单 id 为准"
            ));
        }
    }

    let name = manifest
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(dir_name)
        .to_string();
    let description = manifest
        .description
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(ToOwned::to_owned);

    let css_path = dir.join(THEME_STYLE_FILE);
    let css = read_bounded_text(&css_path, THEME_STYLE_MAX_BYTES, THEME_STYLE_FILE)?;

    Some(ThemeCustomPayload {
        id: id.to_string(),
        name,
        description,
        css,
    })
}

/// 读一份受体积上限约束的文本文件；缺失、非文件、超限或不可读都记 warn 并返回 `None`。
fn read_bounded_text(path: &Path, limit: u64, what: &str) -> Option<String> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(err) => {
            runtime_log_warn(format!(
                "[主题] 自定义主题 读取 跳过 原因={what} 不存在或不可读 路径={}：{err}",
                path.display()
            ));
            return None;
        }
    };
    if !metadata.is_file() {
        runtime_log_warn(format!(
            "[主题] 自定义主题 读取 跳过 原因={what} 不是文件 路径={}",
            path.display()
        ));
        return None;
    }
    if metadata.len() > limit {
        runtime_log_warn(format!(
            "[主题] 自定义主题 读取 跳过 原因={what} 超限 大小={} 上限={limit} 路径={}",
            metadata.len(),
            path.display()
        ));
        return None;
    }
    match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(err) => {
            runtime_log_warn(format!(
                "[主题] 自定义主题 读取 跳过 原因={what} 读取失败 路径={}：{err}",
                path.display()
            ));
            None
        }
    }
}

/// `^[a-z0-9][a-z0-9-]{0,47}$`：只允许小写 kebab，挡掉路径分隔符与 `..`。
fn is_valid_theme_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() > THEME_ID_MAX_LEN {
        return false;
    }
    let Some(first) = bytes.first() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes
        .iter()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

#[cfg(test)]
mod id_tests {
    use super::is_valid_theme_id;

    #[test]
    fn theme_id_should_only_accept_lowercase_kebab() {
        for valid in ["a", "scholar", "my-theme-2", "0x"] {
            assert!(is_valid_theme_id(valid), "{valid} 应该合法");
        }
        for invalid in ["", "-a", "A", "my_theme", "../evil", "a/b", "我的主题"] {
            assert!(!is_valid_theme_id(invalid), "{invalid} 应该被拒");
        }
        assert!(!is_valid_theme_id(&"a".repeat(49)), "超过 48 字符必须被拒");
        assert!(is_valid_theme_id(&format!("a{}", "b".repeat(47))), "48 字符是上限");
    }
}
