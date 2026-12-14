//! 浏览器生命周期快照：状态事件与只读查询共用同一份形状。
//!
//! `version` 是唯一排序键，进程内单调递增；查询不升版本。前端按
//! `version <= localVersion` 丢弃乱序快照，「先监听、再查询、随后只跟事件」。

use std::sync::Arc;

use serde::Serialize;

use crate::stream::{ColorScheme, DeviceProfile};

/// 当前生效的视口（CSS 布局尺寸）与页面设置。
///
/// 帧像素尺寸 = `width/height × dpr`；帧自身仍带真实像素宽高。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateViewport {
    pub width: u32,
    pub height: u32,
    pub device: DeviceProfile,
    pub color_scheme: ColorScheme,
}

impl StateViewport {
    pub(crate) fn of(device: DeviceProfile, color_scheme: ColorScheme) -> Self {
        let (width, height) = device.viewport();
        Self {
            width,
            height,
            device,
            color_scheme,
        }
    }
}

/// 目前 dpr 恒为 1；dpr 2 议题落地时只改取值，不改快照形状。
pub(crate) const CURRENT_DPR: f64 = 1.0;

/// 生命周期快照。`reason` 只给人看，前端按 `status` 分支，不解析文案。
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BrowserStateSnapshot {
    Stopped {
        version: u64,
    },
    Starting {
        version: u64,
    },
    Running {
        version: u64,
        session_id: String,
        epoch: u64,
        url: String,
        title: String,
        viewport: StateViewport,
        dpr: f64,
        stream_active: bool,
        /// 磁贴缩略图（`data:image/jpeg;base64,...`，400px 正方形）。导航落定后
        /// 由后端延迟生成；首张生成前、进程停止/回收后为 `None`，前端显示纯文字形态。
        thumbnail: Option<String>,
        /// 全幅缩略图（`data:image/jpeg;base64,...`，未裁剪、保持宽高比，宽 ≤ 640）。
        /// 与 `thumbnail` 同一张截图、同一次生成；Web/VS Code 宿主不串流，浏览器面板
        /// 直接显示这张当静态画面。为空的条件与 `thumbnail` 相同。
        full_thumbnail: Option<String>,
    },
    Failed {
        version: u64,
        reason: String,
    },
}

/// 宿主注入的状态回调，由注册表附加会话标识后定向投递。
pub type StateSink = Arc<dyn Fn(BrowserStateSnapshot) + Send + Sync>;
