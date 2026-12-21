//! 工具面真机冒烟（#279/#281）：手机档无 meta viewport 页面上走通导航/观察/交互/追加项与 GIF。
//!
//! 默认 `#[ignore]`，需要本机 Edge / WebView2 Runtime：
//! `cargo test -p llm-browser --test tools_smoke -- --ignored --nocapture --test-threads=1`

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use llm_browser::{
    BrowserError, BrowserManager, ColorScheme, DeviceProfile,
};
use serde_json::Value;

const PAGE_HTML: &str = r#"<!doctype html>
<html><head><title>工具页</title></head><body>
<h1 id="head">Example Domain</h1>
<button id="press" onclick="document.getElementById('out').textContent='clicked'">press</button>
<div id="out">initial</div>
<input id="name" type="text">
<input id="seq" type="text">
<label><input id="agree" type="checkbox"> agree</label>
<label><input id="r1" type="radio" name="g" checked> r1</label>
<div id="dragA" style="width:80px;height:40px;background:#aa0000">A</div>
<div id="dragB" style="width:80px;height:40px;background:#0000aa">B</div>
<div id="dragState">0</div>
<button id="confirmBtn" onclick="document.getElementById('out2').textContent = confirm('确定吗？') ? 'accepted' : 'denied'">confirm</button>
<div id="out2">none</div>
<input id="up" type="file">
<div id="upOut">none</div>
<script>
console.error('启动错误标记');
var dragMoves = 0, dragDown = false;
document.getElementById('dragA').addEventListener('mousedown', function(){ dragDown = true; });
document.addEventListener('mousemove', function(e){
  if (dragDown) { dragMoves++; document.getElementById('dragState').textContent = dragMoves + ':' + e.clientX + ',' + e.clientY; }
});
document.addEventListener('mouseup', function(){ dragDown = false; });
document.getElementById('up').addEventListener('change', function(){
  document.getElementById('upOut').textContent = Array.prototype.map.call(this.files, function(f){ return f.name; }).join(',');
});
</script>
</body></html>"#;

struct Fixture {
    manager: Arc<BrowserManager>,
    page: Arc<llm_browser::PageSession>,
    profile: PathBuf,
}

async fn fixture(tag: &str) -> Fixture {
    let profile = std::env::temp_dir().join(format!(
        "pai-llm-browser-tools-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时间早于 UNIX 纪元")
            .as_millis()
    ));
    let manager = Arc::new(BrowserManager::new(profile.clone()));
    let page = manager.ensure_running().await.expect("拉起浏览器失败");
    // 手机档先行：无 meta viewport 页面按 980 CSS 宽布局、402 帧宽截图，坐标换算最容易错的组合。
    manager
        .set_device(DeviceProfile::Phone)
        .await
        .expect("切手机档失败");
    let page_file = profile.join("page.html");
    while !page_file.parent().map(|p| p.exists()).unwrap_or(false) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    std::fs::write(&page_file, PAGE_HTML).expect("写入本地页面失败");
    let url = format!(
        "file:///{}",
        page_file
            .display()
            .to_string()
            .replace('\\', "/")
            .replace(' ', "%20")
    );
    let nav = page.navigate_to(&url).await.expect("导航失败");
    assert!(nav.url.contains("page.html"), "导航落点不对：{nav:?}");
    assert_eq!(nav.title, "工具页");
    Fixture {
        manager,
        page,
        profile,
    }
}

async fn teardown(fixture: Fixture) {
    fixture.manager.shutdown().await;
    let _ = std::fs::remove_dir_all(&fixture.profile);
}

