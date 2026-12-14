/**
 * 内置浏览器的生命周期快照：会话订阅的 `browser.state` 事件与 `browser_get_state()`
 * 查询共用同一份形状，这里只做两件事——把未知输入读成快照、按版本号归并成本地视图。
 *
 * 版本号是唯一排序键：事件与查询结果可能乱序到达（先 listen 再查询，查询的响应
 * 可能比一条更新的广播晚到），所以 `version <= 本地版本` 一律丢弃，不做任何
 * 「状态看起来更新就采纳」的启发式判断。
 *
 * 纯函数，不碰 IPC 与 DOM：面板的渲染分支全部从 `BrowserStateView` 派生。
 */

export type BrowserLifecycleStatus = "stopped" | "starting" | "running" | "failed";

/** 快照里的视口：CSS 布局尺寸 + 档位 + 明暗。帧像素尺寸 = 宽高 × dpr。 */
export type BrowserStateViewport = {
  width: number;
  height: number;
  device: string;
  colorScheme: string;
};

export type BrowserStateSnapshot =
  | { status: "stopped"; version: number }
  | { status: "starting"; version: number }
  | {
    status: "running";
    version: number;
    sessionId: string;
    epoch: number;
    url: string;
    title: string;
    viewport: BrowserStateViewport;
    dpr: number;
    streamActive: boolean;
    /** 后端裁好缩到 400×400 的页面缩略图 data URL；后端没抓到时是 null，前端据此走纯文字形态。 */
    thumbnail: string | null;
    /** 未裁剪、保持宽高比的全幅缩略图 data URL（与 `thumbnail` 同一次生成）；没有时是 null。 */
    fullThumbnail: string | null;
  }
  | { status: "failed"; version: number; reason: string };

/** 本地视图：渲染需要的字段压平，`version` 留着当排序键。 */
export type BrowserStateView = {
  version: number;
  status: BrowserLifecycleStatus;
  sessionId: string;
  epoch: number;
  url: string;
  title: string;
  viewport: BrowserStateViewport | null;
  streamActive: boolean;
  /** `failed` 时后端给的人话原因；其余状态是空串。 */
  reason: string;
  /** 页面缩略图 data URL（后端已裁剪缩放）；没有时是空串，渲染方不许拿空串当图片地址。 */
  thumbnail: string;
  /** 全幅缩略图 data URL（完整未裁剪）；Web/VS Code 面板拿它当静态画面，没有时是空串。 */
  fullThumbnail: string;
};

export const EMPTY_BROWSER_STATE: BrowserStateView = Object.freeze({
  version: 0,
  status: "stopped",
  sessionId: "",
  epoch: 0,
  url: "",
  title: "",
  viewport: null,
  streamActive: false,
  reason: "",
  thumbnail: "",
  fullThumbnail: "",
});

/** 订阅去重键：`(sessionId, epoch)`，只用在同一世代内限制重试次数。 */
export function browserStreamKey(view: BrowserStateView): string {
  if (view.status !== "running" || !view.sessionId) return "";
  return `${view.sessionId}:${view.epoch}`;
}

/** 缩略图字段只认 `data:image/` 前缀；null、空串、任意字符串一律按「没有」处理，免得渲染出破图。 */
function readImageDataUrl(value: unknown): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  return text.startsWith("data:image/") ? text : null;
}

function readViewport(raw: unknown): BrowserStateViewport | null {
  if (!raw || typeof raw !== "object") return null;
  const source = raw as { width?: unknown; height?: unknown; device?: unknown; colorScheme?: unknown };
  const width = Number(source.width);
  const height = Number(source.height);
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return null;
  return {
    width,
    height,
    device: String(source.device ?? ""),
    colorScheme: String(source.colorScheme ?? ""),
  };
}

/**
 * 未知输入 → 快照。读不出来（缺版本号、状态不认识、running 缺 sessionId）返回 `null`，
 * 由调用方当「这条不算」处理——宁可不更新，也不要拿半条数据把界面带到错的分支。
 */
export function readBrowserStateSnapshot(raw: unknown): BrowserStateSnapshot | null {
  if (!raw || typeof raw !== "object") return null;
  const source = raw as Record<string, unknown>;
  const version = Number(source.version);
  if (!Number.isFinite(version) || version < 0) return null;
  const status = String(source.status ?? "");
  if (status === "stopped" || status === "starting") return { status, version };
  if (status === "failed") {
    return { status, version, reason: String(source.reason ?? "").trim() };
  }
  if (status === "running") {
    const sessionId = String(source.sessionId ?? "").trim();
    const viewport = readViewport(source.viewport);
    if (!sessionId || !viewport) return null;
    const epoch = Number(source.epoch);
    const dpr = Number(source.dpr);
    return {
      status,
      version,
      sessionId,
      epoch: Number.isFinite(epoch) ? epoch : 0,
      url: String(source.url ?? "").trim(),
      title: String(source.title ?? "").trim(),
      viewport,
      dpr: Number.isFinite(dpr) && dpr > 0 ? dpr : 1,
      streamActive: source.streamActive === true,
      // 只认 data:image/ 前缀：后端字段是 Option<String>，null 与空串都按「没有缩略图」；
      // 前缀不对的当没有处理，免得拿一段任意字符串当 img 地址显示出破图。
      thumbnail: readImageDataUrl(source.thumbnail),
      fullThumbnail: readImageDataUrl(source.fullThumbnail),
    };
  }
  return null;
}

