/**
 * 提示词预览的纯逻辑层：把 `prompt.preview` 回传的请求体解析成可渲染的视图模型。
 *
 * 只做解析与估算，不碰 DOM、不引入依赖。口径：
 * - token 按字符比例估，与词元账单同源（后端就是按字符比例把真实 prompt_tokens 拆成三类的）。
 * - 坏数据降级：单条消息结构异常只跳过它，不让整份预览失败。
 */

export type PreviewRole = "system" | "user" | "assistant" | "tool" | "other";

export type PreviewToolCall = {
  id: string;
  name: string;
  /** 原始 arguments 字符串，展示时按 JSON 缩进；解析失败就原样给出。 */
  argumentsJson: string;
};

export type PreviewAttachment = {
  /** 附件块的名字：XML 标签名或「时间」这类归一标签。 */
  label: string;
  text: string;
  chars: number;
};

export type PreviewMessage = {
  /** 在请求体里的原始下标，跳过坏数据后仍能对回原文。 */
  index: number;
  role: PreviewRole;
  /** 原始 role 原文（协议里有 `tool` / `function` / 各家变体）。 */
  rawRole: string;
  text: string;
  /** 附加块：默认折叠，不混进正文，也不参与 markdown 渲染顺序。 */
  attachments: PreviewAttachment[];
  reasoning: string;
  toolCalls: PreviewToolCall[];
  toolCallId: string;
  toolName: string;
  images: number;
  audios: number;
  userTimeText: string;
  chars: number;
};

export type PreviewTool = {
  name: string;
  description: string;
  paramCount: number;
  parametersJson: string;
};

export type ParsedRequestPreview = {
  messages: PreviewMessage[];
  tools: PreviewTool[];
  totalChars: number;
  skipped: number[];
};

const ROLE_ALIASES: Record<string, PreviewRole> = {
  system: "system",
  developer: "system",
  user: "user",
  assistant: "assistant",
  tool: "tool",
  function: "tool",
};

/** 只认同名 role，别名归到四档，认不出的落到 other（仍展示，只是不着色）。 */
export function normalizeRole(rawRole: unknown): PreviewRole {
  const key = String(rawRole ?? "").trim().toLowerCase();
  return ROLE_ALIASES[key] || "other";
}

function stringifyArguments(raw: unknown): string {
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    if (!trimmed) return "";
    try {
      return JSON.stringify(JSON.parse(trimmed), null, 2);
    } catch {
      return raw;
    }
  }
  if (raw === null || raw === undefined) return "";
  try {
    return JSON.stringify(raw, null, 2);
  } catch {
    return String(raw);
  }
}

type ContentParts = {
  text: string;
  /** 附加块：system-reminder、时间行、记忆注入这类不是用户原话的部分，单独折叠。 */
  attachments: PreviewAttachment[];
  images: number;
  audios: number;
};

/**
 * 附加块的判定：以 XML 标签开头的块（`<system-reminder>` / `<memory_context>` 等）
 * 与用户时间行。命中即折叠，不混进用户正文。
 */
function classifyTextBlock(raw: string): { attachment: string } | null {
  const text = raw.trim();
  if (!text) return null;
  const tag = /^<([a-zA-Z][\w.-]*)/.exec(text);
  if (tag) return { attachment: tag[1] };
  if (/^\[[^\]]{1,40}\]\s*\d{4}-\d{1,2}-\d{1,2}/.test(text)) return { attachment: "时间" };
  return null;
}

function pushTextBlock(
  target: { chunks: string[]; attachments: PreviewAttachment[] },
  raw: string,
) {
  if (!raw.trim()) return;
  const classified = classifyTextBlock(raw);
  if (classified) {
    target.attachments.push({
      label: classified.attachment,
      text: raw,
      chars: Array.from(raw).length,
    });
    return;
  }
  target.chunks.push(raw);
}

/**
 * content 的三种形状：字符串、null、多模态块数组。
 * 数组里认 text / input_text 取正文，图片音频只记数量，认不出的块保留类型名不丢内容。
 */
