//! GIF 录制：固定帧率抓帧、缓冲降帧、落盘编码。
//!
//! 与推流的分工写死在这里：推流是「1 秒 1 帧、画面或光标变了才推」，录制是
//! 「固定间隔抓帧、不看变化」；但两边共用 `stream::capture_jpeg_bytes` 同一把
//! 截图锁与同一条抓帧路径（见 PageSession 的 capture_lock 字段注释），
//! 录制任务只是按自己的节拍在锁里排队抓帧，绝不另起一条定时器互抢截图。
//!
//! 录制期间换设备档由 manager 层拒绝（帧尺寸与首帧不一致的帧在编码层丢弃）；
//! 页面导航不拦——导航前后尺寸没变就照录，变了的帧按尺寸不符丢弃并计数。
//!
//! 已知限制：256 色全局量化、不抖动，照片类画面会有色带；不拉 ffmpeg 外部进程。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::page::PageSession;
use crate::stream::capture_jpeg_bytes;

/// 默认帧率。
pub const DEFAULT_FPS: u32 = 10;
/// 帧率硬上限：再高只是把同一画面拆成更多近重复帧，体积线性涨、信息不涨。
pub const MAX_FPS: u32 = 15;
/// 默认最长时长。
pub const DEFAULT_DURATION_MS: u64 = 15_000;
/// 时长硬上限：与默认值同为 15 秒，演示动图到点自停、不支持续录。
pub const MAX_DURATION_MS: u64 = 15_000;
/// 时长下限：低于这个数录出来的东西没有可看性，多半是误传了秒当毫秒。
pub const MIN_DURATION_MS: u64 = 500;
/// 帧缓冲总字节上限（JPEG 原始帧字节）。超了开始隔帧丢弃，并把 truncated 置真。
pub const MAX_BUFFER_BYTES: usize = 32 * 1024 * 1024;
/// 帧数硬上限：高于时长×帧率的自然上限（15s × 15fps = 225），防极端参数把内存撑爆。
pub const MAX_FRAMES: usize = 450;

pub fn clamp_fps(fps: Option<u32>) -> u32 {
    fps.unwrap_or(DEFAULT_FPS).clamp(1, MAX_FPS)
}

pub fn clamp_duration_ms(duration_ms: Option<u64>) -> u64 {
    duration_ms
        .unwrap_or(DEFAULT_DURATION_MS)
        .clamp(MIN_DURATION_MS, MAX_DURATION_MS)
}

fn interval_for_fps(fps: u32) -> Duration {
    Duration::from_millis((1000 / fps.max(1)) as u64)
}

/// GIF 帧延迟（百分之一秒）缺省值：由帧率换算，最小 2cs（浏览器会把小于 2cs 的延迟抬上去）。
pub fn delay_cs_for_fps(fps: u32) -> u16 {
    let cs = (1000 / fps.max(1)) / 10;
    (cs as u16).max(2)
}

#[derive(Debug, Clone)]
pub struct BufferedFrame {
    pub jpeg: Vec<u8>,
    pub ts_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    Accepted,
    SkippedSizeMismatch,
    SkippedOverCap,
}

/// 录制帧缓冲：首帧定尺寸，后续尺寸不符的帧丢弃；超字节/帧数上限后隔帧丢弃。
pub struct RecorderBuffer {
    frames: Vec<BufferedFrame>,
    total_bytes: usize,
    dimensions: Option<(u32, u32)>,
    pub truncated: bool,
    pub skipped_frames: u32,
    cap_bytes: usize,
    max_frames: usize,
    drop_next_over_cap: bool,
}

impl RecorderBuffer {
    pub fn new() -> Self {
        Self::with_caps(MAX_BUFFER_BYTES, MAX_FRAMES)
    }

