//! 浏览器可执行文件发现：优先本机 Edge，其次 WebView2 运行时。
//!
//! 返回的 `searched` 会原样进入错误提示，用户据此知道该装什么、装到了哪里。

use std::env;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

/// 发现结果：`found` 按尝试优先级排序，`searched` 是全部探测点（含不存在）。
#[derive(Debug, Default)]
pub struct Discovery {
    pub found: Vec<PathBuf>,
    pub searched: Vec<PathBuf>,
}

pub fn discover() -> Discovery {
    let mut discovery = Discovery::default();
    #[cfg(windows)]
    collect_windows(&mut discovery);
    #[cfg(unix)]
    collect_unix(&mut discovery);
    dedup(&mut discovery.found);
    dedup(&mut discovery.searched);
    discovery
}

fn dedup(paths: &mut Vec<PathBuf>) {
    let mut seen = std::collections::HashSet::new();
    paths.retain(|path| seen.insert(path.clone()));
}

#[cfg(windows)]
fn collect_windows(discovery: &mut Discovery) {
    let mut roots = Vec::new();
    for key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Some(value) = env::var_os(key) {
            roots.push(PathBuf::from(value));
        }
    }

    // 1. Edge 本体：三个安装根，按 32 位默认安装优先。
    let mut edge_roots = Vec::new();
    for root in &roots {
        let exe = root
            .join("Microsoft")
            .join("Edge")
            .join("Application")
            .join("msedge.exe");
        edge_roots.push(exe.clone());
        discovery.searched.push(exe.clone());
        if exe.is_file() {
            discovery.found.push(exe);
        }
    }

    // 2. PATH 里的 msedge.exe（便携安装常见）。
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let exe = dir.join("msedge.exe");
            discovery.searched.push(exe.clone());
            if exe.is_file() {
                discovery.found.push(exe);
            }
        }
    }

    // 3. WebView2 运行时：版本目录，新的优先。
    let mut runtime_versions = Vec::new();
    for root in &roots {
        let app_dir = root.join("Microsoft").join("EdgeWebView").join("Application");
        let Ok(entries) = std::fs::read_dir(&app_dir) else {
            discovery.searched.push(app_dir);
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            let exe = dir.join("msedgewebview2.exe");
            if exe.is_file() {
                runtime_versions.push((version_key(&dir), exe));
            }
        }
        discovery.searched.push(app_dir);
    }
    runtime_versions.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, exe) in runtime_versions {
        discovery.found.push(exe);
    }
}

#[cfg(windows)]
fn version_key(dir: &Path) -> Vec<u32> {
    dir.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.split('.').map(|part| part.parse().unwrap_or(0)).collect())
        .unwrap_or_default()
}

#[cfg(unix)]
fn collect_unix(discovery: &mut Discovery) {
    const BUNDLES: &[&str] = &[
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ];
    for bundle in BUNDLES {
        let path = PathBuf::from(bundle);
        discovery.searched.push(path.clone());
        if path.is_file() {
            discovery.found.push(path);
        }
    }
    const NAMES: &[&str] = &[
        "microsoft-edge",
        "microsoft-edge-stable",
        "chromium",
        "chromium-browser",
        "google-chrome",
    ];
    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            for name in NAMES {
                let path = dir.join(name);
                discovery.searched.push(path.clone());
                if path.is_file() {
                    discovery.found.push(path);
                }
            }
        }
    }
}
