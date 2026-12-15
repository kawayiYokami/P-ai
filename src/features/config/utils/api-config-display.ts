import type { ApiConfigItem } from "../../../types/app";
import { normalizeApiRequestFormat } from "./api-request-format";

export const LEGAL_REASONING_EFFORTS = [
  "none",
  "low",
  "medium",
  "high",
  "xhigh",
  "max",
] as const;

export type LegalReasoningEffort = (typeof LEGAL_REASONING_EFFORTS)[number];

/** codex 协议固定支持的思考等级（与后端 `CODEX_REASONING_EFFORTS` 同源） */
export const CODEX_REASONING_EFFORTS = ["low", "medium", "high", "xhigh", "max"] as const;

/**
 * 该请求协议提供的全部思考等级。模型不再对未支持的思考等级报错，等级集合只由协议决定，
 * 模型配置里旧存的 `reasoningEfforts` 一律忽略。
 *
 * 与后端 `reasoning_efforts_for_request_format`（`src-tauri/src/features/core/domain/types_config.rs`）同源：
 * - codex 固定五档；
 * - 语音 / 嵌入 / 重排没有思考概念，固定只有 `medium` 一档占位；
 * - 其余协议给全量档位（不含已废弃的 `default` 与不再支持的 `minimal`）。
 */
export function reasoningEffortsForRequestFormat(format: unknown): string[] {
  const normalized = normalizeApiRequestFormat(format);
  if (normalized === "codex") return [...CODEX_REASONING_EFFORTS];
  if (!isTextRequestFormat(normalized)) return ["medium"];
  return [...LEGAL_REASONING_EFFORTS];
}

type TranslateFn = (key: string, params?: Record<string, unknown>) => string;
type ApiConfigDisplayOptions = {
  providerMaxCharacters?: number;
};

const REASONING_SUFFIX_PATTERN = /\s*·\s*(默认|不思考|最小|低|中|高|极高|最大|Default|Off|Minimal|Low|Medium|High|Extra High|XHigh|Max)$/i;

function compactText(value: string, maxCharacters?: number): string {
  if (!maxCharacters || maxCharacters < 1) return value;
  return Array.from(value).slice(0, maxCharacters).join("");
}

function providerModelDisplayName(
  providerName: string,
  modelValue: string,
  providerMaxCharacters?: number,
): string {
  const provider = compactText(String(providerName || "").trim(), providerMaxCharacters);
  const model = String(modelValue || "").trim();
  return provider && model ? `${provider} · ${model}` : (provider || model);
}

function formatProviderModelDisplayName(
  name: string,
  modelValue: string,
  providerMaxCharacters?: number,
): string {
  const base = String(name || "").trim();
  const model = String(modelValue || "").trim();
  if (!base || !model || base === model) return base;

  const displaySuffix = ` · ${model}`;
  if (base.endsWith(displaySuffix)) {
    return providerModelDisplayName(base.slice(0, -displaySuffix.length), model, providerMaxCharacters);
  }

  // 兼容历史配置中以“供应商/模型”保存的名称。
  const legacySuffix = `/${model}`;
  return base.endsWith(legacySuffix)
    ? providerModelDisplayName(base.slice(0, -legacySuffix.length), model, providerMaxCharacters)
    : base;
}

/** 思考等级是不透明字符串：只 trim，不改写大小写；已废弃的 default 档一律读作 medium。 */
export function normalizeReasoningEffortValue(value: unknown): string {
  const normalized = String(value || "").trim();
  return normalized.toLowerCase() === "default" ? "medium" : normalized;
}

/** 原样档位值：只去空白，不把 `default` 读成 `medium`（供外部智能体等自带档位的场景）。 */
export function normalizeRawReasoningEffortValue(value: unknown): string {
  return String(value || "").trim();
}

/** 原样档位的固定顺序：`default` 哨兵在最前，其余按常规档位序，未知值保持原序排在最后。 */
export function sortRawReasoningEffortValues(values: Iterable<string>): string[] {
  const order = ["default", ...LEGAL_REASONING_EFFORTS];
  const unique: string[] = [];
  for (const raw of values) {
    const value = normalizeRawReasoningEffortValue(raw);
    if (!value || unique.includes(value)) continue;
    unique.push(value);
  }
  return unique.sort((left, right) => {
    const leftRank = order.indexOf(left);
    const rightRank = order.indexOf(right);
    if (leftRank >= 0 && rightRank >= 0) return leftRank - rightRank;
    if (leftRank >= 0) return -1;
    if (rightRank >= 0) return 1;
    return 0;
  });
}

/** 原样档位标签：`default` 哨兵显示「默认」，其余沿用常规档位标签。 */
export function rawReasoningEffortDisplayLabel(value: unknown, t?: TranslateFn): string {
  const normalized = normalizeRawReasoningEffortValue(value);
  if (normalized.toLowerCase() === "default") {
    return t ? t("config.api.reasoningDefault") : "默认";
  }
  return reasoningEffortDisplayLabel(normalized, t) || normalized;
}

export function isLegalReasoningEffort(value: unknown): value is LegalReasoningEffort {
  const normalized = normalizeReasoningEffortValue(value);
  return (LEGAL_REASONING_EFFORTS as readonly string[]).includes(normalized);
}