    pub fn with_caps(cap_bytes: usize, max_frames: usize) -> Self {
        Self {
            frames: Vec::new(),
            total_bytes: 0,
            dimensions: None,
            truncated: false,
            skipped_frames: 0,
            cap_bytes,
            max_frames,
            drop_next_over_cap: false,
        }
    }

    pub fn push(
        &mut self,
        jpeg: Vec<u8>,
        width: u32,
        height: u32,
        ts_ms: u64,
    ) -> PushOutcome {
        match self.dimensions {
            None => self.dimensions = Some((width, height)),
            Some(expected) if expected != (width, height) => {
                self.skipped_frames += 1;
                return PushOutcome::SkippedSizeMismatch;
            }
            _ => {}
        }
        if self.frames.len() >= self.max_frames {
            self.truncated = true;
            self.skipped_frames += 1;
            return PushOutcome::SkippedOverCap;
        }
        if self.total_bytes + jpeg.len() > self.cap_bytes {
            self.truncated = true;
            if self.drop_next_over_cap {
                self.drop_next_over_cap = false;
                self.skipped_frames += 1;
                return PushOutcome::SkippedOverCap;
            }
            self.drop_next_over_cap = true;
        }
        self.total_bytes += jpeg.len();
        self.frames.push(BufferedFrame { jpeg, ts_ms });
        PushOutcome::Accepted
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        self.dimensions
    }

    pub fn take_frames(&mut self) -> Vec<BufferedFrame> {
        std::mem::take(&mut self.frames)
    }
}

impl Default for RecorderBuffer {
    fn default() -> Self {
        Self::new()
    }
}

/// 每帧延迟（cs）：相邻帧时间戳之差换算，最后一帧用缺省间隔；最小 2cs。
pub fn frame_delays_cs(frames: &[BufferedFrame], default_interval_cs: u16) -> Vec<u16> {
    frames
        .iter()
        .enumerate()
        .map(|(index, frame)| match frames.get(index + 1) {
            Some(next) => {
                let diff_ms = next.ts_ms.saturating_sub(frame.ts_ms);
                (((diff_ms + 5) / 10) as u16).max(2)
            }
            None => default_interval_cs.max(2),
        })
        .collect()
}

/// 同步编码（应在 spawn_blocking 里调）：JPEG 帧逐帧解码 → 256 色量化 → GIF89a。
/// 返回写入字节数；任何一帧解码失败整体失败，不产出半截文件误报成功。
pub fn encode_gif(
    frames: &[BufferedFrame],
    width: u32,
    height: u32,
    default_delay_cs: u16,
    output_path: &Path,
) -> Result<u64, String> {
    if frames.is_empty() {
        return Err("没有可编码的帧".to_string());
    }
    if !(1..=u32::from(u16::MAX)).contains(&width) || height == 0 || height > u32::from(u16::MAX) {
        return Err(format!("不支持的画幅尺寸：{width}x{height}"));
    }
    let delays = frame_delays_cs(frames, default_delay_cs);
    let mut encoder = gif::Encoder::new(Vec::new(), width as u16, height as u16, &[])
        .map_err(|err| format!("GIF 编码器创建失败：{err}"))?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .map_err(|err| format!("GIF 循环设置失败：{err}"))?;
    for (frame, delay) in frames.iter().zip(delays.iter()) {
        let image = image::load_from_memory(&frame.jpeg)
            .map_err(|err| format!("JPEG 帧解码失败：{err}"))?;
        let rgba = image.to_rgba8();
        if rgba.width() != width || rgba.height() != height {
            return Err(format!(
                "帧尺寸与首帧不一致：期望 {width}x{height}，实际 {}x{}",
                rgba.width(),
                rgba.height()
            ));
        }
        let mut pixels = rgba.into_raw();
        let mut gif_frame =
            gif::Frame::from_rgba_speed(width as u16, height as u16, &mut pixels, 10);
        gif_frame.delay = *delay;
        encoder
            .write_frame(&gif_frame)
            .map_err(|err| format!("GIF 写帧失败：{err}"))?;
    }
    let bytes = encoder
        .into_inner()
        .map_err(|err| format!("GIF 收尾失败：{err}"))?;
    std::fs::write(output_path, &bytes)
        .map_err(|err| format!("GIF 落盘失败 {}：{err}", output_path.display()))?;
    Ok(bytes.len() as u64)
}