/**
 * 归并：版本号不大于本地的一律返回原对象（同一个引用，调用方用 `===` 就能判断「没变」）。
 * 接受时返回新的视图对象，不做原地修改。
 */
export function reduceBrowserState(local: BrowserStateView, raw: unknown): BrowserStateView {
  const snapshot = readBrowserStateSnapshot(raw);
  if (!snapshot) return local;
  if (snapshot.version <= local.version) return local;
  if (snapshot.status === "running") {
    return {
      version: snapshot.version,
      status: "running",
      sessionId: snapshot.sessionId,
      epoch: snapshot.epoch,
      url: snapshot.url,
      title: snapshot.title,
      viewport: snapshot.viewport,
      streamActive: snapshot.streamActive,
      reason: "",
      thumbnail: snapshot.thumbnail ?? "",
      fullThumbnail: snapshot.fullThumbnail ?? "",
    };
  }
  if (snapshot.status === "failed") {
    return {
      version: snapshot.version,
      status: "failed",
      sessionId: "",
      epoch: 0,
      url: "",
      title: "",
      viewport: null,
      streamActive: false,
      reason: snapshot.reason,
      thumbnail: "",
      fullThumbnail: "",
    };
  }
  return {
    version: snapshot.version,
    status: snapshot.status,
    sessionId: "",
    epoch: 0,
    url: "",
    title: "",
    viewport: null,
    streamActive: false,
    reason: "",
    thumbnail: "",
    fullThumbnail: "",
  };
}

/**
 * 该不该现在发一次订阅（`browser_stream_start` 的后端语义是「登记这个窗口要画面」）。
 *
 * 三条判据，顺序即优先级：
 * 1. 只有 `running` 且有 `sessionId` 才谈得上订阅；
 * 2. `sessionId` 换了就是换了一个实例，必须重新登记；
 * 3. 同一个 session 下，后端说流已经在推（`streamActive`）就不用再发；
 *    流没起时同一世代（`sessionId:epoch`）只试一次，避免失败后每拍都重发。
 */
export function shouldSubscribeBrowserStream(
  view: BrowserStateView,
  subscription: { sessionId: string; attemptedKey: string },
): boolean {
  if (view.status !== "running" || !view.sessionId) return false;
  if (view.sessionId !== subscription.sessionId) return true;
  if (view.streamActive) return false;
  return browserStreamKey(view) !== subscription.attemptedKey;
}

/**
 * 心跳回包说 `active=false`：这个窗口已经被后端从订阅集合里摘掉了（超过 120 秒没续），
 * 必须重新登记一次，否则画面会一直停着不动。实例不在时无从订阅，等状态事件。
 */
export function shouldResubscribeAfterHeartbeat(view: BrowserStateView, active: boolean): boolean {
  return !active && view.status === "running" && view.sessionId !== "";
}

/** 帧认领被拒的原因；只为日志与单测可读，界面不区分。 */
export type BrowserFrameRejectReason =
  | "unknown"
  | "notRunning"
  | "sessionMismatch"
  | "staleEpoch"
  | "staleSeq";

/**
 * 帧认领结果。`epochAdvanced` 为真表示这帧来自比本地更新的一代，
 * 画布尺寸要按这一帧同步（换档重开、`Lagged` 自愈都会前进世代）。
 */
export type BrowserFrameClaim =
  | { accept: false; reason: BrowserFrameRejectReason }
  | { accept: true; epoch: number; epochAdvanced: boolean };

export type BrowserFrameStamp = {
  sessionId?: unknown;
  epoch?: unknown;
  seq?: unknown;
};

/**
 * 判断一帧该不该认领。判据全部来自后端随帧下发的标识，不用本地记忆猜：
 *
 * - `sessionId` 与当前实例不一致 → 上一代实例的残帧，丢；
 * - `epoch < 当前世代` → 旧世代帧，丢；
 * - `epoch >= 当前世代` → 认领，且大于本地时把世代推进到帧上（帧可能比状态事件先到）；
 * - `seq` 全局单调（后端跨任务不归零），`seq <= 已收到` 视为重复，丢。
 */
export function claimBrowserFrame(input: {
  view: BrowserStateView;
  /** 本地已认领的最高世代，可能领先于快照。 */
  localEpoch: number;
  /** 本地已收到的最大帧号。 */
  lastSeq: number;
  frame: BrowserFrameStamp;
}): BrowserFrameClaim {
  const source = input.frame ?? {};
  const sessionId = String(source.sessionId ?? "").trim();
  const epoch = Number(source.epoch);
  if (!sessionId || !Number.isFinite(epoch) || epoch < 0) return { accept: false, reason: "unknown" };
  const view = input.view;
  if (view.status !== "running" || !view.sessionId) return { accept: false, reason: "notRunning" };
  if (sessionId !== view.sessionId) return { accept: false, reason: "sessionMismatch" };
  const currentEpoch = Math.max(view.epoch, input.localEpoch);
  if (epoch < currentEpoch) return { accept: false, reason: "staleEpoch" };
  const seq = Number(source.seq);
  if (!Number.isFinite(seq)) return { accept: false, reason: "unknown" };
  if (seq <= input.lastSeq) return { accept: false, reason: "staleSeq" };
  return { accept: true, epoch, epochAdvanced: epoch > currentEpoch };
}
