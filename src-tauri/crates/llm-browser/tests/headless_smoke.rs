//! 里程碑冒烟：真机拉起浏览器 → 打开本地页面 → 读 DOM → 点击 → DOM 出现可验证差异。
//!
//! 默认 `#[ignore]`，避免 CI 无浏览器环境被拖垮；需要真机验证时显式运行：
//! `cargo test -p llm-browser --test headless_smoke -- --ignored --nocapture`

use std::time::Duration;

use llm_browser::{discover, CdpConnection, EngineProcess, LaunchOptions, PageSession};
use serde_json::json;

const PAGE_HTML: &str = r#"<!doctype html>
<html><body>
<button id="press" onclick="document.getElementById('out').textContent='clicked'">press</button>
<div id="out">initial</div>
</body></html>"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn open_read_click_assert_dom_change() {
    let profile = std::env::temp_dir().join(format!(
        "pai-llm-browser-smoke-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时间早于 UNIX 纪元")
            .as_millis()
    ));
    let discovery = discover();
    eprintln!("候选浏览器：{:#?}", discovery.found);
    let executable = discovery
        .found
        .first()
        .expect("本机没有 Edge 或 WebView2 Runtime")
        .clone();

    let mut process = EngineProcess::spawn(&LaunchOptions {
        executable: executable.clone(),
        user_data_dir: profile.clone(),
        extra_args: Vec::new(),
    })
    .expect("拉起浏览器失败");
    eprintln!("浏览器进程：{}（{}）", process.pid(), executable.display());

    let (reader, writer) = process.take_pipes();
    let connection = CdpConnection::connect(reader, writer);
    let version = connection
        .call("Browser.getVersion", json!({}))
        .await
        .expect("Browser.getVersion 失败");
    eprintln!("浏览器版本：{version}");

    let page_file = profile.join("page.html");
    std::fs::write(&page_file, PAGE_HTML).expect("写入本地页面失败");
    let url = format!(
        "file:///{}",
        page_file
            .display()
            .to_string()
            .replace('\\', "/")
            .replace(' ', "%20")
    );
    let page = PageSession::open(connection.clone(), &url)
        .await
        .expect("打开页面失败");

    let before = page.outer_html().await.expect("读取 before DOM 失败");
    assert!(before.contains("initial"), "初始页面缺少 initial：{before}");

    page.click_selector("#press").await.expect("点击失败");

    let mut after = String::new();
    for _ in 0..40 {
        after = page.outer_html().await.expect("读取 after DOM 失败");
        if after.contains("clicked") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    eprintln!("before 片段：{}", excerpt(&before));
    eprintln!("after  片段：{}", excerpt(&after));
    assert!(
        after != before,
        "点击后 DOM 没有变化：\nbefore={before}\nafter={after}"
    );
    assert!(
        after.contains("clicked") && !after.contains(">initial<"),
        "点击后 DOM 未出现预期文本：\n{after}"
    );

    let _ = tokio::time::timeout(
        Duration::from_secs(3),
        connection.call("Browser.close", json!({})),
    )
    .await;
    let exited = tokio::task::spawn_blocking(move || {
        let exited = process.wait_for_exit(Duration::from_secs(5));
        if !exited {
            process.kill();
        }
        exited
    })
    .await
    .expect("等待浏览器退出任务失败");
    assert!(exited, "Browser.close 后进程未在时限内退出");
    let _ = std::fs::remove_dir_all(&profile);
}

fn excerpt(html: &str) -> String {
    let compact: String = html.split_whitespace().collect::<Vec<_>>().join(" ");
    compact.chars().take(240).collect()
}
