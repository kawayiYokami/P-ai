//! 共享浏览器进程：全应用共用一份 Chromium profile 与一个进程，
//! 页面由各会话的 [`crate::manager::BrowserManager`] 在这个进程里各自打开。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tokio::sync::Mutex;

use crate::discovery::discover;
use crate::error::BrowserError;
use crate::launch::{EngineProcess, LaunchOptions};
use crate::transport::CdpConnection;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);

struct EngineRunning {
    process: EngineProcess,
    connection: Arc<CdpConnection>,
}

struct EngineState {
    running: Option<EngineRunning>,
    consecutive_failures: u32,
}

/// 全应用唯一的 Chromium 进程与 profile。各会话的浏览器页面共享它，
/// 登录态、缓存和站点设置因此在所有会话之间自然共用。
pub(crate) struct SharedEngine {
    profile_dir: PathBuf,
    state: Mutex<EngineState>,
    launch_op: Mutex<()>,
}

impl SharedEngine {
    pub(crate) fn new(profile_dir: PathBuf) -> Self {
        Self {
            profile_dir,
            state: Mutex::new(EngineState {
                running: None,
                consecutive_failures: 0,
            }),
            launch_op: Mutex::new(()),
        }
    }

    pub(crate) fn profile_dir(&self) -> &Path {
        &self.profile_dir
    }

    /// 确保共享进程存活并返回同一条 CDP 连接；并发调用只拉起一次进程。
    pub(crate) async fn ensure_running(&self) -> Result<Arc<CdpConnection>, BrowserError> {
        let _op = self.launch_op.lock().await;
        {
            let mut state = self.state.lock().await;
            if let Some(running) = state.running.as_mut() {
                if !running.connection.is_closed() && running.process.is_alive() {
                    return Ok(running.connection.clone());
                }
                log::warn!("[LLM 浏览器] 开始 任务=重启浏览器 原因=连接已断开");
            }
            if let Some(mut stale) = state.running.take() {
                stale.process.kill();
            }
        }

        let failures = self.state.lock().await.consecutive_failures;
        if failures > 0 {
            let exponent = failures.min(5) - 1;
            let delay = Duration::from_millis(250u64 << exponent).min(Duration::from_secs(5));
            log::info!(
                "[LLM 浏览器] 开始 任务=退避重试 失败次数={failures} 等待毫秒={}",
                delay.as_millis()
            );
            tokio::time::sleep(delay).await;
        }

        let discovery = discover();
        if discovery.found.is_empty() {
            self.state.lock().await.consecutive_failures = failures.saturating_add(1);
            return Err(BrowserError::NoBrowserFound {
                searched: discovery.searched,
            });
        }

        let mut reasons = Vec::new();
        for executable in discovery.found {
            match self.launch_one(&executable).await {
                Ok(running) => {
                    let connection = running.connection.clone();
                    let mut state = self.state.lock().await;
                    state.consecutive_failures = 0;
                    state.running = Some(running);
                    return Ok(connection);
                }
                Err(err) => {
                    log::warn!(
                        "[LLM 浏览器] 失败 任务=启动候选 路径={} 原因={err}",
                        executable.display()
                    );
                    reasons.push(err.to_string());
                }
            }
        }
        self.state.lock().await.consecutive_failures = failures.saturating_add(1);
        Err(BrowserError::AllCandidatesFailed { reasons })
    }

    /// 共享进程当前是否存活（连接未关且进程还在），且仍是调用方持有的那条连接。
    pub(crate) async fn is_connection_alive(&self, connection: &Arc<CdpConnection>) -> bool {
        let mut state = self.state.lock().await;
        state.running.as_mut().is_some_and(|running| {
            !running.connection.is_closed()
                && running.process.is_alive()
                && Arc::ptr_eq(&running.connection, connection)
        })
    }

    /// 共享进程当前是否存活（连接未关且进程还在）。
    pub(crate) async fn is_alive(&self) -> bool {
        let mut state = self.state.lock().await;
        state
            .running
            .as_mut()
            .is_some_and(|running| !running.connection.is_closed() && running.process.is_alive())
    }

    /// 连接断开或进程已退出时收掉旧进程，供各会话的 manager 统一进入失败态。
    pub(crate) async fn reap_if_dead(&self) {
        let stale = {
            let mut state = self.state.lock().await;
            let alive = state
                .running
                .as_mut()
                .is_some_and(|running| !running.connection.is_closed() && running.process.is_alive());
            if alive {
                None
            } else {
                state.running.take()
            }
        };
        if let Some(mut stale) = stale {
            stale.process.kill();
        }
    }

    async fn launch_one(&self, executable: &PathBuf) -> Result<EngineRunning, BrowserError> {
        let options = LaunchOptions {
            executable: executable.clone(),
            user_data_dir: self.profile_dir.clone(),
            extra_args: Vec::new(),
        };
        let mut process = EngineProcess::spawn(&options)?;
        let (reader, writer) = process.take_pipes();
        let connection = CdpConnection::connect(reader, writer);

        let version = match tokio::time::timeout(
            HANDSHAKE_TIMEOUT,
            connection.call("Browser.getVersion", json!({})),
        )
        .await
        {
            Ok(Ok(version)) => version,
            Ok(Err(err)) => {
                process.kill();
                return Err(err);
            }
            Err(_) => {
                process.kill();
                return Err(BrowserError::Timeout {
                    operation: "等待浏览器握手".to_string(),
                });
            }
        };
        let product = version
            .get("product")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("未知版本");
        log::info!(
            "[LLM 浏览器] 完成 任务=启动浏览器 路径={} 版本={product} 进程={} profile={}",
            executable.display(),
            process.pid(),
            self.profile_dir.display()
        );
        Ok(EngineRunning {
            process,
            connection,
        })
    }

    /// 关闭共享进程：先 `Browser.close`，等进程自行退出；超时才落到作业对象强杀。
    pub(crate) async fn shutdown(&self) {
        let _op = self.launch_op.lock().await;
        let running = self.state.lock().await.running.take();
        let Some(EngineRunning {
            mut process,
            connection,
        }) = running
        else {
            return;
        };

        let closed = tokio::time::timeout(
            CLOSE_TIMEOUT,
            connection.call("Browser.close", json!({})),
        )
        .await;
        match closed {
            Ok(Ok(_)) => log::info!("[LLM 浏览器] 完成 任务=Browser.close"),
            Ok(Err(err)) => log::warn!("[LLM 浏览器] 跳过 任务=Browser.close 原因={err}"),
            Err(_) => log::warn!("[LLM 浏览器] 跳过 任务=Browser.close 原因=等待超时"),
        }

        let pid = process.pid();
        let exited = tokio::task::spawn_blocking(move || {
            let exited = process.wait_for_exit(EXIT_TIMEOUT);
            if !exited {
                log::warn!("[LLM 浏览器] 开始 任务=强制结束浏览器 进程={pid}");
                process.kill();
            }
            exited
        })
        .await
        .unwrap_or(false);
        if exited {
            log::info!("[LLM 浏览器] 完成 任务=关闭浏览器 进程={pid}");
        } else {
            log::warn!("[LLM 浏览器] 完成 任务=强制关闭浏览器 进程={pid}");
        }
    }
}