/// 一次录制的运行态；停录时由 manager 从槽里整体取出消费。
pub struct RecordingState {
    pub id: String,
    pub fps: u32,
    pub output_dir: PathBuf,
    pub started_at: Instant,
    pub stop: Arc<AtomicBool>,
    pub finished: Arc<AtomicBool>,
    pub buffer: Arc<StdMutex<RecorderBuffer>>,
    handle: Option<tokio::task::JoinHandle<()>>,
}

impl RecordingState {
    /// 单测用：构造一段已到时的录制（带 `frames` 张可编码的小 JPEG，不再起抓帧任务），
    /// 用来验证自动收割与完成槽位，不依赖真实浏览器。
    #[cfg(test)]
    pub(crate) fn finished_for_test(
        id: String,
        fps: u32,
        output_dir: PathBuf,
        frames: usize,
    ) -> Self {
        use image::{DynamicImage, ImageBuffer, Rgb};
        let image = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(4, 2, Rgb([200u8, 30, 30])));
        let mut jpeg = Vec::new();
        image
            .write_to(
                &mut std::io::Cursor::new(&mut jpeg),
                image::ImageFormat::Jpeg,
            )
            .expect("测试 JPEG 应能编码");
        let buffer = Arc::new(StdMutex::new(RecorderBuffer::new()));
        {
            let mut guard = buffer.lock().expect("测试缓冲锁不应中毒");
            for index in 0..frames {
                guard.push(jpeg.clone(), 4, 2, index as u64 * 100);
            }
        }
        Self {
            id,
            fps,
            output_dir,
            started_at: Instant::now(),
            stop: Arc::new(AtomicBool::new(true)),
            finished: Arc::new(AtomicBool::new(true)),
            buffer,
            handle: None,
        }
    }

    /// 建状态并同拍起抓帧任务（缓冲/停止标志/任务句柄都在这里配齐）。
    pub(crate) fn spawn(
        page: Arc<PageSession>,
        id: String,
        fps: u32,
        duration_ms: u64,
        output_dir: PathBuf,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let buffer = Arc::new(StdMutex::new(RecorderBuffer::new()));
        let handle = spawn_recording(
            page,
            buffer.clone(),
            stop.clone(),
            finished.clone(),
            fps,
            duration_ms,
        );
        Self {
            id,
            fps,
            output_dir,
            started_at: Instant::now(),
            stop,
            finished,
            buffer,
            handle: Some(handle),
        }
    }

    pub fn is_active(&self) -> bool {
        !self.finished.load(Ordering::Acquire)
    }

    /// 等录制任务收工（停录时在标志位之后调用）；超时只记 warn 不无限等。
    pub async fn join(&mut self) {
        if let Some(handle) = self.handle.take() {
            match tokio::time::timeout(Duration::from_secs(5), handle).await {
                Ok(_) => {}
                Err(_) => log::warn!("[LLM 浏览器] 跳过 任务=停录等待 原因=录制任务 5 秒内未退出"),
            }
        }
    }
}

/// 停录回包。字段对前端录制状态机：`bytes` 是文件大小，`durationMs` 是实际录制时长。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GifResult {
    pub path: String,
    pub bytes: u64,
    pub frames: usize,
    pub duration_ms: u64,
    pub truncated: bool,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub skipped_frames: u32,
}

/// 开始录制回包：`id` 供停录对账与产物命名，`maxDurationMs` 与 `fps` 是本次实际
/// 钳过的上限，前端据此显示倒计时，不必自己猜默认值。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStarted {
    pub id: String,
    pub max_duration_ms: u64,
    pub fps: u32,
}

