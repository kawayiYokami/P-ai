/**
 * 内置浏览器「看」的能力：后端数据形状、把形状压成一行文本、以及抽屉渲染要用的纯判定。
 *
 * 抽屉已经按结构渲染（一行一条、按级别与状态码着色），所以这里不再只是「压成纯文本」：
 * 它还提供「这一行该算什么语义」（级别/状态码 → 色调）、链接中段怎么省略、
 * 一行该显示什么全文（同时用于 `title` 与复制兜底）。依旧不发命令、不碰 DOM——
 * 色只是语义名，映射成 daisyUI 类名是组件的事。
 *
 * 文本格式化仍然保留：拿不到结构、或用户要整段复制时，它是一条可读的兜底路径。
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

/**
 * 抽屉行的语义色调。这里只说「这一行什么意思」，具体类名由组件映射——
 * 纯函数层不认识 daisyUI，也就不必为换主题跟着改。
 */
export type BrowserToolTone = "error" | "warning" | "info" | "success" | "";

/** 控制台级别筛选项：只筛已经拉到的条目，不改命令参数。 */
export const BROWSER_CONSOLE_LEVELS = Object.freeze([
  "all",
  "error",
  "warn",
  "info",
  "debug",
] as const);

export type BrowserConsoleLevelFilter = (typeof BROWSER_CONSOLE_LEVELS)[number];

/**
 * 控制台级别 → 色调：error 红、warn 黄、debug 蓝、其余（含 info）默认色。
 * `warning` / `verbose` 这类别名一并认，后端换词不至于整列掉色。
 */
export function consoleLevelTone(level: unknown): BrowserToolTone {
  switch (String(level ?? "").trim().toLowerCase()) {
    case "error":
    case "fatal":
      return "error";
    case "warn":
    case "warning":
      return "warning";
    case "debug":
    case "verbose":
      return "info";
    default:
      return "";
  }
}

/** 状态码文本：没有状态码就是 `pending`（与整段文本兜底同一口径，不印假数字）。 */
export function networkStatusText(status: unknown): string {
  const value = Number(status);
  return Number.isFinite(value) && value > 0 ? String(value) : "pending";
}

/** 状态码 → 色调：2xx 绿、3xx 蓝、4xx 黄、5xx 红；pending 与未知留空（组件按灰处理）。 */
export function networkStatusTone(status: unknown): BrowserToolTone {
  const value = Number(status);
  if (!Number.isFinite(value) || value <= 0) return "";
  if (value >= 500) return "error";
  if (value >= 400) return "warning";
  if (value >= 300) return "info";
  if (value >= 200) return "success";
  return "";
}

/** 链接尾部保留的字符数：文件名与查询参数通常就在这一段，省略中段时不能把它切掉。 */
export const URL_TAIL_CHARS = 16;

/**
 * 把链接拆成「可伸缩的头部」与「固定的尾部」，渲染时头部落省略、尾部始终可见。
 *
 * 只用 CSS 的单行省略做不到中段省略：它只会砍尾巴，而 URL 里最想看的往往正好在尾巴上
 * （文件名、查询参数的值）。拆成两段后，中间被省略的部分由头部那一段承担。
 */
export function splitUrlForDisplay(url: unknown): { head: string; tail: string } {
  const value = String(url ?? "").trim();
  if (value.length <= URL_TAIL_CHARS * 2) return { head: value, tail: "" };
  return { head: value.slice(0, value.length - URL_TAIL_CHARS), tail: value.slice(-URL_TAIL_CHARS) };
}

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
 * 一个 a11y 节点压成一行：`uid  role  "name"`，有值时补 `= value`。
 *
 * 不画树形缩进：抽屉很窄，缩进一多正文就被挤没；层级关系靠 `uid` 前缀本来就看得出来。
 * 抽屉的行也用这一行当 `title`：一行上省掉的正好就是这里有的，两处不能各写一份。
 */
export function snapshotRowText(node: BrowserSnapshotNode): string {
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
}

/** a11y 树 → 每行一个节点，行内容见 `snapshotRowText`。 */
export function formatSnapshotText(nodes: BrowserSnapshotNode[] | null | undefined): string {
  if (!Array.isArray(nodes) || nodes.length === 0) return "";
  return nodes.map(snapshotRowText).join("\n");
}

/** 一条控制台日志压成一行 `[LEVEL] HH:MM:SS text`；级别缺省时不画空方括号。 */
export function consoleRowText(entry: BrowserConsoleEntry): string {
  if (!entry || typeof entry !== "object") return fallbackText(entry);
  const level = String(entry.level ?? "").trim();
  const time = formatConsoleTime(entry.ts);
  const text = String(entry.text ?? "").replace(/\s+$/, "");
  return [level ? `[${level.toUpperCase()}]` : "", time, text].filter(Boolean).join(" ");
}

/** 控制台日志 → 每行一条，行内容见 `consoleRowText`。 */
export function formatConsoleText(entries: BrowserConsoleEntry[] | null | undefined): string {
  if (!Array.isArray(entries) || entries.length === 0) return "";
  return entries.map(consoleRowText).join("\n");
}

/** 一条请求压成一行 `status METHOD #id url`；没有状态码时写 `pending`，别留一个空格让人猜。 */
export function networkRowText(entry: BrowserNetworkEntry): string {
  if (!entry || typeof entry !== "object") return fallbackText(entry);
  const statusText = networkStatusText(entry.status);
  const method = String(entry.method ?? "").trim().toUpperCase();
  const url = String(entry.url ?? "").trim();
  const id = String(entry.requestId ?? "").trim();
  return [statusText, method, id ? `#${id}` : "", url].filter(Boolean).join(" ");
}

/** 网络列表 → 每行一条请求，行内容见 `networkRowText`。 */
export function formatNetworkText(entries: BrowserNetworkEntry[] | null | undefined): string {
  if (!Array.isArray(entries) || entries.length === 0) return "";
  return entries.map(networkRowText).join("\n");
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
  const raw = error instanceof Error ? error.message : error;
  if (typeof raw === "string" && raw.startsWith("{")) {
    try { error = JSON.parse(raw); } catch { return ""; }
  }
  if (!error || typeof error !== "object") return "";
  const kind = (error as { kind?: unknown }).kind;
  return typeof kind === "string" ? kind.trim() : "";
}