export function readContentParts(content: unknown): ContentParts {
  if (typeof content === "string") return { text: content, attachments: [], images: 0, audios: 0 };
  if (!Array.isArray(content)) return { text: "", attachments: [], images: 0, audios: 0 };
  const chunks: string[] = [];
  const attachments: PreviewAttachment[] = [];
  let images = 0;
  let audios = 0;
  for (const part of content) {
    if (typeof part === "string") {
      pushTextBlock({ chunks, attachments }, part);
      continue;
    }
    if (!part || typeof part !== "object") continue;
    const block = part as Record<string, unknown>;
    const type = String(block.type ?? "").toLowerCase();
    if (type === "text" || type === "input_text" || type === "output_text") {
      pushTextBlock({ chunks, attachments }, String(block.text ?? ""));
      continue;
    }
    if (type.includes("image")) {
      images += 1;
      continue;
    }
    if (type.includes("audio")) {
      audios += 1;
      continue;
    }
    if (type) {
      attachments.push({ label: type, text: `[${type}]`, chars: type.length + 2 });
    }
  }
  return { text: chunks.join("\n"), attachments, images, audios };
}

function readToolCalls(raw: unknown): PreviewToolCall[] {
  if (!Array.isArray(raw)) return [];
  const calls: PreviewToolCall[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const call = item as Record<string, unknown>;
    const fn = (call.function && typeof call.function === "object")
      ? call.function as Record<string, unknown>
      : null;
    const name = String(fn?.name ?? call.name ?? "").trim();
    const args = stringifyArguments(fn?.arguments ?? call.arguments);
    if (!name && !args) continue;
    calls.push({ id: String(call.id ?? "").trim(), name: name || "未知工具", argumentsJson: args });
  }
  return calls;
}

/** 单条消息归一化；返回 null 表示这条结构不可用，跳过它。 */
export function parsePreviewMessage(raw: unknown, index: number): PreviewMessage | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const message = raw as Record<string, unknown>;
  const rawRole = String(message.role ?? "").trim();
  if (!rawRole) return null;
  const content = readContentParts(message.content);
  const reasoningRaw = message.reasoning_content ?? message.reasoning ?? "";
  const reasoning = typeof reasoningRaw === "string" ? reasoningRaw : "";
  const toolCalls = readToolCalls(message.tool_calls ?? message.toolCalls);
  // 历史用户消息的附加块同样折叠：它们是注入的上下文，不是用户原话。
  const attachments = [...content.attachments];
  if (Array.isArray(message.extra_text_blocks)) {
    for (const block of message.extra_text_blocks) {
      pushTextBlock({ chunks: [], attachments }, String(block ?? ""));
    }
  }
  const text = content.text;
  // 字符数包含附加块与思考内容，保证逐条加起来对得上账单总量。
  const attachmentChars = attachments.reduce((sum, item) => sum + item.chars, 0);
  const messageChars = Array.from(`${text}${reasoning}`).length + attachmentChars;
  return {
    index,
    role: normalizeRole(rawRole),
    rawRole,
    text,
    attachments,
    reasoning,
    toolCalls,
    toolCallId: String(message.tool_call_id ?? message.toolCallId ?? "").trim(),
    toolName: String(message.name ?? "").trim(),
    images: content.images,
    audios: content.audios,
    userTimeText: String(message.user_time_text ?? message.userTimeText ?? "").trim(),
    chars: messageChars,
  };
}

/** 工具归一化：拿不到名字的直接丢，参数只留一份 pretty JSON。 */
export function parsePreviewTools(raw: unknown): PreviewTool[] {
  if (!Array.isArray(raw)) return [];
  const tools: PreviewTool[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const entry = item as Record<string, unknown>;
    const fn = (entry.function && typeof entry.function === "object")
      ? entry.function as Record<string, unknown>
      : entry;
    const name = String(fn.name ?? "").trim();
    if (!name) continue;
    const parameters = fn.parameters ?? fn.input_schema ?? null;
    const properties = (parameters && typeof parameters === "object")
      ? (parameters as Record<string, unknown>).properties
      : null;
    tools.push({
      name,
      description: String(fn.description ?? "").trim(),
      paramCount: properties && typeof properties === "object" ? Object.keys(properties).length : 0,
      parametersJson: parameters ? stringifyArguments(parameters) : "",
    });
  }
  return tools;
}

/**
 * 解析请求体预览。
 *
 * `raw` 既可以是消息数组，也可以是 `{ messages, tools }` 这种包了一层的结果；
 * 两种形状都吃，认不出就返回空列表而不是抛错。
 */
export function parseRequestPreview(raw: unknown): ParsedRequestPreview {
  let messageList: unknown = raw;
  let toolList: unknown = [];
  if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    const wrapper = raw as Record<string, unknown>;
    messageList = wrapper.messages ?? [];
    toolList = wrapper.tools ?? wrapper.tool_schema ?? [];
  }
  const source = Array.isArray(messageList) ? messageList : [];
  const messages: PreviewMessage[] = [];
  const skipped: number[] = [];
  source.forEach((item, index) => {
    const parsed = parsePreviewMessage(item, index);
    if (parsed) messages.push(parsed);
    else skipped.push(index);
  });
  const totalChars = messages.reduce((sum, message) => sum + message.chars, 0);
  return { messages, tools: parsePreviewTools(toolList), totalChars, skipped };
}

