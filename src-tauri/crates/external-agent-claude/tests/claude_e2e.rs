//! 端到端：起一个假 CLI，跑一轮，验证事件流与取消。
//!
//! 假 CLI 是平台脚本：Windows 用 `.cmd`，Unix 用 `sh`。它不认任何参数，只按行吐
//! 预先写好的 stream-json，够验「起进程 → 读行 → 翻译 → 收尾」和「取消杀树」两件事。

#![cfg(windows)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use external_agent_claude::claude::ClaudeClient;
use external_agent_core::{
    ExternalAgentClient, ExternalStopReason, ExternalStreamEvent, ExternalTurnRequest,
};

fn temp_dir(tag: &str) -> PathBuf {
    let unique = format!(
        "external-agent-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    );
    let dir = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

/// `.cmd` 必须 CRLF，否则 cmd.exe 会把续行符吃掉。
fn write_fake_cmd(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("fake-claude.cmd");
    let mut file = std::fs::File::create(&path).expect("写假 CLI");
    file.write_all(body.replace('\n', "\r\n").as_bytes())
        .expect("写假 CLI 内容");
    path
}

fn request(dir: &Path, cancel: CancellationToken) -> ExternalTurnRequest {
    ExternalTurnRequest {
        mcp_servers: Vec::new(),
        prompt: "hi".to_string(),
        cwd: dir.to_string_lossy().into_owned(),
        resume_session_id: None,
        model: None,
        thinking_level: None,
        cancel,
    }
}

#[tokio::test]
async fn runs_one_turn_and_streams_events() {
    let dir = temp_dir("e2e-ok");
    let script = write_fake_cmd(
        &dir,
        r#"@echo off
echo {"type":"system","session_id":"ses-1"}
echo {"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"hello"}]}}
echo {"type":"result","subtype":"success","is_error":false,"session_id":"ses-1","result":"done"}
"#,
    );
    let client = ClaudeClient::new().with_program(script.to_string_lossy().into_owned());

    let (tx, mut rx) = mpsc::channel(32);
    let output = client
        .run_turn(request(&dir, CancellationToken::new()), tx)
        .await
        .expect("应当跑完一轮");

    assert_eq!(output.session_id.as_deref(), Some("ses-1"));
    assert_eq!(output.stop_reason, ExternalStopReason::Completed);

    let mut events = Vec::new();
    while let Some(event) = rx.recv().await {
        events.push(event);
    }
    assert!(
        events
            .iter()
            .any(|event| matches!(event, ExternalStreamEvent::TextDelta(text) if text == "hello")),
        "应当收到正文增量，实际 {events:?}"
    );
}

#[tokio::test]
async fn cancel_kills_the_process_and_returns_cancelled() {
    let dir = temp_dir("e2e-cancel");
    let script = write_fake_cmd(
        &dir,
        r#"@echo off
echo {"type":"system","session_id":"ses-cancel"}
:loop
echo {"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"tick"}]}}
ping -n 2 127.0.0.1 >nul
goto loop
"#,
    );
    let client = std::sync::Arc::new(
        ClaudeClient::new().with_program(script.to_string_lossy().into_owned()),
    );

    let cancel = CancellationToken::new();
    let (tx, mut rx) = mpsc::channel(32);

    let worker = {
        let client = std::sync::Arc::clone(&client);
        let request = request(&dir, cancel.clone());
        tokio::spawn(async move { client.run_turn(request, tx).await })
    };

    // 等它至少吐出几条事件，证明进程真的在跑。
    for _ in 0..3 {
        tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("等事件超时")
            .expect("事件通道提前关闭");
    }

    cancel.cancel();
    let output = tokio::time::timeout(Duration::from_secs(10), worker)
        .await
        .expect("取消后应当很快返回")
        .expect("任务不应 panic")
        .expect("取消不是错误");

    assert_eq!(output.stop_reason, ExternalStopReason::Cancelled);
    assert_eq!(output.session_id.as_deref(), Some("ses-cancel"));
}

#[tokio::test]
async fn reports_failure_when_the_agent_reports_an_error() {
    let dir = temp_dir("e2e-fail");
    let script = write_fake_cmd(
        &dir,
        r#"@echo off
echo {"type":"result","subtype":"error","is_error":true,"session_id":"ses-bad","result":"boom"}
"#,
    );
    let client = ClaudeClient::new().with_program(script.to_string_lossy().into_owned());

    let (tx, _rx) = mpsc::channel(32);
    let output = client
        .run_turn(request(&dir, CancellationToken::new()), tx)
        .await
        .expect("跑起来本身不算错误");

    assert_eq!(
        output.stop_reason,
        ExternalStopReason::Failed("boom".to_string())
    );
}
