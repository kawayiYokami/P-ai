//! 推流真机冒烟：三档尺寸、切档不漏旧帧、重复 start 不叠加、同档切换的耗时。
//!
//! 默认 `#[ignore]`，需要本机装 Edge / WebView2 Runtime：
//! `cargo test -p llm-browser --test stream_smoke -- --ignored --nocapture --test-threads=1`

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use llm_browser::{discover, BrowserManager, DeviceProfile, ScreenshotFrame};

/// 背景每 200ms 换一次色：让「画面变了」这件事真的成立，否则变化判定会把后续帧全吞掉。
const PAGE_HTML: &str = r#"<!doctype html>
<html><head>
<meta name="viewport" content="width=device-width, initial-scale=1">
</head><body style="margin:0">
<script>
setInterval(function(){
  document.body.style.background = '#' + Math.floor(Math.random()*0xffffff).toString(16).padStart(6,'0');
}, 200);
</script>
<button id="press" onclick="document.getElementById('out').textContent='clicked'">press</button>
<div id="out">initial</div>
</body></html>"#;

struct Fixture {
    manager: Arc<BrowserManager>,
    profile: PathBuf,
}

async fn fixture(tag: &str) -> Fixture {
    let profile = std::env::temp_dir().join(format!(
        "pai-llm-browser-stream-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时间早于 UNIX 纪元")
            .as_millis()
    ));
    let manager = Arc::new(BrowserManager::new(profile.clone()));
    let page = manager.ensure_running().await.expect("拉起浏览器失败");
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
    page.navigate(&url).await.expect("导航失败");
    Fixture { manager, profile }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机 Chromium"]