/// 起录制抓帧任务。节拍按时刻表走（第 n 帧目标时刻 = 起点 + n×interval），
/// 抓帧耗时从间隔里扣，不叠加在 interval 之上——否则实际帧率会被抓帧耗时
/// 稀释成名义值的一半。落后于时刻表就立刻补抓，不攒债。
/// 抓帧失败只记 warn 继续下一拍（截图忙、页面导航瞬间都可能短暂失败）。
pub(crate) fn spawn_recording(
    page: Arc<PageSession>,
    buffer: Arc<StdMutex<RecorderBuffer>>,
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    fps: u32,
    duration_ms: u64,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let started = Instant::now();
        let interval = interval_for_fps(fps);
        let mut tick: u32 = 0;
        loop {
            if stop.load(Ordering::Acquire) {
                break;
            }
            if started.elapsed() >= Duration::from_millis(duration_ms) {
                break;
            }
            match capture_jpeg_bytes(&page).await {
                Ok((jpeg, width, height)) => {
                    let ts_ms = started.elapsed().as_millis() as u64;
                    if let Ok(mut guard) = buffer.lock() {
                        guard.push(jpeg, width, height, ts_ms);
                    }
                }
                Err(err) => {
                    log::warn!("[LLM 浏览器] 失败 任务=GIF 抓帧 原因={err}");
                }
            }
            tick += 1;
            let target = started + interval * tick;
            let now = Instant::now();
            if target > now {
                tokio::time::sleep(target - now).await;
            }
        }
        finished.store(true, Ordering::Release);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_started_should_serialize_camel_case_limits() {
        let value = serde_json::to_value(RecordingStarted {
            id: "rec-1".to_string(),
            max_duration_ms: 15_000,
            fps: 10,
        })
        .expect("开始回执应可序列化");
        assert_eq!(value["id"], "rec-1");
        assert_eq!(value["maxDurationMs"], 15_000);
        assert_eq!(value["fps"], 10);
        assert!(
            value.get("max_duration_ms").is_none(),
            "前端按 camelCase 读：{value}"
        );
    }

    #[test]
    fn clamps_should_bound_fps_and_duration() {
        // 演示录制口径：最长 15 秒，默认值就是上限，给更大的时长按 15 秒执行。
        assert_eq!(MAX_DURATION_MS, 15_000);
        assert_eq!(DEFAULT_DURATION_MS, MAX_DURATION_MS);

        assert_eq!(clamp_fps(None), DEFAULT_FPS);
        assert_eq!(clamp_fps(Some(0)), 1);
        assert_eq!(clamp_fps(Some(99)), MAX_FPS);
        assert_eq!(clamp_fps(Some(12)), 12);

        assert_eq!(clamp_duration_ms(None), DEFAULT_DURATION_MS);
        assert_eq!(clamp_duration_ms(Some(0)), MIN_DURATION_MS);
        assert_eq!(clamp_duration_ms(Some(999_999)), MAX_DURATION_MS);
        assert_eq!(clamp_duration_ms(Some(5_000)), 5_000);
    }

    #[test]
    fn buffer_should_drop_size_mismatch_frames() {
        let mut buffer = RecorderBuffer::new();
        assert_eq!(
            buffer.push(vec![1, 2, 3], 390, 844, 0),
            PushOutcome::Accepted
        );
        assert_eq!(
            buffer.push(vec![4, 5], 1280, 800, 100),
            PushOutcome::SkippedSizeMismatch,
            "与首帧尺寸不一致的帧必须丢"
        );
        assert_eq!(buffer.take_frames().len(), 1);
        assert_eq!(buffer.skipped_frames, 1);
        assert_eq!(buffer.dimensions(), Some((390, 844)));
        assert!(!buffer.truncated, "尺寸丢帧不算截断");
    }

    #[test]
    fn buffer_should_alternate_drop_over_byte_cap_and_mark_truncated() {
        let mut buffer = RecorderBuffer::with_caps(100, 450);
        let frame = |byte: u8| vec![byte; 60];
        assert_eq!(buffer.push(frame(1), 4, 2, 0), PushOutcome::Accepted);
        assert_eq!(
            buffer.push(frame(2), 4, 2, 100),
            PushOutcome::Accepted,
            "超限的第一帧仍收，把隔帧丢的开关打开"
        );
        assert_eq!(
            buffer.push(frame(3), 4, 2, 200),
            PushOutcome::SkippedOverCap,
            "下一帧隔帧丢弃"
        );
        assert_eq!(
            buffer.push(frame(4), 4, 2, 300),
            PushOutcome::Accepted,
            "再下一帧收回"
        );
        assert!(buffer.truncated, "超限必须置 truncated");
        assert_eq!(buffer.take_frames().len(), 3);
        assert_eq!(buffer.skipped_frames, 1);
    }

    #[test]
    fn buffer_should_stop_at_frame_cap() {
        let mut buffer = RecorderBuffer::with_caps(usize::MAX, 2);
        assert_eq!(buffer.push(vec![1], 4, 2, 0), PushOutcome::Accepted);
        assert_eq!(buffer.push(vec![2], 4, 2, 100), PushOutcome::Accepted);
        assert_eq!(
            buffer.push(vec![3], 4, 2, 200),
            PushOutcome::SkippedOverCap
        );
        assert!(buffer.truncated);
        assert_eq!(buffer.take_frames().len(), 2);
    }

    #[test]
    fn frame_delays_should_follow_timestamps() {
        let frames = vec![
            BufferedFrame { jpeg: vec![1], ts_ms: 0 },
            BufferedFrame { jpeg: vec![2], ts_ms: 100 },
            BufferedFrame { jpeg: vec![3], ts_ms: 250 },
        ];
        assert_eq!(frame_delays_cs(&frames, 10), vec![10, 15, 10]);
    }

    fn tiny_jpeg() -> Vec<u8> {
        use image::{DynamicImage, ImageBuffer, Rgb};
        let image = DynamicImage::ImageRgb8(ImageBuffer::from_pixel(
            4,
            2,
            Rgb([200u8, 30, 30]),
        ));
        let mut bytes = Vec::new();
        image
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Jpeg,
            )
            .expect("测试 JPEG 应能编码");
        bytes
    }

    #[test]
    fn encode_gif_should_write_gif89a_with_frame_dimensions() {
        let jpeg = tiny_jpeg();
        let frames = vec![
            BufferedFrame { jpeg: jpeg.clone(), ts_ms: 0 },
            BufferedFrame { jpeg, ts_ms: 100 },
        ];
        let output = std::env::temp_dir().join(format!(
            "pai-gif-test-{}-{}.gif",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("系统时间早于 UNIX 纪元")
                .as_millis()
        ));
        let written = encode_gif(&frames, 4, 2, 10, &output).expect("编码应成功");
        let bytes = std::fs::read(&output).expect("产物应能读回");
        let _ = std::fs::remove_file(&output);
        assert_eq!(written as usize, bytes.len());
        assert!(bytes.len() > 6, "GIF 不能只有文件头");
        assert_eq!(&bytes[0..6], b"GIF89a", "魔数应是 GIF89a");
        assert_eq!(
            u16::from_le_bytes([bytes[6], bytes[7]]),
            4,
            "逻辑屏宽应为 4"
        );
        assert_eq!(
            u16::from_le_bytes([bytes[8], bytes[9]]),
            2,
            "逻辑屏高应为 2"
        );
        assert!(
            encode_gif(&[], 4, 2, 10, &output).is_err(),
            "空帧必须报错而不是产出空文件"
        );
    }
}
