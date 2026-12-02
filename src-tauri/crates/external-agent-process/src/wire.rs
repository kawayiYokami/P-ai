//! 真进程通道：把 [`RunningProcess`] 接成 JSON-RPC 的行流。
//!
//! 协议族各自管「发什么帧」；这里只管把一行写进对端 stdin、从 stdout 读一行回来，
//! 以及取消时杀掉整棵树。

use async_trait::async_trait;
use external_agent_core::jsonrpc::JsonRpcWire;

use crate::runner::RunningProcess;

/// 真进程通道。
pub struct ProcessWire {
    pub process: RunningProcess,
}

#[async_trait]
impl JsonRpcWire for ProcessWire {
    async fn send(&mut self, line: &str) -> std::io::Result<()> {
        let mut frame = Vec::with_capacity(line.len() + 1);
        frame.extend_from_slice(line.as_bytes());
        frame.push(b'\n');
        self.process.write_stdin(&frame).await
    }

    async fn recv(&mut self) -> std::io::Result<Option<String>> {
        self.process.read_line().await
    }

    fn kill(&mut self) {
        self.process.kill_tree();
    }
}