/** 固定档位顺序：none → low → medium → high → xhigh → max；未知值置后保持相对顺序。 */
export function sortReasoningEffortValues(values: Iterable<string>): string[] {
  const unique: string[] = [];
  for (const raw of values) {
    const value = normalizeReasoningEffortValue(raw);
    if (!value || unique.includes(value)) continue;
    unique.push(value);
  }
  const rank = new Map<string, number>(
    LEGAL_REASONING_EFFORTS.map((item, index) => [item, index]),
  );
  return unique.sort((left, right) => {
    const leftRank = rank.get(left);
    const rightRank = rank.get(right);
    if (leftRank != null && rightRank != null) return leftRank - rightRank;
    if (leftRank != null) return -1;
    if (rightRank != null) return 1;
    return left.localeCompare(right);
  });
}

export function reasoningEffortDisplayLabel(
  value: unknown,
  t?: TranslateFn,
): string {
  const normalized = normalizeReasoningEffortValue(value);
  if (normalized === "none") {
    return t ? t("config.api.reasoningOff") : "不思考";
  }
  if (normalized === "minimal") {
    return t ? t("config.api.reasoningMinimal") : "最小";
  }
  if (normalized === "low") {
    return t ? t("config.api.reasoningLow") : "低";
  }
  if (normalized === "medium") {
    return t ? t("config.api.reasoningMedium") : "中";
  }
  if (normalized === "high") {
    return t ? t("config.api.reasoningHigh") : "高";
  }
  if (normalized === "xhigh") {
    return t ? t("config.api.reasoningXHigh") : "极高";
  }
  if (normalized === "max") {
    return t ? t("config.api.reasoningMax") : "最大";
  }
  return "";
}

/**
 * 文本对话能用的请求格式。选择器按嵌套配置筛选时必须用同一份清单，
 * 与 use-chat-config-derived-state 里的口径完全一致（含 deepseek/kimi 这个别名）。
 */
const TEXT_REQUEST_FORMATS = new Set<string>([
  "auto",
  "openai",
  "deepseek",
  "openai_responses",
  "codex",
  "gemini",
  "anthropic",
  "fireworks",
  "together",
  "groq",
  "mimo",
  "minimax",
  "moonshot",
  "nebius",
  "xai",
  "zai",
  "bigmodel",
  "aliyun",
  "baidu",
  "cohere",
  "ollama",
  "ollama_cloud",
  "vertex",
  "github_copilot",
  "opencode_go",
  "bedrock_api",
]);

export function isTextRequestFormat(format: unknown): boolean {
  const normalized = String(format || "").trim().toLowerCase();
  return normalized === "deepseek/kimi" || TEXT_REQUEST_FORMATS.has(normalized);
}

export function stripReasoningEffortDisplaySuffix(name: string): string {
  return String(name || "").replace(REASONING_SUFFIX_PATTERN, "").trim();
}

export function reasoningEffortListLabel(values: unknown, t?: TranslateFn): string {
  const list = Array.isArray(values) ? values : [];
  return list
    .map((value) => reasoningEffortDisplayLabel(value, t) || String(value || "").trim())
    .filter(Boolean)
    .join(" / ");
}

export function apiConfigDisplayName(
  providerName: string,
  modelValue: string,
  reasoningEffort: unknown,
  t?: TranslateFn,
): string {
  const provider = String(providerName || "").trim();
  const model = String(modelValue || "").trim();
  const base = provider && model
    ? `${provider}/${model}`
    : (provider || model);
  const label = reasoningEffortDisplayLabel(reasoningEffort, t) || String(reasoningEffort || "").trim();
  if (!base) return label;
  return label ? `${base} · ${label}` : base;
}

/** 聊天下拉/按钮优先按 reasoningEffort 现算，避免历史 name 偶发缺后缀。 */
export function formatApiConfigOptionLabel(
  item: Pick<ApiConfigItem, "name" | "model" | "displayName" | "reasoningEffort"> | null | undefined,
  t?: TranslateFn,
  options?: ApiConfigDisplayOptions,
): string {
  if (!item) return "";
  const model = String(item.displayName || item.model || "").trim();
  const rawName = String(item.name || "").trim();
  const baseFromName = stripReasoningEffortDisplaySuffix(rawName);
  let base = baseFromName;
  if (model) {
    if (!base) {
      base = model;
    } else if (!base.includes("/") && base !== model) {
      // name 异常时尽量保住 model
      base = model;
    } else if (base.endsWith(`/${model}`) || base === model) {
      // already good
    } else if (!base.includes(model)) {
      // name 与 model 不一致时，以 provider/model 形态优先
      const provider = base.includes("/") ? base.slice(0, base.lastIndexOf("/")) : base;
      base = provider ? `${provider}/${model}` : model;
    }
  }
  if (!base) base = rawName || model;
  const label = reasoningEffortDisplayLabel(item.reasoningEffort, t) || String(item.reasoningEffort || "").trim();
  const displayBase = formatProviderModelDisplayName(
    base,
    model,
    options?.providerMaxCharacters,
  );
  return label ? `${displayBase} · ${label}` : displayBase;
}

/** 卡片概览展示端点：去掉默认的 https:// 前缀降噪，保留 http:// 以暴露非加密端点。 */
export function formatEndpointDisplay(url: unknown): string {
  return String(url || "").trim().replace(/^https:\/\//i, "");
}