/** 非拉丁文字约 1 字 1 token，拉丁文字约 4 字符 1 token；没有实测系数时按 3 取中。 */
export const DEFAULT_TOKEN_CHARS_FACTOR = 3;

/**
 * 用整轮的「正文 token / 正文字符」反推换算系数，让每条的预估加起来能对上词元账单。
 * 拿不到可用数字就退回默认系数。
 */
export function resolveTokenFactor(totalChars: number, messageTokens: number | undefined): number {
  const chars = Number(totalChars) || 0;
  const tokens = Number(messageTokens) || 0;
  if (chars <= 0 || tokens <= 0) return DEFAULT_TOKEN_CHARS_FACTOR;
  const factor = chars / tokens;
  if (!Number.isFinite(factor) || factor < 0.5 || factor > 12) return DEFAULT_TOKEN_CHARS_FACTOR;
  return factor;
}

export function estimateTokens(chars: number, factor = DEFAULT_TOKEN_CHARS_FACTOR): number {
  const safeChars = Math.max(0, Number(chars) || 0);
  const safeFactor = Number(factor) > 0 ? Number(factor) : DEFAULT_TOKEN_CHARS_FACTOR;
  return Math.max(1, Math.round(safeChars / safeFactor));
}

/** 千位以上折成 K，与用量浮层的写法保持一致。 */
export function formatTokenCount(value: number | undefined): string {
  const tokens = Math.max(0, Math.round(Number(value) || 0));
  if (tokens >= 1000) {
    const k = tokens / 1000;
    return `${Number.isInteger(k) ? k.toFixed(0) : k.toFixed(1)}K`;
  }
  return String(tokens);
}

export type RoleTone = {
  /** 左侧色条与徽标同色，一律走主题变量，不写死颜色。 */
  accent: string;
  /** 徽标底：同色低透明度，避免四块纯色打架。 */
  chipBg: string;
  label: string;
};

const ROLE_TONES: Record<PreviewRole, RoleTone> = {
  system: { accent: "var(--color-primary)", chipBg: "color-mix(in srgb, var(--color-primary) 16%, transparent)", label: "系统" },
  user: { accent: "color-mix(in srgb, var(--color-base-content) 55%, transparent)", chipBg: "color-mix(in srgb, var(--color-base-content) 10%, transparent)", label: "用户" },
  assistant: { accent: "var(--color-accent)", chipBg: "color-mix(in srgb, var(--color-accent) 16%, transparent)", label: "助理" },
  tool: { accent: "var(--color-success)", chipBg: "color-mix(in srgb, var(--color-success) 16%, transparent)", label: "工具" },
  other: { accent: "color-mix(in srgb, var(--color-base-content) 40%, transparent)", chipBg: "color-mix(in srgb, var(--color-base-content) 8%, transparent)", label: "其他" },
};

export function roleTone(role: PreviewRole): RoleTone {
  return ROLE_TONES[role] || ROLE_TONES.other;
}

/**
 * 正文是不是一段 JSON。
 *
 * 工具回执绝大多数是 JSON：按 markdown 渲染会把它压成一坨，结构化展示才读得下去。
 */
export function isJsonText(text: string): boolean {
  const trimmed = String(text || "").trim();
  if (!trimmed || (trimmed[0] !== "{" && trimmed[0] !== "[")) return false;
  try {
    JSON.parse(trimmed);
    return true;
  } catch {
    return false;
  }
}

/** 合法 JSON 给缩进版，解析不动就原样返回——降级，不报错。 */
export function prettyJson(text: string): string {
  const trimmed = String(text || "").trim();
  try {
    return JSON.stringify(JSON.parse(trimmed), null, 2);
  } catch {
    return text;
  }
}

/**
 * 后端回传的字段既可能是 JSON 字符串也可能是已解析的值，统一收成值。
 * 解析不动就给空数组，让预览落到「没有内容」的空态，而不是整块报错。
 */
export function parseJsonLoosely(raw: unknown): unknown {
  if (raw === null || raw === undefined) return [];
  if (typeof raw !== "string") return raw;
  const trimmed = raw.trim();
  if (!trimmed) return [];
  try {
    return JSON.parse(trimmed);
  } catch {
    return [];
  }
}
