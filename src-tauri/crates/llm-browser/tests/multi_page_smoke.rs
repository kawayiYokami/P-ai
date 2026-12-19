//! 共享进程多页面真机冒烟：同一 profile、同一 Chromium 进程里，每个会话各自一个页面。
//!
//! 默认 `#[ignore]`，需要本机 Edge / WebView2 Runtime：
//! `cargo test -p llm-browser --test multi_page_smoke -- --ignored --nocapture --test-threads=1`

use std::time::SystemTime;

use llm_browser::SHARED_PROFILE_DIR_NAME;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn sessions_should_have_own_pages_in_one_shared_profile_process() {
    let root = std::env::temp_dir().join(format!(
        "pai-llm-browser-multi-page-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("系统时间早于 UNIX 纪元")
            .as_millis()
    ));
    let registry = llm_browser::init(root.clone());

    let (manager_a, page_a) = registry
        .ensure_running_session("conv-a")
        .await
        .expect("会话 A 页面拉起失败");
    let (manager_b, page_b) = registry
        .ensure_running_session("conv-b")
        .await
        .expect("会话 B 页面拉起失败");
    assert_ne!(
        page_a.target_id(),
        page_b.target_id(),
        "两个会话必须各自一个页面，不能共用同一个 target"
    );

    let page_html_a = root.join("page-a.html");
    let page_html_b = root.join("page-b.html");
    std::fs::write(&page_html_a, "<html><body><h1>A</h1></body></html>").expect("写入 A 页面");
    std::fs::write(&page_html_b, "<html><body><h1>B</h1></body></html>").expect("写入 B 页面");
    let url_of = |path: &std::path::Path| {
        format!(
            "file:///{}",
            path.display().to_string().replace('\\', "/").replace(' ', "%20")
        )
    };
    page_a.navigate(&url_of(&page_html_a)).await.expect("A 导航失败");
    page_b.navigate(&url_of(&page_html_b)).await.expect("B 导航失败");

    let url_a = page_a
        .eval("location.href")
        .await
        .expect("读取 A 地址")
        .as_str()
        .unwrap_or_default()
        .to_string();
    let url_b = page_b
        .eval("location.href")
        .await
        .expect("读取 B 地址")
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(url_a.contains("page-a.html"), "A 页面地址不对：{url_a}");
    assert!(url_b.contains("page-b.html"), "B 页面地址不对：{url_b}");
    assert_ne!(url_a, url_b, "两个会话的页面不能互相串");

    // 所有会话只落一份共享 profile，不能再按会话建目录。
    let dirs: Vec<_> = std::fs::read_dir(&root)
        .expect("读取 profile 根目录")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(dirs, vec![SHARED_PROFILE_DIR_NAME.to_string()]);

    // 关掉 A 的页面不影响 B 的页面。
    manager_a.shutdown().await;
    let still_b = manager_b.try_get_running().await;
    assert!(still_b.is_some(), "关闭 A 页面不得连带关闭共享进程里的 B 页面");
    let url_b_again = page_b
        .eval("location.href")
        .await
        .expect("B 页面仍可用")
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(url_b_again.contains("page-b.html"));

    registry.shutdown_all().await;
    let _ = std::fs::remove_dir_all(&root);
}