async fn wait_text(page: &Arc<llm_browser::PageSession>, selector: &str, needle: &str) -> String {
    let mut last = String::new();
    for _ in 0..60 {
        let value = page
            .eval(&format!(
                "(document.querySelector({selector:?})||{{}}).textContent || ''"
            ))
            .await
            .unwrap_or(Value::Null);
        last = value.as_str().unwrap_or_default().to_string();
        if last.contains(needle) {
            return last;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("等待 {selector} 出现 {needle:?} 超时，最后={last:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn tools_should_work_on_phone_without_meta_viewport() {
    let fixture = fixture("phone").await;
    let page = fixture.page.clone();

    // 明暗：走 setEmulatedMedia 后页面真的切到 dark。
    fixture
        .manager
        .set_device_with_scheme(DeviceProfile::Phone, Some(ColorScheme::Dark))
        .await
        .expect("切暗色失败");
    let dark = page
        .eval("matchMedia('(prefers-color-scheme: dark)').matches")
        .await
        .expect("读 matchMedia 失败");
    assert_eq!(dark.as_bool(), Some(true), "dark 后 matchMedia 应为真");
    fixture
        .manager
        .set_device_with_scheme(DeviceProfile::Phone, Some(ColorScheme::Light))
        .await
        .expect("切亮色失败");

    // inspect：h1 文本与两套坐标。`rect` 是页面 CSS 像素（无 meta viewport 时布局宽约 980），
    // `frameRect` 才是 402 帧宽内的帧像素。
    let inspected = page.inspect(Some("h1"), None).await.expect("inspect h1 失败");
    assert_eq!(inspected.tag, "h1");
    assert_eq!(inspected.text, "Example Domain");
    assert!(
        inspected.rect.x + inspected.rect.width <= 980.0,
        "rect 应保持 CSS 像素：{:?}",
        inspected.rect
    );
    assert!(
        inspected.frame_rect.x + inspected.frame_rect.width <= 403.0,
        "frameRect 应已归一到 402 帧宽内：{:?}",
        inspected.frame_rect
    );
    let styles = inspected.styles.clone();
    eprintln!("inspect styles: {styles}");

    // pick：帧中心点 h1，返回非空且 rect 在帧内。
    let center_x = inspected.frame_rect.x + inspected.frame_rect.width / 2.0;
    let center_y = inspected.frame_rect.y + inspected.frame_rect.height / 2.0;
    let picked = page
        .pick_element(center_x, center_y)
        .await
        .expect("pick 失败")
        .expect("帧中心应命中 h1");
    assert!(
        picked.outer_html.contains("Example Domain"),
        "pick 应命中 h1：{}",
        picked.outer_html
    );
    assert!(picked.uid.is_some(), "pick 应带 snapshot 口径 uid：{picked:?}");

    // snapshot：按钮带 uid，用 uid 点击成功；复选框初始未勾。
    let snapshot = page.snapshot().await.expect("snapshot 失败");
    assert!(!snapshot.text.is_empty(), "snapshot 文本不应为空");
    let press_uid = snapshot
        .nodes
        .iter()
        .find(|node| node.name.as_deref() == Some("press"))
        .map(|node| node.uid.clone())
        .expect("snapshot 应有 press 节点");
    let agree_uid = snapshot
        .nodes
        .iter()
        .find(|node| node.name.as_deref() == Some("agree"))
        .map(|node| node.uid.clone());

    let click = page
        .click_target(None, Some(&press_uid), false)
        .await
        .expect("uid 点击失败");
    assert_eq!(click.target.tag, "button");
    assert!(click.occluded_by.is_none(), "正常按钮不应被遮挡：{click:?}");
    wait_text(&page, "#out", "clicked").await;

    // fill：回读实际值。
    let filled = page
        .fill_target(Some("#name"), None, "红豆")
        .await
        .expect("fill 失败");
    assert_eq!(filled.value, "红豆");

    // press_key / press_sequentially。
    let keyed = page
        .press_key("End", Some("#name"), None)
        .await
        .expect("press_key 失败");
    assert_eq!(keyed.key, "End");
    let typed = page
        .press_sequentially("abc", Some("#seq"), None, None)
        .await
        .expect("press_sequentially 失败");
    assert_eq!(typed.chars, 3);
    assert_eq!(typed.value.as_deref(), Some("abc"));

    // check/uncheck 幂等与单选拒绝。
    let checked = page
        .check_target(Some("#agree"), None, true)
        .await
        .expect("check 失败");
    assert!(checked.checked && !checked.already, "首次勾选应真点击：{checked:?}");
    let again = page
        .check_target(Some("#agree"), None, true)
        .await
        .expect("重复 check 失败");
    assert!(again.checked && again.already, "重复勾选应幂等：{again:?}");
    if let Some(uid) = &agree_uid {
        let snap2 = page.snapshot().await.expect("第二次 snapshot 失败");
        if let Some(node) = snap2.nodes.iter().find(|n| &n.uid == uid) {
            assert_eq!(node.checked, Some(true), "snapshot 应能看到 checked=true");
        }
    }
    let unchecked = page
        .check_target(Some("#agree"), None, false)
        .await
        .expect("uncheck 失败");
    assert!(!unchecked.checked);
    let radio_err = page
        .check_target(Some("#r1"), None, false)
        .await
        .expect_err("单选取消应被拒绝");
    assert!(
        format!("{radio_err}").contains("单选"),
        "单选拒绝原因要点名单选：{radio_err}"
    );

    // hover：不报错且落点在帧内。
    let hovered = page
        .hover_target(Some("#press"), None)
        .await
        .expect("hover 失败");
    assert!(hovered.point.x >= 0.0 && hovered.point.x <= 402.0);

    // drag：pressed→moved×N→released 后页面计数应增加。
    let dragged = page
        .drag_targets(Some("#dragA"), None, Some("#dragB"), None, Some(8))
        .await
        .expect("drag 失败");
    assert_eq!(dragged.steps, 8);
    let state = wait_text(&page, "#dragState", ":").await;
    assert!(
        state.starts_with('8') || state.split(':').next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0) >= 3,
        "拖拽移动计数应大于一步：{state}"
    );

    // wait_for 四条件与超时。
    let waited = page
        .wait_for("text_present", Some("clicked"), None, Some(2000))
        .await
        .expect("wait text_present 失败");
    assert!(waited.url.contains("page.html"));
    page.wait_for("text_absent", Some("绝不存在的文本xyz"), None, Some(1500))
        .await
        .expect("wait text_absent 失败");
    page.wait_for("url_contains", None, Some("page.html"), Some(1500))
        .await
        .expect("wait url_contains 失败");
    let timeout_err = page
        .wait_for("text_present", Some("永远不会出现的文本xyz"), None, Some(300))
        .await
        .expect_err("未出现的文本应超时");
    assert!(
        matches!(timeout_err, BrowserError::Timeout { .. }),
        "超时应是结构化 Timeout：{timeout_err:?}"
    );

    // console：启动时打的 error 应在缓冲里（level=error 过滤）。
    let mut errors = Vec::new();
    for _ in 0..40 {
        errors = page.console_logs(Some("error"), Some(50));
        if errors.iter().any(|e| e.text.contains("启动错误标记")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        errors.iter().any(|e| e.text.contains("启动错误标记")),
        "console error 缓冲应含启动标记：{errors:?}"
    );

    // network：页面请求应在缓冲里。
    let entries = page.network_entries(Some(""));
    assert!(
        entries.iter().any(|e| e.url.contains("page.html")),
        "network 应记录 page.html 请求：{} 条",
        entries.len()
    );

    // file_upload：绝对路径真实文件 → onchange 出现文件名。
    let upload_file = fixture.profile.join("upload-hello.txt");
    std::fs::write(&upload_file, "hello").expect("写上传探针失败");
    let uploaded = page
        .file_upload(Some("#up"), None, &[upload_file.display().to_string()])
        .await
        .expect("upload 失败");
    assert_eq!(uploaded.files.len(), 1);
    wait_text(&page, "#upOut", "upload-hello.txt").await;

    // dialog：confirm 被拒后页面得到 denied。
    page.click_target(Some("#confirmBtn"), None, false)
        .await
        .expect("点 confirm 按钮失败");
    let mut dialog_result = None;
    for _ in 0..60 {
        match page.handle_dialog(false, None).await {
            Ok(result) => {
                dialog_result = Some(result);
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
    let dialog = dialog_result.expect("应处理到挂起的 confirm 对话框");
    assert_eq!(dialog.dialog_type, "confirm");
    assert!(!dialog.accepted);
    wait_text(&page, "#out2", "denied").await;

    teardown(fixture).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn gif_recording_should_produce_playable_file() {
    let fixture = fixture("gif").await;
    let page = fixture.page.clone();

    // 页面加每 200ms 换背景，保证录到的帧真的不同。
    page.eval("setInterval(function(){ document.body.style.background = '#' + Math.floor(Math.random()*0xffffff).toString(16).padStart(6,'0'); }, 200)")
        .await
        .expect("启动背景动画失败");

    let output_dir = fixture.profile.join("recordings");
    let started = fixture
        .manager
        .start_recording_with_options(output_dir.clone(), Some(10), Some(2500))
        .await
        .expect("开始录制失败");
    assert!(!started.id.is_empty());
    assert_eq!(started.fps, 10);
    assert_eq!(started.max_duration_ms, 2500);

    // 录制中：重复开始拒绝、换档拒绝。
    let again = fixture
        .manager
        .start_recording_with_options(output_dir.clone(), None, None)
        .await;
    assert!(again.is_err(), "录制中重复开始应被拒绝：{again:?}");
    let switch = fixture.manager.set_device(DeviceProfile::Desktop).await;
    assert!(
        switch.is_err(),
        "录制中换设备档应被拒绝：{}",
        switch.map(|v| format!("{v:?}")).unwrap_or_default()
    );

    tokio::time::sleep(Duration::from_millis(1800)).await;
    page.click_target(Some("#press"), None, false)
        .await
        .expect("录制中点击失败");

    let result = fixture
        .manager
        .stop_recording()
        .await
        .expect("停止录制失败");
    eprintln!(
        "GIF path={} bytes={} frames={} duration_ms={} {}x{} truncated={}",
        result.path, result.bytes, result.frames, result.duration_ms, result.width, result.height, result.truncated
    );
    assert_eq!(result.width, 402, "帧宽应为手机档宽");
    assert_eq!(result.height, 874, "帧高应为手机档高");
    assert!(
        result.frames >= 10,
        "约 1.8 秒录制（名义 10fps）至少应有 10 帧，帧率不应被抓帧耗时稀释一半：{}",
        result.frames
    );
    assert!(result.bytes > 5_000, "GIF 文件过小：{} 字节", result.bytes);
    assert!(result.duration_ms >= 1500, "实际时长至少应有 1.5 秒：{}", result.duration_ms);

    let bytes = std::fs::read(&result.path).expect("GIF 产物应能读回");
    assert_eq!(&bytes[0..6], b"GIF89a", "魔数应是 GIF89a");
    assert_eq!(u16::from_le_bytes([bytes[6], bytes[7]]), 402);
    assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 874);

    // gif crate 逐帧解出验证可播放（帧数与录制回包一致）。
    let mut options = gif::DecodeOptions::new();
    options.skip_frame_decoding(true);
    let mut reader = options
        .read_info(std::io::Cursor::new(&bytes))
        .expect("GIF 应能解出头信息");
    let mut decoded = 0usize;
    while reader.next_frame_info().expect("应能逐帧读").is_some() {
        decoded += 1;
    }
    assert_eq!(decoded, result.frames, "解出的帧数应与回包一致");

    teardown(fixture).await;
}
