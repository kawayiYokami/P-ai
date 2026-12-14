use std::fs;
use std::path::{Path, PathBuf};

use super::store::{load_custom_themes, THEME_MANIFEST_MAX_BYTES, THEME_STYLE_MAX_BYTES};

fn temp_theme_root() -> PathBuf {
    let root = std::env::temp_dir().join(format!("pai-theme-test-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&root).expect("测试临时主题根目录必须可创建");
    root
}

fn write_theme(root: &Path, dir_name: &str, manifest: &str, css: &str) -> PathBuf {
    let dir = root.join(dir_name);
    fs::create_dir_all(&dir).expect("测试主题子目录必须可创建");
    fs::write(dir.join("theme.json"), manifest).expect("测试 theme.json 必须可写");
    fs::write(dir.join("theme.css"), css).expect("测试 theme.css 必须可写");
    dir
}

#[test]
fn theme_load_should_read_manifest_and_full_css() {
    let root = temp_theme_root();
    write_theme(
        &root,
        "scholar",
        r#"{"id":"scholar","name":"书院","description":"纸墨质感"}"#,
        ":root { --pai-accent: #6b4f2a; }",
    );

    let themes = load_custom_themes(&root);

    assert_eq!(themes.len(), 1);
    assert_eq!(themes[0].id, "scholar");
    assert_eq!(themes[0].name, "书院");
    assert_eq!(themes[0].description.as_deref(), Some("纸墨质感"));
    assert_eq!(themes[0].css, ":root { --pai-accent: #6b4f2a; }");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn theme_load_should_skip_bad_manifest_and_keep_others() {
    let root = temp_theme_root();
    write_theme(&root, "broken", "{ not json", "body {}");
    write_theme(&root, "good", r#"{"id":"good","name":"好主题"}"#, "body {}");

    let themes = load_custom_themes(&root);

    assert_eq!(themes.len(), 1);
    assert_eq!(themes[0].id, "good");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn theme_load_should_skip_id_with_path_traversal() {
    let root = temp_theme_root();
    write_theme(&root, "evil", r#"{"id":"../evil","name":"穿越"}"#, "body {}");

    let themes = load_custom_themes(&root);

    assert!(themes.is_empty(), "路径穿越 id 必须被拒");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn theme_load_should_skip_oversized_css_and_manifest() {
    let root = temp_theme_root();
    let oversized_css = "x".repeat(THEME_STYLE_MAX_BYTES as usize + 1);
    write_theme(&root, "huge-css", r#"{"id":"huge-css"}"#, &oversized_css);
    let oversized_manifest = format!(
        r#"{{"id":"huge-json","name":"{}"}}"#,
        "n".repeat(THEME_MANIFEST_MAX_BYTES as usize + 1)
    );
    write_theme(&root, "huge-json", &oversized_manifest, "body {}");
    write_theme(&root, "ok", r#"{"id":"ok"}"#, "body {}");

    let themes = load_custom_themes(&root);

    assert_eq!(themes.len(), 1);
    assert_eq!(themes[0].id, "ok");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn theme_load_should_return_empty_when_root_missing() {
    let root = std::env::temp_dir().join(format!("pai-theme-missing-{}", uuid::Uuid::new_v4()));

    let themes = load_custom_themes(&root);

    assert!(themes.is_empty());
    assert!(!root.exists(), "目录不存在时不得创建目录");
}
