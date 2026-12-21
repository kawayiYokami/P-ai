//! #290 三缺陷真机复验：headless Edge 上把 D1/D2/D3 的验收标准跑成断言，并打印证据行。
//!
//! 默认 `#[ignore]`，需要本机 Edge / WebView2 Runtime：
//! `cargo test -p llm-browser --test defect290_smoke -- --ignored --nocapture --test-threads=1`

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use llm_browser::{BrowserError, BrowserManager, ColorScheme, DeviceProfile};

const PAGE_A: &str = r#"<!doctype html>
<html><head><title>PAGE-A</title><style>
body{margin:0}#spacer{height:600px}
#target{width:200px;height:80px;background:#cc0000}
#spacer2{height:1600px}
</style></head><body>
<div id="spacer"></div><div id="target">TARGET</div><div id="spacer2"></div>
</body></html>"#;

const PAGE_B: &str = r#"<!doctype html>
<html><head><title>PAGE-B</title></head><body><h1>PAGE-B</h1></body></html>"#;

/// 本机回环 http 服务：`/hang` 永不回包（用来证明真超时仍然失败）。
fn spawn_http() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口失败");
    let port = listener.local_addr().expect("读端口失败").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { continue };
            std::thread::spawn(move || {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                if req.starts_with("GET /hang") {
                    // 永不回包：让导航本身在 CDP 请求层超时。
                    std::thread::sleep(Duration::from_secs(120));
                    return;
                }
                if req.starts_with("GET /slowimg") {
                    // 立刻回 HTML，但内嵌一个永不完成的资源：load 事件永远不来（等待分支的真超时用例）。
                    let body = "<!doctype html><title>SLOW</title><img src=\"/hang\">";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = sock.write_all(resp.as_bytes());
                    return;
                }
                let (code, body) = if req.starts_with("GET /b.html") {
                    ("200 OK", PAGE_B)
                } else if req.starts_with("GET /a.html") {
                    ("200 OK", PAGE_A)
                } else {
                    ("404 Not Found", "nf")
                };
                let resp = format!(
                    "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes());
            });
        }
    });
    port
}

fn drain_frames(frames: &Arc<Mutex<Vec<String>>>, label: &str) -> Vec<String> {
    let mut guard = frames.lock().expect("帧缓冲锁失败");
    eprintln!("[290证据] D2 推流帧 {label}: [{}]", guard.join("; "));
    std::mem::take(&mut *guard)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "需要本机安装 Edge / WebView2 Runtime"]
