// ==================== QQ 官方机器人：常量与凭证模型 ====================

/// QQ 开放平台正式环境 OpenAPI 基地址。
const QQ_OFFICIAL_API_BASE_URL: &str = "https://api.sgroup.qq.com";
/// QQ 开放平台沙箱环境 OpenAPI 基地址。
const QQ_OFFICIAL_SANDBOX_API_BASE_URL: &str = "https://sandbox.api.sgroup.qq.com";
/// 调用凭证接口（正式环境与沙箱环境共用）。
const QQ_OFFICIAL_TOKEN_URL: &str = "https://bots.qq.com/app/getAppAccessToken";

/// 单聊 + 群聊事件意图 GROUP_AND_C2C_EVENT (1 << 25)。
const QQ_OFFICIAL_INTENT_GROUP_AND_C2C: i64 = 1 << 25;
/// 频道 @ 消息意图（公域）：PUBLIC_GUILD_MESSAGES (1 << 30)，含 AT_MESSAGE_CREATE。
const QQ_OFFICIAL_INTENT_PUBLIC_GUILD_MESSAGES: i64 = 1 << 30;
/// 网关因「订阅了无权限意图」关闭连接时的关闭码（4014 Disallowed intents）。
const QQ_OFFICIAL_CLOSE_CODE_DISALLOWED_INTENT: u16 = 4014;

/// 调用凭证提前刷新余量（秒）。
const QQ_OFFICIAL_TOKEN_REFRESH_AHEAD_SECS: i64 = 60;
/// 调用凭证兜底有效期（官方默认 7200 秒）。
const QQ_OFFICIAL_DEFAULT_TOKEN_TTL_SECS: i64 = 7200;
/// 默认 HTTP 超时（毫秒）。
const QQ_OFFICIAL_DEFAULT_HTTP_TIMEOUT_MS: u64 = 15_000;
/// 重连退避下限与上限（秒）。
const QQ_OFFICIAL_RECONNECT_MIN_SECS: u64 = 2;
const QQ_OFFICIAL_RECONNECT_MAX_SECS: u64 = 60;

/// 网关操作码。
const QQ_OFFICIAL_OP_DISPATCH: i64 = 0;
const QQ_OFFICIAL_OP_HEARTBEAT: i64 = 1;
const QQ_OFFICIAL_OP_IDENTIFY: i64 = 2;
const QQ_OFFICIAL_OP_RESUME: i64 = 6;
const QQ_OFFICIAL_OP_RECONNECT: i64 = 7;
const QQ_OFFICIAL_OP_INVALID_SESSION: i64 = 9;
const QQ_OFFICIAL_OP_HELLO: i64 = 10;
const QQ_OFFICIAL_OP_HEARTBEAT_ACK: i64 = 11;

/// 网关事件名。
const QQ_OFFICIAL_EVENT_READY: &str = "READY";
const QQ_OFFICIAL_EVENT_C2C_MESSAGE_CREATE: &str = "C2C_MESSAGE_CREATE";
const QQ_OFFICIAL_EVENT_GROUP_AT_MESSAGE_CREATE: &str = "GROUP_AT_MESSAGE_CREATE";
const QQ_OFFICIAL_EVENT_GROUP_MESSAGE_CREATE: &str = "GROUP_MESSAGE_CREATE";
/// 频道 @ 机器人消息事件（频道消息意图下下发）。
const QQ_OFFICIAL_EVENT_AT_MESSAGE_CREATE: &str = "AT_MESSAGE_CREATE";

/// 入站消息类型（官方事件字段 `message_type`）。
const QQ_OFFICIAL_MESSAGE_TYPE_PLAIN: i64 = 0;
const QQ_OFFICIAL_MESSAGE_TYPE_QUOTE: i64 = 103;

/// 出站消息类型。
const QQ_OFFICIAL_MSG_TYPE_TEXT: i64 = 0;
const QQ_OFFICIAL_MSG_TYPE_INPUT_NOTIFY: i64 = 6;
const QQ_OFFICIAL_MSG_TYPE_MEDIA: i64 = 7;

/// 「输入中」状态持续时长（秒），官方上限 60 秒。
const QQ_OFFICIAL_INPUT_NOTIFY_SECONDS: i64 = 60;

/// 被动回复窗口与次数上限（官方口径：单聊 60 分钟 / 4 次，群聊 5 分钟 / 5 次）。
const QQ_OFFICIAL_C2C_PASSIVE_WINDOW_SECS: i64 = 60 * 60;
const QQ_OFFICIAL_C2C_PASSIVE_MAX_REPLIES: u32 = 4;
const QQ_OFFICIAL_GROUP_PASSIVE_WINDOW_SECS: i64 = 5 * 60;
const QQ_OFFICIAL_GROUP_PASSIVE_MAX_REPLIES: u32 = 5;
/// 频道子频道被动回复窗口与次数上限（官方口径：5 分钟）。
const QQ_OFFICIAL_CHANNEL_PASSIVE_WINDOW_SECS: i64 = 5 * 60;
const QQ_OFFICIAL_CHANNEL_PASSIVE_MAX_REPLIES: u32 = 5;

