use serde::{Deserialize, Serialize};

/// `theme.json` 的磁盘形状：三个字段都可缺，缺了用目录名 / 空描述兜底。
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ThemeManifest {
    #[serde(default)]
    pub(crate) id: Option<String>,
    #[serde(default)]
    pub(crate) name: Option<String>,
    #[serde(default)]
    pub(crate) description: Option<String>,
}

/// 前端消费的自定义主题载荷：一次回包同时带回元信息与整份 CSS。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ThemeCustomPayload {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) css: String,
}
