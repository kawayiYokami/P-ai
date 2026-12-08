//! 读输出管道：按上限保留前缀，超限后继续读到 EOF 丢弃。

use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::task::JoinHandle;

/// 读到 EOF，最多保留 `cap + 1` 字节。
///
/// 多留一个字节是为了让调用方能分辨「刚好到上限」与「被截断」。
/// 达到上限后必须继续读：提前停读会让子进程阻塞在写调用上，表现成命令莫名超时。
pub(crate) async fn read_stream<R: AsyncRead + Unpin>(
    mut reader: R,
    cap: usize,
) -> std::io::Result<Vec<u8>> {
    let limit = cap.saturating_add(1);
    let mut retained = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let read = reader.read(&mut buffer).await?;
        if read == 0 {
            return Ok(retained);
        }
        let room = limit.saturating_sub(retained.len());
        if room > 0 {
            retained.extend_from_slice(&buffer[..read.min(room)]);
        }
    }
}

/// 等读任务收尾，超过 `timeout` 就放弃它并当作没有输出。
///
/// 正常退出后管道会很快关闭；卡住只可能是后代进程还持着写端，这时既不能等它到末，
/// 也不该因此把一条已经跑完的命令判成失败。
pub(crate) async fn await_output(
    handle: &mut JoinHandle<std::io::Result<Vec<u8>>>,
    timeout: std::time::Duration,
) -> std::io::Result<Vec<u8>> {
    match tokio::time::timeout(timeout, &mut *handle).await {
        Ok(joined) => joined.map_err(std::io::Error::other)?,
        Err(_) => {
            handle.abort();
            Ok(Vec::new())
        }
    }
}
