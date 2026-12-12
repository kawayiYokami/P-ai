/**
 * 内置浏览器「看」的能力：把后端返回的结构压成纯文本。
 *
 * 这一层只做格式化，不发命令、不碰 DOM：抽屉里展示的是给人扫一眼的文本，
 * 目的排序是「能不能快速判断页面上有什么」而不是「好不好看」。
 *
 * 字段名按后端现役契约写；遇到契约里没写死的形状（网络列表尤其），
 * 走 `fallbackText` 兜底成一行紧凑 JSON，而不是抛错或显示 `[object Object]`。
 */

/** `browser_snapshot()` 的节点。`uid` 是后端给的句柄，模型后续用它点同一个元素。 */
export type BrowserSnapshotNode = {
  uid: string;
  role?: string;
  name?: string;
  value?: string;
  /** 复选/单选的勾选态；后端缺省时不带这个字段。 */
  checked?: boolean | null;
};

/** `browser_console_logs()` 的条目。`ts` 可能是毫秒时间戳，也可能是已格式化的字符串。 */
export type BrowserConsoleEntry = {
  level?: string;
  text?: string;
  ts?: number | string;
};

/** `browser_network()` 的条目；字段名后端还没定稿，只保证 `url` 有用。 */
export type BrowserNetworkEntry = {
  requestId?: string;
  method?: string;
  url?: string;
  status?: number;
  type?: string;
};

/** 抽屉里一段文本的上限：再长也只是给人翻，超出部分截断并明说。 */
export const BROWSER_TOOL_TEXT_LIMIT = 20000;
/** 控制台一次拉多少行。够看清最近发生了什么，又不至于把一次请求撑很大。 */
export const BROWSER_CONSOLE_LINES = 200;

export function truncateToolText(text: string, limit: number = BROWSER_TOOL_TEXT_LIMIT): string {
  const value = String(text ?? "");
  if (value.length <= limit) return value;
  return `${value.slice(0, limit)}\n…（已截断，共 ${value.length} 字）`;
}

function fallbackText(value: unknown): string {
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}

/** 时间戳 → `HH:MM:SS`。认不出就原样返回，不要在这里造一个假时间。 */
export function formatConsoleTime(ts: number | string | undefined): string {
  if (ts === undefined || ts === null || ts === "") return "";
  if (typeof ts === "string" && !/^\d+$/.test(ts)) return ts;
  const millis = Number(ts);
  // 0 与负数不是「1970 年」，是后端没填：留空比印一个假时间有用。
  if (!Number.isFinite(millis) || millis <= 0) return typeof ts === "string" ? ts : "";
  const date = new Date(millis < 1e12 ? millis * 1000 : millis);
  if (Number.isNaN(date.getTime())) return String(ts);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

/**
 * a11y 树 → 每行一个节点：`uid  role  "name"`，有值时补 `= value`。
 *
 * 不画树形缩进：抽屉很窄，缩进一多正文就被挤没；层级关系靠 `uid` 前缀本来就看得出来。
 */
export function formatSnapshotText(nodes: BrowserSnapshotNode[] | null | undefined): string {
  if (!Array.isArray(nodes) || nodes.length === 0) return "";
  return nodes.map((node) => {
    if (!node || typeof node !== "object") return fallbackText(node);
    const uid = String(node.uid ?? "").trim() || "-";
    const role = String(node.role ?? "").trim();
    const name = String(node.name ?? "").replace(/\s+/g, " ").trim();
    const value = String(node.value ?? "").replace(/\s+/g, " ").trim();
    const head = [uid, role].filter(Boolean).join("  ");
    const label = name ? `"${name}"` : "";
    const tail = value ? `= ${value}` : "";
    const checkedTail = node.checked === true ? "checked" : "";
    return [head, label, tail, checkedTail].filter(Boolean).join("  ");
  }).join("\n");
}

/** 控制台日志 → 每行 `[LEVEL] HH:MM:SS text`；级别缺省时不画空方括号。 */
export function formatConsoleText(entries: BrowserConsoleEntry[] | null | undefined): string {
  if (!Array.isArray(entries) || entries.length === 0) return "";
  return entries.map((entry) => {
    if (!entry || typeof entry !== "object") return fallbackText(entry);
    const level = String(entry.level ?? "").trim();
    const time = formatConsoleTime(entry.ts);
    const text = String(entry.text ?? "").replace(/\s+$/, "");
    return [level ? `[${level.toUpperCase()}]` : "", time, text].filter(Boolean).join(" ");
  }).join("\n");
}

/** 网络列表 → 每行 `status METHOD url`；没有状态码时写 `pending`，别留一个空格让人猜。 */
export function formatNetworkText(entries: BrowserNetworkEntry[] | null | undefined): string {
  if (!Array.isArray(entries) || entries.length === 0) return "";
  return entries.map((entry) => {
    if (!entry || typeof entry !== "object") return fallbackText(entry);
    const status = Number(entry.status);
    const statusText = Number.isFinite(status) && status > 0 ? String(status) : "pending";
    const method = String(entry.method ?? "").trim().toUpperCase();
    const url = String(entry.url ?? "").trim();
    const id = String(entry.requestId ?? "").trim();
    return [statusText, method, id ? `#${id}` : "", url].filter(Boolean).join(" ");
  }).join("\n");
}

/**
 * `browser_eval` 的返回值 → 文本。
 *
 * 字符串原样给（用户求值的多半就是 `document.title` 这种），
 * 其余走两空格缩进的 JSON；JSON 也串不起来时才退回 `String(value)`。
 */
export function formatEvalText(value: unknown): string {
  if (value === undefined) return "";
  if (value === null) return "null";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return String(value);
  }
}


/**
 * 后端命令的失败原因 → 一行给人看的文本。
 *
 * 后端错误是结构化枚举（`{ kind, ... }`），经 IPC 拒绝回来是个对象：
 * 直接 `String(error)` 会得到难读的 `[object Object]`。这里优先取 `message`，
 * 没有就把结构化对象压成紧凑 JSON，至少能看出是哪一种失败。
 */
export function browserCommandErrorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error && typeof error === "object") {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string" && message.trim()) return message;
    try {
      return JSON.stringify(error);
    } catch {
      return String(error);
    }
  }
  return error === null || error === undefined ? "" : String(error);
}

/**
 * 后端结构化错误的 `kind`。判据由字段携带，不解析文案：
 * 例如 `notRunning` 表示「没有存活实例」，是正常空态信号，不该弹成故障。
 */
export function browserCommandErrorKind(error: unknown): string {
  if (!error || typeof error !== "object") return "";
  const kind = (error as { kind?: unknown }).kind;
  return typeof kind === "string" ? kind.trim() : "";
}