async fn static_panel_resubscribe_and_slow_click() {
    let fixture = fixture("static-panel").await;
    let manager = &fixture.manager;
    let page = manager.try_get_running().await.expect("活动页面");
    page.navigate("about:blank").await.expect("静止页");
    page.eval(r#"document.body.innerHTML='<button style="position:fixed;inset:0">press</button>';
        window.hits=0; document.onmousedown=()=>{const end=performance.now()+450;while(performance.now()<end){}};
        document.onclick=()=>{window.hits++;document.body.textContent='clicked'};true"#).await.expect("按钮");
    let frames = Arc::new(Mutex::new(Vec::new()));
    let sink = frames.clone();
    let first = manager.subscribe("chat", move |frame| sink.lock().expect("帧").push(frame)).await.expect("订阅");
    assert!(wait_for_frame(&frames, Duration::from_secs(5)).await);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let next = manager.subscribe("chat", move |frame| { let _ = tx.send(frame); }).await.expect("重订");
    let replay = rx.try_recv().expect("不等重绘就能恢复画面");
    assert_eq!(first.epoch, next.epoch);
    assert_eq!(replay.session_id, next.session_id);
    page.click_point(100.0, 100.0).await.expect("面板点击");
    let hits = page.eval("window.hits").await.expect("读取点击次数");
    page.eval("document.onclick=null;document.onmousedown=null;true").await.expect("静止页");
    page.call("Page.stopScreencast", serde_json::json!({})).await.expect("隔离自然帧");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut previous = frames.lock().expect("帧").last().expect("首帧").seq;
    for _ in 0..2 {
        frames.lock().expect("帧").clear();
        manager.click_panel(&page, 100.0, 100.0).await.expect("静止页点击");
        assert!(wait_for_frame(&frames, Duration::from_secs(3)).await);
        let received = frames.lock().expect("帧");
        let frame = received.last().expect("补帧");
        assert!(frame.seq > previous);
        assert_eq!(frame.epoch, first.epoch);
        assert!(frame.data_url.starts_with("data:image/jpeg;base64,"));
        previous = frame.seq;
    }
    teardown(fixture).await;
    assert_eq!(hits, 1);
}

async fn teardown(fixture: Fixture) {
    fixture.manager.stop_stream().await;
    fixture.manager.shutdown().await;
    let _ = std::fs::remove_dir_all(&fixture.profile);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn thumbnails_without_preview_should_follow_navigation() {
    use llm_browser::BrowserStateSnapshot;
    let fixture = fixture("thumbnail").await;
    let manager = &fixture.manager;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    manager.set_state_sink(Arc::new(move |snapshot| {
        if let BrowserStateSnapshot::Running {
            thumbnail: Some(image), stream_active: false, ..
        } = snapshot {
            let _ = tx.send(image);
        }
    }));
    let page = manager.try_get_running().await.expect("应有活动页面");
    let result = tokio::time::timeout(Duration::from_secs(20), async {
        let first = rx.recv().await.expect("首图通道关闭");
        manager.stop_stream().await;
        page.navigate("about:blank").await.expect("换页失败");
        while let Some(next) = rx.recv().await {
            if next != first {
                return (first, next);
            }
        }
        panic!("换页图通道关闭");
    }).await;
    drop(page);
    teardown(fixture).await;
    let (first, next) = result.expect("未推流时必须收到首图和不同的换页图");
    assert!(first.starts_with("data:image/jpeg;base64,"));
    assert!(next.starts_with("data:image/jpeg;base64,"));
}

/// 等到收集器里至少出现一帧（或超时）。
async fn wait_for_frame(frames: &Arc<Mutex<Vec<ScreenshotFrame>>>, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !frames.lock().expect("frames").is_empty() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn device_profiles_should_produce_exact_pixel_size() {
    let fixture = fixture("profiles").await;
    let discovered = discover();
    eprintln!("候选浏览器：{:?}", discovered.found.first());

    for device in [
        DeviceProfile::Phone,
        DeviceProfile::Tablet,
        DeviceProfile::Desktop,
    ] {
        fixture
            .manager
            .set_device(device)
            .await
            .expect("切换到目标设备档");
        let frames = Arc::new(Mutex::new(Vec::<ScreenshotFrame>::new()));
        let sink = frames.clone();
        let viewport = fixture
            .manager
            .subscribe("smoke", move |frame| sink.lock().expect("frames").push(frame))
            .await
            .expect("起推流失败");
        let (want_width, want_height) = device.viewport();
        assert_eq!(
            (viewport.width, viewport.height),
            (want_width, want_height),
            "{device:?} 的 StreamViewport 与设备档不符"
        );
        assert!(
            wait_for_frame(&frames, Duration::from_secs(5)).await,
            "{device:?} 没有推任何帧"
        );
        let collected = frames.lock().expect("frames").clone();
        let first = collected.first().expect("至少一帧");
        assert_eq!(
            (first.width, first.height),
            (want_width, want_height),
            "{device:?} 帧的像素尺寸不符：{:?}",
            (first.width, first.height)
        );
        assert_eq!(first.device, device, "帧里的设备档不符");
        eprintln!(
            "{device:?} viewport={}x{} 已推帧数={} 首帧 dataUrl 字节={}",
            first.width,
            first.height,
            collected.len(),
            first.data_url.len()
        );
        fixture.manager.unsubscribe("smoke").await;
    }

    teardown(fixture).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn set_device_should_be_cheap_when_tier_unchanged() {
    let fixture = fixture("same-tier").await;
    fixture
        .manager
        .set_device(DeviceProfile::Desktop)
        .await
        .expect("切到电脑档");

    let started = Instant::now();
    for _ in 0..20 {
        fixture
            .manager
            .set_device(DeviceProfile::Desktop)
            .await
            .expect("同档调用");
    }
    let same_tier = started.elapsed();

    let tiers = [
        DeviceProfile::Phone,
        DeviceProfile::Tablet,
        DeviceProfile::Desktop,
    ];
    let started = Instant::now();
    for index in 0..20 {
        fixture
            .manager
            .set_device(tiers[index % tiers.len()])
            .await
            .expect("换档调用");
    }
    let cross_tier = started.elapsed();

    eprintln!("同档 20 次={same_tier:?} 换档 20 次={cross_tier:?}");
    assert!(
        same_tier < Duration::from_millis(100),
        "同档应当几乎无耗时，实际 {same_tier:?}"
    );

    teardown(fixture).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn switching_device_should_not_leak_old_size_frames() {
    let fixture = fixture("switch").await;
    let frames = Arc::new(Mutex::new(Vec::<ScreenshotFrame>::new()));
    let sink = frames.clone();
    fixture
        .manager
        .subscribe("smoke", move |frame| {
            sink.lock().expect("frames").push(frame)
        })
        .await
        .expect("起推流失败");
    assert!(
        wait_for_frame(&frames, Duration::from_secs(5)).await,
        "电脑档没有推帧"
    );

    fixture
        .manager
        .set_device(DeviceProfile::Phone)
        .await
        .expect("切到手机档");
    tokio::time::sleep(Duration::from_millis(2500)).await;

    let collected = frames.lock().expect("frames").clone();
    for frame in &collected {
        assert_eq!(
            (frame.width, frame.height),
            frame.device.viewport(),
            "帧尺寸与自带设备档不符：{:?} {:?}",
            frame.device,
            (frame.width, frame.height)
        );
    }
    let first_phone = collected
        .iter()
        .position(|frame| frame.device == DeviceProfile::Phone)
        .expect("切档后没有出现手机档帧");
    assert!(
        collected[first_phone..]
            .iter()
            .all(|frame| frame.device == DeviceProfile::Phone),
        "换档后混入了旧尺寸帧：{:?}",
        collected
            .iter()
            .map(|frame| (frame.device, frame.width, frame.height))
            .collect::<Vec<_>>()
    );
    eprintln!(
        "切档后帧序列：{:?}",
        collected
            .iter()
            .map(|frame| (frame.device, frame.width, frame.height))
            .collect::<Vec<_>>()
    );

    teardown(fixture).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn cursor_should_follow_click() {
    let fixture = fixture("cursor").await;
    fixture
        .manager
        .set_device(DeviceProfile::Phone)
        .await
        .expect("切到手机档");
    let frames = Arc::new(Mutex::new(Vec::<ScreenshotFrame>::new()));
    let sink = frames.clone();
    fixture
        .manager
        .subscribe("smoke", move |frame| {
            sink.lock().expect("frames").push(frame)
        })
        .await
        .expect("起推流失败");
    assert!(
        wait_for_frame(&frames, Duration::from_secs(5)).await,
        "没有推帧"
    );
    assert!(
        frames
            .lock()
            .expect("frames")
            .first()
            .expect("至少一帧")
            .cursor
            .is_none(),
        "从没点过时光标必须是 null"
    );

    let page = fixture.manager.ensure_running().await.expect("取页面");
    let point = page.click_selector("#press").await.expect("点击失败");
    assert!(point.visible, "点击落点必须 visible");

    // 光标变化本身就会触发一帧；等它到。
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut last = None;
    while Instant::now() < deadline {
        last = frames.lock().expect("frames").last().cloned();
        if last.as_ref().is_some_and(|frame| frame.cursor.is_some()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    let frame = last.expect("至少一帧");
    let cursor = frame.cursor.expect("点击后光标必须随帧带出");
    assert!(cursor.visible, "点过之后 visible 恒为 true");
    assert!(
        (cursor.x - point.x).abs() < 0.001 && (cursor.y - point.y).abs() < 0.001,
        "帧里的光标要与点击返回的落点一致：{cursor:?} vs {point:?}"
    );
    eprintln!("点击落点={point:?} 帧光标={cursor:?}");

    // 顺带验元素选取：同一个坐标必须命中按钮。
    // 点过之后命中检索偶发返回空（实测整套跑一次约 1/8 概率，单独跑 6 次不复现，
    // 根因未定，怀疑是点后重绘期间命中测试未就绪）。所以这里重试几次，判的是「最终能命中」，
    // 不是「第一次就命中」；crate 侧的行为不变，现场由 `pick_element` 的 miss 日志去捞。
    let mut picked = None;
    for _ in 0..10 {
        picked = page
            .pick_element(point.x, point.y)
            .await
            .expect("元素选取失败");
        if picked.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let picked = picked.expect("按钮坐标上必须取到元素");
    assert!(
        picked.outer_html.contains("press"),
        "取到的元素应是按钮：{}",
        picked.outer_html
    );
    assert!(
        picked.rect.width > 0.0 && picked.rect.height > 0.0,
        "矩形必须有面积：{:?}",
        picked.rect
    );
    eprintln!(
        "元素 nodeId={} rect={:?} truncated={}",
        picked.node_id, picked.rect, picked.truncated
    );

    // 视口外坐标：CDP 会抛 `No node found at given location`，这一层必须翻成 `Ok(None)`。
    // 命令层对外承诺的是 `Option<PickedElement>`，点空白不该变成一条错误让前端去解析文案。
    let outside = page
        .pick_element(5000.0, 5000.0)
        .await
        .expect("视口外坐标不该报错");
    assert!(outside.is_none(), "视口外坐标必须返回 None");

    teardown(fixture).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn repeated_start_should_not_stack_streams() {
    let fixture = fixture("restart").await;
    fixture
        .manager
        .set_device(DeviceProfile::Phone)
        .await
        .expect("切到手机档");
    let counter = Arc::new(AtomicUsize::new(0));
    for _ in 0..5 {
        let bump = counter.clone();
        fixture
            .manager
            .subscribe("smoke", move |_frame| {
                bump.fetch_add(1, Ordering::SeqCst);
            })
            .await
            .expect("起推流失败");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let base = counter.load(Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(4)).await;
    let delta = counter.load(Ordering::SeqCst) - base;
    eprintln!("5 次 start 后，4 秒内新增帧数={delta}（base={base}）");
    // 一条流 1 fps 且画面每秒都变 → 约 4 帧；5 条叠加会到 20 帧上下。
    assert!(
        delta <= 6,
        "疑似定时器叠加：4 秒内推了 {delta} 帧"
    );

    teardown(fixture).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机 Chromium"]
async fn navigation_keeps_final_pixels() {
    use base64::Engine;
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").expect("绑定本地端口");
    let port = server.local_addr().expect("地址").port();
    let color = Arc::new(AtomicUsize::new(0));
    let current = color.clone();
    std::thread::spawn(move || {
        for stream in server.incoming().flatten() {
            let current = current.clone();
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buf = [0; 4096];
                if stream.read(&mut buf).unwrap_or(0) == 0 { return; }
                let rgb = ["red", "blue"][current.load(Ordering::SeqCst)];
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n<body style='background:white'><script>requestAnimationFrame(()=>requestAnimationFrame(()=>document.body.style.background='{rgb}'))</script>");
            });
        }
    });
    let fixture = fixture("nav-pixels").await;
    let page = fixture.manager.try_get_running().await.expect("页面");
    let frames = Arc::new(Mutex::new(Vec::new()));
    let sink = frames.clone();
    fixture.manager.subscribe("chat", move |frame| sink.lock().expect("帧").push(frame)).await.expect("订阅");
    let mut errors = Vec::new();
    for (i, host) in ["127.0.0.1", "127.0.0.1", "", "localhost", "", "127.0.0.1"].iter().enumerate() {
        color.store(i % 2, Ordering::SeqCst);
        if host.is_empty() { page.reload().await.expect("刷新"); }
        else if i == 0 { page.navigate(&format!("http://{host}:{port}/{i}")).await.expect("导航"); }
        else {
            page.eval(&format!(r#"document.body.innerHTML='<a href="http://{host}:{port}/{i}" style="position:fixed;inset:0">next</a>';true"#)).await.expect("普通链接");
            page.click_point(100.0, 100.0).await.expect("点击普通链接");
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
        let actual = page.eval("document.body.style.background").await.expect("页面背景");
        assert_eq!(actual, ["red", "blue"][i % 2]);
        let frames = std::mem::take(&mut *frames.lock().expect("帧"));
        let pixel = frames.last().and_then(|f| f.data_url.strip_prefix("data:image/jpeg;base64,")).map(|data| {
            let bytes = base64::engine::general_purpose::STANDARD.decode(data).expect("解码");
            image::load_from_memory(&bytes).expect("JPEG").into_rgb8().get_pixel(50, 50).0
        });
        if !pixel.is_some_and(|p| p[i % 2 * 2] > 200 && p[1] < 40) { errors.push((i, frames.len(), pixel)); }
    }
    teardown(fixture).await;
    assert!(errors.is_empty(), "页面已变色但推流末帧不符 {errors:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机 Chromium"]
async fn panel_link_opens_visible_page() {
    let fixture = fixture("link").await;
    let page = fixture.manager.try_get_running().await.expect("页面");
    std::fs::write(fixture.profile.join("next.html"), "<title>next</title><body style='background:blue'>next</body>").expect("落地页");
    page.eval(r#"document.body.innerHTML='<a style="position:fixed;inset:0" target="_blank" href="next.html">next</a>';true"#).await.expect("链接");
    let frames = Arc::new(Mutex::new(Vec::new()));
    let sink = frames.clone();
    fixture.manager.subscribe("chat", move |frame| sink.lock().expect("帧").push(frame)).await.expect("订阅");
    assert!(wait_for_frame(&frames, Duration::from_secs(5)).await);
    page.click_point(100.0, 100.0).await.expect("点击链接");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let actual = page.eval("[document.title,document.visibilityState,location.pathname.split('/').pop()]").await.expect("页面信息");
    let url = frames.lock().expect("帧").last().expect("最后一帧").url.clone();
    page.call("Page.stopScreencast", serde_json::json!({})).await.expect("模拟静默停流");
    frames.lock().expect("帧").clear();
    page.reload().await.expect("同址刷新");
    let recovered = wait_for_frame(&frames, Duration::from_secs(4)).await;
    let epoch = frames.lock().expect("帧").last().map(|frame| frame.epoch);
    frames.lock().expect("帧").clear();
    page.eval("document.body.style.background='red'").await.expect("恢复后再次重绘");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let last = frames.lock().expect("帧").last().cloned();
    teardown(fixture).await;
    use base64::Engine;
    let jpeg = last.expect("恢复后仍应持续出帧").data_url;
    let data = jpeg.strip_prefix("data:image/jpeg;base64,").expect("实时 JPEG");
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).expect("解码");
    let pixel = image::load_from_memory(&bytes).expect("图片").into_rgb8().get_pixel(50, 50).0;
    assert!(pixel[0] > 200 && pixel[2] < 40, "重绘颜色 {pixel:?}");
    assert!(recovered && epoch.is_some_and(|v| v > 1), "未恢复推流 {epoch:?}");
    assert_eq!(actual[0], "next", "当前面板 {actual:?}，最后帧地址 {url}");
    assert!(url.ends_with("next.html"), "最后帧地址 {url}");
}
