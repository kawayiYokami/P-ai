//! 真机工具面冒烟：select 填值、wait_for 文本、network 取 requestId 再读响应体。
//!
//! 默认 `#[ignore]`，需要本机装 Edge / WebView2 Runtime：
//! `cargo test -p browser-tools --test real_edge_tools -- --ignored --nocapture --test-threads=1`
//!
//! 隔离方式沿用 `llm-browser/tests/stream_smoke.rs`：临时 profile 目录 + 独立实例键，
//! 全部走真实 `execute_tool`（内部即 `LlmBrowserHost`），不另造假 host。
//! 页面自带延迟出现的文本，用来证明 wait_for 真的等到了出现，而不是起手就命中。

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use browser_tools::{execute_tool, ToolContext};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// 测试页：下拉框把 input/change 各记一行；「等待出现」延迟出现；fetch 结果回显。
///
/// 延迟必须比 `wait_for` 的轮询间隔（100ms）大，起手那一刻页面里确实没有这段文本。
const PAGE_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>工具面冒烟</title></head>
<body>
<select id="pick">
  <option value="a">甲</option>
  <option value="b">乙</option>
  <option value="c">丙</option>
</select>
<div id="inputLog"></div>
<div id="changeLog"></div>
<div id="late"></div>
<div id="netStatus"></div>
<div id="netBody"></div>
<script>
document.getElementById('pick').addEventListener('input', function(){
  document.getElementById('inputLog').textContent = 'input:' + this.value;
});
document.getElementById('pick').addEventListener('change', function(){
  document.getElementById('changeLog').textContent = 'change:' + this.value;
});
setTimeout(function(){
  document.getElementById('late').textContent = '等待出现';
}, 400);
fetch('/api/payload').then(function(res){
  return res.text();
}).then(function(text){
  document.getElementById('netBody').textContent = text;
  document.getElementById('netStatus').textContent = '网络就绪';
}).catch(function(err){
  document.getElementById('netStatus').textContent = '网络失败';
});
</script>
</body></html>"#;

/// 响应体里放一个唯一 token：断言读回来的是真实响应，不是别的条目。
const PAYLOAD_JSON: &str = r#"{"ok":true,"token":"pai-network-token"}"#;

/// 极简 HTTP/1.1 响应：只认两条路径，够覆盖「页面 + 一条 XHR/fetch 请求」。
async fn serve_http(listener: TcpListener) {
    loop {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let _conn = tokio::spawn(async move {
            let mut buf = vec![0u8; 4096];
            let read = socket.read(&mut buf).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..read]).to_string();
            let path = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let (content_type, body) = if path == "/api/payload" {
                ("application/json", PAYLOAD_JSON)
            } else {
                ("text/html; charset=utf-8", PAGE_HTML)
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
            let _ = socket.flush().await;
            let _ = socket.shutdown().await;
        });
    }
}

fn unique_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "pai-browser-tools-real-edge-{tag}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("系统时间早于 UNIX 纪元")
            .as_millis()
    ))
}

fn tool_ctx(instance_key: &str) -> ToolContext {
    ToolContext {
        screenshot_dir: None,
        conversation_id: Some(instance_key.to_string()),
        browser_instance_key: Some(instance_key.to_string()),
    }
}

/// 从步骤回执里挑出某一 kind 的摘要文本（工具面只回摘要，够做行为断言）。
fn step_summary<'a>(receipt: &'a Value, kind: &str) -> Option<&'a str> {
    receipt
        .get("steps")?
        .as_array()?
        .iter()
        .filter(|step| step.get("kind").and_then(Value::as_str) == Some(kind))
        .filter(|step| step.get("ok").and_then(Value::as_bool) == Some(true))
        .last()?
        .get("summary")?
        .as_str()
}

