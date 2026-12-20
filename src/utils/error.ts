const STRUCTURED_ERROR_KEYS = [
  "message",
  "detail",
  "details",
  "reason",
  "error_description",
  "errorMessage",
  "description",
  "error",
  "cause",
  "body",
] as const;

const HTML_ENTITY_MAP: Record<string, string> = {
  "&quot;": "\"",
  "&#39;": "'",
  "&apos;": "'",
  "&lt;": "<",
  "&gt;": ">",
  "&amp;": "&",
  "&nbsp;": " ",
};

function decodeHtmlEntities(value: string): string {
  return value.replace(/&(quot|#39|apos|lt|gt|amp|nbsp);/g, (entity) => HTML_ENTITY_MAP[entity] || entity);
}

function cleanErrorText(value: unknown): string {
  return String(value ?? "").trim();
}

function collapseWhitespace(value: string): string {
  return cleanErrorText(value).replace(/\s+/g, " ");
}

function stripHtmlTags(value: string): string {
  return value.replace(/<[^>]*>/g, " ");
}

function takePreview(value: string, maxChars: number): string {
  const normalized = collapseWhitespace(value);
  if (!normalized) return "";
  const chars = Array.from(normalized);
  if (chars.length <= maxChars) return normalized;
  return `${chars.slice(0, maxChars).join("")}...`;
}

function looksLikeHtmlErrorPage(value: string): boolean {
  const text = cleanErrorText(value);
  if (!text) return false;
  if (/<\s*html[\s>]/i.test(text) || /<!doctype\s+html/i.test(text)) return true;
  if (/<\s*(head|body|title|meta|script|style|p|div)[\s>]/i.test(text) && /<\/\s*(html|body|head|title|p|div)\s*>/i.test(text)) {
    return true;
  }
  return false;
}

function summarizeHtmlErrorPage(value: string): string {
  const text = cleanErrorText(value);
  if (!text) return "";

  const titleMatch = text.match(/<title[^>]*>([\s\S]*?)<\/title>/i);
  const title = takePreview(decodeHtmlEntities(stripHtmlTags(titleMatch?.[1] || "")), 80);

  const bodyText = collapseWhitespace(decodeHtmlEntities(stripHtmlTags(text)));
  const hints: string[] = [];
  const lower = bodyText.toLowerCase();

  if (lower.includes("cloudflare")) hints.push("Cloudflare");
  if (lower.includes("waf")) hints.push("WAF");
  if (lower.includes("region") || lower.includes("country block")) hints.push("地区限制");
  if (lower.includes("network unavailable")) hints.push("网络不可用");
  if (lower.includes("ip-access block") || lower.includes("ip access block") || lower.includes("forbidden")) {
    hints.push("IP 访问受限");
  }

  const uniqueHints = hints.filter((item, index) => hints.indexOf(item) === index);
  const hintText = uniqueHints.length > 0 ? `：${uniqueHints.join(" / ")}` : "";
  if (title) {
    return `接口返回了网页错误页（${title}）${hintText}`;
  }

  const preview = takePreview(bodyText, 120);
  if (preview) {
    return `接口返回了网页错误页：${preview}`;
  }
  return "接口返回了网页错误页";
}

function normalizeErrorText(value: string): string {
  const text = cleanErrorText(value);
  if (!text) return text;
  if (looksLikeHtmlErrorPage(text)) {
    return summarizeHtmlErrorPage(text);
  }
  return text;
}

function isGenericErrorText(value: string): boolean {
  const text = cleanErrorText(value);
  if (!text) return true;
  const normalized = text.toLowerCase();
  return (
    normalized === "unknown"
    || normalized === "error"
    || normalized === "failed"
    || normalized === "failure"
    || normalized === "request_failed"
    || normalized === "status.requestfailed"
    || /^status\.[a-z0-9_.-]+$/i.test(text)
  );
}

function tryParseStructuredErrorString(value: string, depth: number): string {
  const text = cleanErrorText(value);
  if (!text || depth > 4) return text;
  if (looksLikeHtmlErrorPage(text)) return summarizeHtmlErrorPage(text);
  const first = text[0];
  if (first !== "{" && first !== "[") return text;
  try {
    const parsed = JSON.parse(text) as unknown;
    const parsedText = toErrorMessageInner(parsed, depth + 1);
    return cleanErrorText(parsedText) || text;
  } catch {
    return text;
  }
}

function stringifyUnknownError(error: unknown): string {
  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
}

function toErrorMessageInner(error: unknown, depth: number): string {
  if (depth > 6) return stringifyUnknownError(error);
  if (error instanceof Error) {
    const message = cleanErrorText(error.message || String(error));
    const cause = (error as Error & { cause?: unknown }).cause;
    if (cause !== undefined) {
      const causeText = toErrorMessageInner(cause, depth + 1);
      if (causeText && (isGenericErrorText(message) || !message.includes(causeText))) {
        return message && !isGenericErrorText(message) ? `${message}: ${causeText}` : causeText;
      }
    }
    return message || "unknown";
  }
  if (typeof error === "string") return tryParseStructuredErrorString(error, depth);
  if (error == null) return "unknown";
  if (typeof error !== "object") return cleanErrorText(error);

  if (Array.isArray(error)) {
    const parts = error
      .map((item) => toErrorMessageInner(item, depth + 1))
      .map(cleanErrorText)
      .filter((item) => !!item && !isGenericErrorText(item));
    if (parts.length > 0) return parts.join("; ");
    return stringifyUnknownError(error);
  }

  const record = error as Record<string, unknown>;
  let fallback = "";
  for (const key of STRUCTURED_ERROR_KEYS) {
    if (!(key in record)) continue;
    const text = cleanErrorText(toErrorMessageInner(record[key], depth + 1));
    if (!text) continue;
    if (!fallback) fallback = text;
    if (!isGenericErrorText(text)) return text;
  }
  if (fallback) return fallback;
  return stringifyUnknownError(error);
}

export function toErrorMessage(error: unknown): string {
  return normalizeErrorText(cleanErrorText(toErrorMessageInner(error, 0))) || "unknown";
}

type KnownErrorRule = {
  key: string;
  statusCodes: readonly string[];
  includes: readonly string[];
};

const KNOWN_ERROR_RULES: readonly KnownErrorRule[] = [
  {
    key: "status.requestRateLimited",
    statusCodes: ["429"],
    includes: ["rate limit", "too many requests", "quota exceeded"],
  },
  {
    key: "status.requestServiceUnavailable",
    statusCodes: ["503"],
    includes: ["service unavailable", "server overloaded", "overloaded"],
  },
  {
    key: "status.requestUnauthorized",
    statusCodes: ["401"],
    includes: ["unauthorized", "invalid api key", "incorrect api key", "authentication failed"],
  },
  {
    key: "status.requestForbidden",
    statusCodes: ["403"],
    includes: ["forbidden", "permission denied"],
  },
  {
    key: "status.requestTimedOut",
    statusCodes: [],
    includes: ["timed out", "timeout", "etimedout", "deadline exceeded"],
  },
  {
    key: "status.requestNetworkError",
    statusCodes: [],
    includes: [
      "failed to fetch",
      "network error",
      "connection reset",
      "connection refused",
      "connection aborted",
      "dns",
      "unreachable",
      "econnreset",
      "econnrefused",
      "eai_again",
    ],
  },
  {
    key: "status.requestModelUnavailable",
    statusCodes: ["404"],
    includes: ["model not found", "no such model", "does not exist"],
  },
  {
    key: "status.requestContextTooLong",
    statusCodes: [],
    includes: [
      "context length",
      "maximum context length",
      "context window",
      "prompt is too long",
      "token limit",
      "too many tokens",
    ],
  },
  {
    key: "status.requestInsufficientBalance",
    statusCodes: [],
    includes: ["insufficient_quota", "quota exceeded", "billing", "credit", "balance", "payment required"],
  },
  {
    key: "status.requestServiceMaintenance",
    statusCodes: [],
    includes: ["maintenance", "temporarily unavailable", "service under maintenance", "try again later"],
  },
];

function matchesKnownErrorRule(
  rule: KnownErrorRule,
  lower: string,
  hasStatusCode: (code: string) => boolean,
): boolean {
  return rule.statusCodes.some(hasStatusCode) || rule.includes.some((pattern) => lower.includes(pattern));
}

function resolveKnownI18nErrorKey(errorMessage: string): string {
  const normalized = String(errorMessage || "").trim();
  if (normalized === "CHAT_ABORTED_BY_USER") {
    return "status.requestAbortedByUser";
  }
  const lower = normalized.toLowerCase();
  const hasStatusCode = (code: string) => new RegExp(`(^|\\D)${code}(\\D|$)`).test(lower);
  const matched = KNOWN_ERROR_RULES.find((rule) => matchesKnownErrorRule(rule, lower, hasStatusCode));
  return matched ? matched.key : "";
}

export function formatI18nError(
  translate: (key: string, params?: Record<string, unknown>) => string,
  key: string,
  error: unknown,
): string {
  const translateWithFallback = (
    i18nKey: string,
    params: Record<string, unknown> | undefined,
    fallback: string,
  ): string => {
    const text = cleanErrorText(translate(i18nKey, params));
    return text && text !== i18nKey ? text : fallback;
  };
  const rawErr = toErrorMessage(error);
  const err = isGenericErrorText(rawErr)
    ? translateWithFallback("status.requestUnknownReason", undefined, "unknown")
    : rawErr;
  const knownKey = resolveKnownI18nErrorKey(err);
  if (knownKey) {
    const friendly = translateWithFallback(knownKey, undefined, "");
    if (err === "CHAT_ABORTED_BY_USER") {
      return friendly || err;
    }
    if (friendly) {
      return translateWithFallback(
        "status.requestFriendlyWithRaw",
        {
          reason: friendly,
          err,
        },
        `${friendly}: ${err}`,
      );
    }
  }
  return translateWithFallback(key, { err }, err);
}