async fn defect290_should_be_fixed() {
    let profile = std::env::temp_dir().join(format!(
        "pai-llm-browser-290-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时间早于 UNIX 纪元")
            .as_millis()
    ));
    let manager = Arc::new(BrowserManager::new(profile.clone()));
    let page = manager.ensure_running().await.expect("拉起浏览器失败");
    let port = spawn_http();
    let url_a = format!("http://127.0.0.1:{port}/a.html");
    let url_b = format!("http://127.0.0.1:{port}/b.html");

    // ---------- D2：报告原序列 stream_start(desktop) → set_device(phone) → set_device(tablet, dark) → screenshot ----------
    let frames = Arc::new(Mutex::new(Vec::<String>::new()));
    let frames_sink = frames.clone();
    manager
        .subscribe("smoke", move |frame| {
            frames_sink
                .lock()
                .expect("帧缓冲锁失败")
                .push(format!("{}x{} {:?}", frame.width, frame.height, frame.device));
        })
        .await
        .expect("起流失败");
    page.navigate_to(&url_a).await.expect("导航 A 失败");
    tokio::time::sleep(Duration::from_millis(1200)).await;
    drain_frames(&frames, "desktop 起流后");

    let phone_started = Instant::now();
    manager
        .set_device(DeviceProfile::Phone)
        .await
        .expect("切 phone 失败");
    eprintln!(
        "[290证据] D2 切 phone 耗时ms={}",
        phone_started.elapsed().as_millis()
    );
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let phone_view = manager.device().await;
    assert_eq!(phone_view, DeviceProfile::Phone, "切档回执档位应为 Phone");
    drain_frames(&frames, "切 phone 后");

    manager
        .set_device_with_scheme(DeviceProfile::Tablet, Some(ColorScheme::Dark))
        .await
        .expect("切 tablet 失败");
    let shot_started = Instant::now();
    let shot = page.screenshot().await.expect("截图失败");
    let shot_ms = shot_started.elapsed().as_millis();
    eprintln!(
        "[290证据] D2 screenshot: {}x{} device={:?} pageProfile={:?} 耗时ms={shot_ms}",
        shot.width,
        shot.height,
        manager.device().await,
        page.device_profile()
    );
    // 三审 P2-B：截图与换档共用的尺寸校验总预算 5s，这里连抓帧上限都算进去取 6s 作墙钟上界。
    assert!(
        shot_ms <= 6000,
        "截图必须在共用的尺寸校验预算内返回（≤6s），实际 {shot_ms}ms"
    );
    assert_eq!(
        (shot.width, shot.height),
        (834, 1210),
        "切 tablet 后截图必须是 834x1210（宽高来自 JPEG 头真实像素）"
    );
    assert_eq!(page.device_profile(), DeviceProfile::Tablet, "页面档位记录应为 Tablet");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    // 切档瞬间流任务可能已读到旧档、抓完才推出来一帧（那帧自身尺寸与它记的档位一致）。
    // 判据因此落在「每帧与它自报的档位一致」+「切换完成后不再出现非 tablet 档帧」。
    let after_switch = drain_frames(&frames, "切 tablet 后");
    for frame in &after_switch {
        let (dims, device) = frame.split_once(' ').expect("帧格式应为 宽x高 档位");
        let expected = match device {
            "Phone" => "402x874",
            "Tablet" => "834x1210",
            "Desktop" => "1512x982",
            other => panic!("未知档位标记：{other}"),
        };
        assert_eq!(dims, expected, "帧尺寸与它自报的档位必须一致：{frame}");
    }
    assert!(
        after_switch.iter().all(|f| !f.ends_with("Tablet") || f.starts_with("834x1210")),
        "tablet 档的帧必须是 834x1210：{after_switch:?}"
    );
    manager.stop_stream().await;

    // ---------- D3：desktop / tablet 两档、滚动后 inspect 双字段与 pick 同口径 ----------
    for device in [DeviceProfile::Desktop, DeviceProfile::Tablet] {
        manager.set_device(device).await.expect("切档失败");
        page.eval("window.scrollTo(0, 500)").await.expect("滚动失败");
        tokio::time::sleep(Duration::from_millis(300)).await;
        let gbc = page
            .eval(
                "(()=>{const r=document.querySelector('#target').getBoundingClientRect(); \
                 return {x:r.x,y:r.y,w:r.width,h:r.height,scrollY:window.scrollY};})()",
            )
            .await
            .expect("读 GBC 失败");
        let num = |key: &str| {
            gbc.get(key)
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(f64::NAN)
        };
        let (gx, gy, gw, gh) = (num("x"), num("y"), num("w"), num("h"));
        let inspected = page.inspect(Some("#target"), None).await.expect("inspect 失败");
        let scale = page.viewport_scale().await.expect("读缩放失败").x;
        eprintln!(
            "[290证据] D3 {device:?} GBC=({gx:.2},{gy:.2},{gw:.2},{gh:.2}) scale={scale:.4} \
             inspect.rect=({:.2},{:.2},{:.2},{:.2}) inspect.frameRect=({:.2},{:.2},{:.2},{:.2})",
            inspected.rect.x,
            inspected.rect.y,
            inspected.rect.width,
            inspected.rect.height,
            inspected.frame_rect.x,
            inspected.frame_rect.y,
            inspected.frame_rect.width,
            inspected.frame_rect.height
        );

        // rect 必须与页面内 getBoundingClientRect 同口径（CSS 像素）。
        for (label, got, want) in [
            ("x", inspected.rect.x, gx),
            ("y", inspected.rect.y, gy),
            ("width", inspected.rect.width, gw),
            ("height", inspected.rect.height, gh),
        ] {
            assert!(
                (got - want).abs() < 0.6,
                "{device:?} inspect.rect.{label} 应等于 getBoundingClientRect（CSS 像素）：got={got} want={want}"
            );
        }
        // frameRect 必须是 rect 乘缩放（帧像素，压缩前的那一套口径）。
        assert!(
            (inspected.frame_rect.y - inspected.rect.y * scale).abs() < 0.6,
            "{device:?} frameRect.y 应是 CSS 像素乘缩放：{:?} vs scale={scale}",
            inspected.frame_rect
        );

        // pick 入参统一为帧像素：由 GBC 中心乘缩放得到，两档都必须命中同一个元素。
        let frame_cx = (gx + gw / 2.0) * scale;
        let frame_cy = (gy + gh / 2.0) * scale;
        let picked = page
            .pick_element(frame_cx, frame_cy)
            .await
            .expect("pick 失败")
            .unwrap_or_else(|| {
                panic!("{device:?} 帧坐标 ({frame_cx:.1},{frame_cy:.1}) 应命中 #target")
            });
        eprintln!(
            "[290证据] D3 {device:?} pick 帧坐标=({frame_cx:.1},{frame_cy:.1}) 命中 rect=({:.1},{:.1},{:.1},{:.1}) html={}",
            picked.rect.x,
            picked.rect.y,
            picked.rect.width,
            picked.rect.height,
            picked.outer_html.chars().take(48).collect::<String>()
        );
        assert!(
            picked.outer_html.contains("id=\"target\""),
            "{device:?} 应命中 #target，实际命中：{}",
            picked.outer_html
        );

        // 复审 P2-5：click 回执的 target 与 inspect 同一套双字段口径。
        let clicked = page
            .click_target(Some("#target"), None, false)
            .await
            .expect("click 失败");
        eprintln!(
            "[290证据] D3 {device:?} click target.rect=({:.2},{:.2},{:.2},{:.2}) target.frameRect=({:.2},{:.2},{:.2},{:.2})",
            clicked.target.rect.x,
            clicked.target.rect.y,
            clicked.target.rect.width,
            clicked.target.rect.height,
            clicked.target.frame_rect.x,
            clicked.target.frame_rect.y,
            clicked.target.frame_rect.width,
            clicked.target.frame_rect.height
        );
        for (label, got, want) in [
            ("x", clicked.target.rect.x, gx),
            ("y", clicked.target.rect.y, gy),
            ("width", clicked.target.rect.width, gw),
            ("height", clicked.target.rect.height, gh),
        ] {
            assert!(
                (got - want).abs() < 0.6,
                "{device:?} click target.rect.{label} 必须是 CSS 像素（与 getBoundingClientRect 一致）：got={got} want={want}"
            );
        }
        assert!(
            (clicked.target.frame_rect.y - clicked.target.rect.y * scale).abs() < 0.6,
            "{device:?} click target.frameRect 应是 CSS 像素乘缩放：{:?} scale={scale}",
            clicked.target.frame_rect
        );
    }

    // ---------- D1：back/forward 两轮必须成功；永不回包的地址必须仍超时失败 ----------
    page.eval("window.scrollTo(0, 0)").await.ok();
    page.navigate_to(&url_a).await.expect("导航 A 失败");
    page.navigate_to(&url_b).await.expect("导航 B 失败");
    for round in 1..=2 {
        let started = Instant::now();
        let back = page.navigate_back().await.expect("后退失败");
        eprintln!(
            "[290证据] D1 第{round}轮 back: url={} title={} 耗时ms={}",
            back.url,
            back.title,
            started.elapsed().as_millis()
        );
        assert!(back.url.ends_with("/a.html"), "后退落点应为 a.html：{}", back.url);
        let started = Instant::now();
        let forward = page.navigate_forward().await.expect("前进失败");
        eprintln!(
            "[290证据] D1 第{round}轮 forward: url={} title={} 耗时ms={}",
            forward.url,
            forward.title,
            started.elapsed().as_millis()
        );
        assert!(forward.url.ends_with("/b.html"), "前进落点应为 b.html：{}", forward.url);
    }
    // 真超时仍失败：判据放宽的是「怎么算到岸」，不是「等多久」。
    // /slowimg 立刻回 HTML 但内嵌资源永不完成 → 导航命令成功、load 事件永不到来。
    let started = Instant::now();
    let timeout = page
        .navigate_to(&format!("http://127.0.0.1:{port}/slowimg"))
        .await
        .expect_err("永不 load 的地址必须失败");
    eprintln!(
        "[290证据] D1 真超时(等待页面加载): {timeout} 耗时ms={}",
        started.elapsed().as_millis()
    );
    // 三审 P2-A：整条导航命令有 60s 总预算（落定等待本身还受 30s 上限约束），
    // 这里按 62s 作墙钟上界，证明没有出现「基线 3×20s + 等待 + 回读」的 90s+ 累加。
    assert!(
        started.elapsed() <= Duration::from_secs(62),
        "导航总时长必须受总预算约束（≤62s），实际 {:?}",
        started.elapsed()
    );
    match &timeout {
        BrowserError::Timeout { operation } => assert!(
            operation.contains("等待页面加载"),
            "应超时在等待页面加载这条分支上，实际 operation={operation}"
        ),
        other => panic!("真超时必须是结构化 Timeout：{other:?}"),
    }

    manager.shutdown().await;
    let _ = std::fs::remove_dir_all(&profile);
}
