//! 端到端：真起 shell，验证取消、超时、大输出与后代持管道四种情形。

use std::time::Duration;

use pai_exec::ExecError;
use pai_exec::ExecExpiration;
use pai_exec::OUTPUT_BYTES_CAP;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

fn shell(command: &str) -> Command {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd.exe");
        cmd.arg("/C").arg(command);
        cmd
    }
    #[cfg(unix)]
    {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg(command);
        cmd
    }
}

fn marker_path(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("pai-exec-{tag}-{}.txt", std::process::id()))
}

#[tokio::test]
async fn cancel_should_return_promptly_and_kill_the_tree() {
    let marker = marker_path("cancel");
    let _ = std::fs::remove_file(&marker);
    let script = format!("ping -n 4 127.0.0.1 >nul & echo done > \"{}\"", marker.display());
    #[cfg(unix)]
    let script = format!("(sleep 3; echo done > {}) & wait", marker.display());

    let cancellation = CancellationToken::new();
    let handle = cancellation.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(120)).await;
        handle.cancel();
    });

    let started = std::time::Instant::now();
    let result = pai_exec::run(
        shell(&script),
        ExecExpiration::TimeoutOrCancellation {
            timeout: Duration::from_secs(60),
            cancellation,
        },
    )
    .await;

    match result {
        Err(ExecError::Cancelled) => {}
        other => panic!("取消必须返回 Cancelled，实际: {other:?}"),
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "取消应在 2 秒内生效，实际 {:?}",
        started.elapsed()
    );

    // 等命令原本要跑完的时间再断言，否则「还在跑」与「已被杀」看不出差别。
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!marker.exists(), "取消后命令不应再跑到写出标记");
    let _ = std::fs::remove_file(&marker);
}

#[tokio::test]
async fn timeout_should_report_the_configured_limit() {
    let script = "ping -n 10 127.0.0.1 >nul";
    #[cfg(unix)]
    let script = "sleep 5";

    let result = pai_exec::run(
        shell(script),
        ExecExpiration::Timeout(Duration::from_millis(500)),
    )
    .await;

    match result {
        Err(ExecError::TimedOut { duration_ms }) => {
            assert_eq!(duration_ms, 500, "回报的时长必须就是用户给的上限");
        }
        other => panic!("超时必须返回 TimedOut，实际: {other:?}"),
    }
}

#[tokio::test]
async fn oversized_output_should_finish_without_deadlock() {
    let file = marker_path("big");
    std::fs::write(&file, vec![b'x'; OUTPUT_BYTES_CAP * 3]).expect("写入大文件");
    let name = file
        .file_name()
        .expect("文件名")
        .to_string_lossy()
        .to_string();
    let script = format!("type {name}");
    #[cfg(unix)]
    let script = format!("cat {name}");

    // 在文件所在目录执行：避免绝对路径在 cmd 下的引号与转义歧义。
    let mut command = shell(&script);
    command.current_dir(std::env::temp_dir());
    let result = pai_exec::run(command, ExecExpiration::Timeout(Duration::from_secs(30))).await;
    let _ = std::fs::remove_file(&file);

    let result = match result {
        Ok(result) => result,
        Err(err) => panic!("大输出必须正常完成，实际: {err:?}"),
    };
    assert!(
        result.ok,
        "命令应正常退出：exit={} stderr={:?}",
        result.exit_code,
        String::from_utf8_lossy(&result.stderr)
    );
    // 多留一个字节：上层据 `len > cap` 判断截断。
    assert_eq!(result.stdout.len(), OUTPUT_BYTES_CAP + 1);
}

#[cfg(unix)]
#[tokio::test]
async fn cancel_should_let_signal_aware_process_clean_up() {
    // 捕获 SIGTERM 的进程应当在宽限窗口里写完收尾标记再退出，而不是被直接 SIGKILL。
    let marker = marker_path("grace");
    let _ = std::fs::remove_file(&marker);
    let script = format!(
        "trap 'echo cleaned > {}; exit 0' TERM; sleep 5",
        marker.display()
    );

    let cancellation = CancellationToken::new();
    let handle = cancellation.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(120)).await;
        handle.cancel();
    });

    let result = pai_exec::run(
        shell(&script),
        ExecExpiration::TimeoutOrCancellation {
            timeout: Duration::from_secs(60),
            cancellation,
        },
    )
    .await;

    match result {
        Err(ExecError::Cancelled) => {}
        other => panic!("取消必须返回 Cancelled，实际: {other:?}"),
    }
    assert!(marker.exists(), "捕获 SIGTERM 的进程应有机会写完收尾标记");
    let _ = std::fs::remove_file(&marker);
}

#[tokio::test]
async fn normal_exit_should_wait_for_descendant_output() {
    // shell 立即退出，后台进程延迟写入：完成条件必须等 reader 收完，不能只等 child.wait()。
    let marker = "BG_MARKER_9f3a2c";
    let script = format!("echo done; (sleep 1; echo {marker}) &");
    #[cfg(windows)]
    let script = format!("echo done & (ping -n 2 127.0.0.1 >nul & echo {marker})");

    let result = pai_exec::run(
        shell(&script),
        ExecExpiration::Timeout(Duration::from_secs(5)),
    )
    .await
    .expect("命令应正常完成");

    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("done"), "应包含立即输出: {stdout:?}");
    assert!(stdout.contains(marker), "应包含延迟输出: {stdout:?}");
    assert!(
        result.duration_ms >= 900,
        "耗时必须包含等待 reader 的时间: {}ms",
        result.duration_ms
    );
}