/// 频道消息意图的订阅档位：私域论坛 → 公域 → 只保留群聊与单聊。
///
/// 机器人没有对应频道权限时，QQ 网关会拒绝整条连接（op=9 INVALID_SESSION 或 close 4014），
/// 连群聊与单聊也一起断掉；按档位逐级降级可以保证群私聊不受影响。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QqOfficialChannelIntentPlan {
    Forum,
    Public,
    Disabled,
}

impl QqOfficialChannelIntentPlan {
    /// 该档位下 Identify 要携带的 intents 位掩码。
    fn intents(self) -> i64 {
        let base = QQ_OFFICIAL_INTENT_GROUP_AND_C2C;
        match self {
            Self::Forum => Self::Public.intents() | (1 << 28),
            Self::Public => base | QQ_OFFICIAL_INTENT_PUBLIC_GUILD_MESSAGES,
            Self::Disabled => base,
        }
    }

    /// 该档位是否真实订阅了频道消息意图（PUBLIC_GUILD_MESSAGES）。
    fn guild_subscribed(self) -> bool {
        matches!(self, Self::Forum | Self::Public)
    }

    /// 鉴权被拒后降一档；已经只保留群私聊意图时返回 None。
    fn fallback(self) -> Option<Self> {
        match self {
            Self::Forum => Some(Self::Public),
            Self::Public => Some(Self::Disabled),
            Self::Disabled => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Forum => "私域论坛与频道点名",
            Self::Public => "公域频道(PUBLIC_GUILD_MESSAGES)",
            Self::Disabled => "仅群聊与单聊",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QqOfficialCredentials {
    #[serde(default)]
    app_id: String,
    #[serde(default)]
    app_secret: String,
    #[serde(default)]
    sandbox: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_timeout_ms: Option<u64>,
}

impl QqOfficialCredentials {
    fn from_value(value: &Value) -> Self {
        serde_json::from_value(value.clone()).unwrap_or_default()
    }

    fn normalized_app_id(&self) -> String {
        self.app_id.trim().to_string()
    }

    fn normalized_app_secret(&self) -> String {
        self.app_secret.trim().to_string()
    }

    fn normalized_api_timeout_ms(&self) -> u64 {
        self.api_timeout_ms
            .filter(|value| *value > 0)
            .unwrap_or(QQ_OFFICIAL_DEFAULT_HTTP_TIMEOUT_MS)
    }

    fn api_base_url(&self) -> &'static str {
        if self.sandbox {
            QQ_OFFICIAL_SANDBOX_API_BASE_URL
        } else {
            QQ_OFFICIAL_API_BASE_URL
        }
    }
}

/// 兼容数字与字符串两种 JSON 形态的整数解析（官方对 `expires_in` 存在字符串返回）。
fn qq_official_json_i64(value: &Value) -> Option<i64> {
    if let Some(number) = value.as_i64() {
        return Some(number);
    }
    value
        .as_str()
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .and_then(|raw| raw.parse::<i64>().ok())
}

/// QQ 官方机器人场景实际能力状态（供界面显示）。
///
/// 各字段均来自实际连接观察，不做静态假设：
/// - `guild_subscribed`：本次连接 Identify 实际订阅了频道消息意图且已鉴权完成；
/// - `group_full_messages`：本次连接实际收到过 `GROUP_MESSAGE_CREATE` 普通群消息事件。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QqOfficialSceneStatus {
    pub(crate) guild_subscribed: bool,
    pub(crate) forum_subscribed: bool,
    pub(crate) group_full_messages: bool,
}

/// QQ 官方设置页命令的结构化错误：按调用方动作分类，判据由 `kind` 与字段携带。
///
/// 命令层返回该枚举；Web/VS Code 桥使用的 `*_inner` 仍按既有桥约定返回 `String`，
/// 只通过 [`QqOfficialCommandError::message`] 取展示文案，不从文案反推分类。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum QqOfficialCommandError {
    /// 入参或联系人/渠道类型不符合要求；修正参数后可重试。
    InvalidInput { detail: String },
    /// 联系人、渠道或频道绑定不存在。
    NotFound { detail: String },
    /// 本机配置或凭证不可用；需要用户先补全或修复配置再重试。
    Unavailable { detail: String },
    /// 远端接口失败；`status` 为 HTTP 状态码（取不到响应状态时为 `None`），可重试。
    Remote {
        status: Option<u16>,
        detail: String,
    },
    /// 远端请求超过显式时限；可按同一参数重试。
    Timeout { timeout_ms: u64, detail: String },
    /// 进程内缺陷或后台任务异常；调用方不应重试。
    Internal { detail: String },
}

impl QqOfficialCommandError {
    /// 面向用户/旧桥边界的单一文案，与分类字段同源。
    pub(crate) fn message(&self) -> String {
        match self {
            Self::InvalidInput { detail }
            | Self::NotFound { detail }
            | Self::Unavailable { detail }
            | Self::Remote { detail, .. }
            | Self::Timeout { detail, .. }
            | Self::Internal { detail } => detail.clone(),
        }
    }
}

/// 仅用于 `offload_blocking_with_error` 的线程层兜底（如 `JoinError` 文案）：
/// 无法归类的字符串按内部缺陷处理；业务分支必须直接写明确分类，不靠文案反推。
impl From<String> for QqOfficialCommandError {
    fn from(detail: String) -> Self {
        Self::Internal { detail }
    }
}
