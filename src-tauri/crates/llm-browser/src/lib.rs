//! PAI 内置浏览器：独立 Chromium 进程，只经 `--remote-debugging-pipe` 通信。
//!
//! 模块顺序：发现 → 拉起 → 管道传输 → 页面会话 → 截图推流 → 生命周期管理；
//! 不开放任何调试端口，也不向上层暴露裸 CDP 通道。

mod cpu_profile;
mod discovery;
mod engine;
mod error;
mod launch;
mod interact;
pub mod manager;
mod observe;
mod page;
mod record;
mod registry;
mod state;
mod stream;
mod transport;

pub use cpu_profile::{
    clamp_top_n, summarize_cpu_profile, ProfileHotspot, ProfileSummary, SampleSource,
    DEFAULT_TOP_N, INIT_SCRIPT_REMOVE_METHOD, MAX_TOP_N, PROFILE_PARSE_METHOD,
    PROFILE_START_METHOD, PROFILE_STOP_METHOD,
};
pub use discovery::{discover, Discovery};
pub use error::BrowserError;
pub use launch::{EngineProcess, LaunchOptions};
pub use manager::BrowserManager;
pub use registry::{
    init, registry, shutdown_all, BrowserRegistry, BrowserRegistryError, EnsureRunningError,
    BrowserStateEvent, InstanceClosedHook, InstanceClosedNotice, InstanceClosedReason,
    SHARED_PROFILE_DIR_NAME,
};
pub use interact::{
    CheckResult, ClickResult, DialogResult, DragResult, FillResult, HoverResult, KeyResult,
    TargetInfo, TypeSequentialResult, UploadResult, WaitResult,
};
pub use observe::{
    ConsoleEntry, DialogInfo, InspectResult, NetworkEntry, NetworkResponseBody, ScreenshotData,
    SnapshotFull, SnapshotNode,
};
pub use page::{
    CursorPoint, DocumentStamp, ElementRect, HoverElement, NavResult, PageSession, PickedElement,
    PickedElementDetails, ScrollOffset, ScrollResult, ViewportGeometry, ViewportScale,
};
pub use record::{GifResult, RecordingStarted, DEFAULT_FPS, MAX_DURATION_MS};
pub use state::{BrowserStateSnapshot, StateSink, StateViewport};
pub use stream::{
    ColorScheme, DeviceProfile, ScreenshotFrame, StreamGeneration, StreamMode, StreamViewport,
    SCREENCAST_THROTTLE,
};
pub use transport::{CdpConnection, CdpEvent, REQUEST_TIMEOUT};