async fn inspect_text(ctx: &ToolContext, selector: &str) -> String {
    let receipt = execute_tool("browser_inspect", &json!({ "selector": selector }), ctx)
        .await
        .expect("inspect 应成功");
    receipt
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn real_edge_should_fill_select_wait_text_and_read_network_body() {
    let profile_root = unique_dir("registry");
    std::fs::create_dir_all(&profile_root).expect("创建临时 profile 根目录失败");
    // 进程级登记表：本测试二进制只初始化这一次，实例键与 profile 目录都隔离。
    let _registry = llm_browser::init(profile_root.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("本地测试服务应能监听");
    let addr = listener.local_addr().expect("应能取到本地端口");
    // 服务任务随测试运行时一起结束；这里只持有句柄，不需要 join。
    let _server = tokio::spawn(serve_http(listener));
    let url = format!("http://{addr}/");

    let instance_key = "edge-tools-it";
    let ctx = tool_ctx(instance_key);

    // 1. 打开页面并等延迟出现的文本：证明 wait_for 是等到出现，不是起手命中。
    let opened = execute_tool(
        "browser_operate",
        &json!({
            "script": format!("navigate \"{url}\"\nwait_for text=等待出现 5000"),
            "timeoutMs": 30_000,
        }),
        &ctx,
    )
    .await
    .expect("打开页面并等待延迟文本应成功");
    let wait_summary = step_summary(&opened, "wait_for").expect("必须有成功的 wait_for 步骤");
    assert!(wait_summary.contains("等待出现"), "实际：{wait_summary}");

    // 2. select 填值：以前 arguments 传裸值会被协议拒掉，这里必须成功且回读 b。
    let filled = execute_tool(
        "browser_operate",
        &json!({ "script": "fill \"#pick\" \"b\"", "timeoutMs": 15_000 }),
        &ctx,
    )
    .await
    .expect("select 填值应成功");
    let fill_summary = step_summary(&filled, "fill").expect("必须有成功的 fill 步骤");
    assert!(fill_summary.contains("回读值「b」"), "实际：{fill_summary}");

    // 3. input/change 必须真的派发到页面上（两条监听各自回显）。
    assert_eq!(inspect_text(&ctx, "#inputLog").await, "input:b");
    assert_eq!(inspect_text(&ctx, "#changeLog").await, "change:b");

    // 4. 不存在的文本必须超时失败，且失败信息点名文本框本身。
    let missing = execute_tool(
        "browser_operate",
        &json!({ "script": "wait_for text=绝不会出现的文案 400", "timeoutMs": 15_000 }),
        &ctx,
    )
    .await
    .expect_err("不存在的文本必须超时失败");
    assert!(missing.contains("超时"), "实际：{missing}");
    assert!(missing.contains("绝不会出现的文案"), "实际：{missing}");

    // 5. 从网络清单里取真实 requestId，再读响应体：先等 fetch 回显，避免清单还空。
    let ready = execute_tool(
        "browser_operate",
        &json!({ "script": "wait_for text=网络就绪 5000", "timeoutMs": 15_000 }),
        &ctx,
    )
    .await
    .expect("等 fetch 完成应成功");
    assert!(step_summary(&ready, "wait_for").is_some());

    let listed = execute_tool("browser_network", &json!({}), &ctx)
        .await
        .expect("网络清单应成功");
    let entries = listed
        .get("entries")
        .and_then(Value::as_array)
        .expect("清单必须带 entries");
    let (request_id, entry_url) = entries
        .iter()
        .find_map(|entry| {
            let url = entry.get("url").and_then(Value::as_str)?;
            if !url.contains("/api/payload") {
                return None;
            }
            let id = entry.get("requestId").and_then(Value::as_str)?;
            Some((id.to_string(), url.to_string()))
        })
        .unwrap_or_else(|| {
            panic!("网络清单里没有 /api/payload 请求；实际条目：{listed}");
        });
    assert!(entry_url.starts_with("http://127.0.0.1:"), "实际：{entry_url}");

    let body = execute_tool("browser_network", &json!({ "requestId": request_id }), &ctx)
        .await
        .expect("按 requestId 读响应体应成功");
    let text = body.get("body").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("pai-network-token"), "响应体不对：{text}");

    // 收尾：关实例再删临时 profile，避免留下常驻进程。
    llm_browser::shutdown_all().await;
    let _ = std::fs::remove_dir_all(&profile_root);
}
