import type { ApiConfigItem, ApiModelConfigItem, ApiProviderConfigItem } from "../../../types/app";
import { apiEndpointId } from "./api-endpoint-id";
import {
  isTextRequestFormat,
  normalizeRawReasoningEffortValue,
  normalizeReasoningEffortValue,
  rawReasoningEffortDisplayLabel,
  reasoningEffortDisplayLabel,
  reasoningEffortsForRequestFormat,
  sortRawReasoningEffortValues,
  sortReasoningEffortValues,
} from "./api-config-display";

export type ApiConfigSelectionLeaf = {
  id: string;
  label: string;
  item: ApiConfigItem;
};

export type ApiConfigSelectionModel = {
  key: string;
  name: string;
  summaryFields: ApiConfigSelectionSummaryField[];
  leaves: ApiConfigSelectionLeaf[];
  representative: ApiConfigItem;
};

export type ApiConfigSelectionProvider = {
  id: string;
  name: string;
  models: ApiConfigSelectionModel[];
};

export type ApiConfigSelectionSummaryField =
  | "contextWindowTokens"
  | "maxOutputTokens"
  | "temperature"
  | "enableTools"
  | "enableImage"
  | "enableAudio"
  | "enableVideo";

/**
 * 选择器的能力口径。数据源是嵌套的供应商 → 模型，
 * 筛选必须跟着一起搬，否则会把「不能聊天」的模型也列出来。
 */
export type ApiConfigSelectionCapability = "text" | "image" | "all";

const SUMMARY_FIELDS: ApiConfigSelectionSummaryField[] = [
  "contextWindowTokens",
  "maxOutputTokens",
  "temperature",
  "enableTools",
  "enableImage",
  "enableAudio",
  "enableVideo",
];

/** 供应商名与模型名的展示口径：与后端派生视图的 `供应商名/模型名` 一致。 */
function providerModelName(provider: ApiProviderConfigItem, model: ApiModelConfigItem): string {
  const providerName = String(provider.name || "").trim();
  const modelName = String(model.model || "").trim();
  return providerName && modelName ? `${providerName}/${modelName}` : (providerName || modelName);
}

/**
 * 嵌套里的一个模型 → 选择器用的扁平配置项。
 * 字段来源与后端 `expand_api_configs_from_providers` 对应：
 * 请求格式 / enableText 取自供应商，能力开关取自模型。
 */
export function mergeProviderModel(
  provider: ApiProviderConfigItem,
  model: ApiModelConfigItem,
  effort: string,
): ApiConfigItem {
  return {
    id: apiEndpointId(provider.id, model.model, effort),
    name: providerModelName(provider, model),
    requestFormat: provider.requestFormat,
    allowConcurrentRequests: provider.allowConcurrentRequests,
    maxConcurrentRequests: provider.maxConcurrentRequests,
    enableText: provider.enableText,
    enableImage: model.enableImage,
    enableAudio: model.enableAudio ?? false,
    enableVideo: model.enableVideo ?? false,
    enableTools: model.enableTools,
    baseUrl: provider.baseUrl,
    loginProvider: provider.loginProvider === "grok" ? "grok" : undefined,
    apiKey: provider.apiKeys?.[0] ?? "",
    codexAuthMode: provider.codexAuthMode,
    codexLocalAuthPath: provider.codexLocalAuthPath,
    codexCustomUrl: provider.codexCustomUrl,
    codexCustomApiKey: provider.codexCustomApiKey,
    codexOriginator: provider.codexOriginator,
    codexResidencyRequirement: provider.codexResidencyRequirement,
    model: model.model,
    displayName: model.displayName,
    reasoningEffort: effort,
    temperature: model.temperature,
    customTemperatureEnabled: model.customTemperatureEnabled,
    contextWindowTokens: model.contextWindowTokens,
    customMaxOutputTokensEnabled: model.customMaxOutputTokensEnabled,
    maxOutputTokens: model.maxOutputTokens,
  };
}

function providerMatchesCapability(
  provider: ApiProviderConfigItem,
  capability: ApiConfigSelectionCapability,
): boolean {
  if (capability === "all") return true;
  if (capability === "text") return provider.enableText && isTextRequestFormat(String(provider.requestFormat || ""));
  return true;
}

function modelMatchesCapability(
  model: ApiModelConfigItem,
  capability: ApiConfigSelectionCapability,
): boolean {
  // 「视觉 API」口径只认图片输入能力：只有音/视频能力的模型不能看图，选到它等于选了个看不见的模型
  if (capability === "image") return !!model.enableImage;
  return true;
}

type ProviderSelectionBucket = {
  provider: ApiProviderConfigItem;
  items: ApiConfigItem[];
};

export type ApiConfigSelectionOptions = {
  /**
   * 档位取模型自带的 `reasoningEfforts`（原样，含 `default` 哨兵），不按请求协议派生。
   * 供外部智能体这类「档位由模型自己声明」的数据源使用。
   */
  modelReasoningEfforts?: boolean;
};

function selectionEffortsForModel(
  provider: ApiProviderConfigItem,
  model: ApiModelConfigItem,
  options?: ApiConfigSelectionOptions,
): string[] {
  if (!options?.modelReasoningEfforts) return reasoningEffortsForRequestFormat(provider.requestFormat);
  const raw = Array.isArray(model.reasoningEfforts) ? model.reasoningEfforts : [];
  return sortRawReasoningEffortValues(raw);
}

/** 按能力口径把嵌套配置摊成「供应商 → 可用模型项」，供应商身份不再由模型行推断。 */
export function collectProviderSelectionBuckets(
  providers: ApiProviderConfigItem[] | null | undefined,
  capability: ApiConfigSelectionCapability,
  options?: ApiConfigSelectionOptions,
): ProviderSelectionBucket[] {
  const buckets: ProviderSelectionBucket[] = [];
  for (const provider of providers || []) {
    const providerId = String(provider?.id || "").trim();
    if (!providerId) continue;
    // 弃用 = 隐藏（软删除）：与后端 expand_api_configs_from_providers 同口径，
    // 弃用的供应商与模型都不进选择器，免得摆出用户已经删掉的东西。
    if (provider.deprecated) continue;
    if (!providerMatchesCapability(provider, capability)) continue;
    const items = (provider.models || [])
      .filter((model) => !!String(model?.model || "").trim())
      .filter((model) => !model.deprecated)
      .filter((model) => modelMatchesCapability(model, capability))
      .flatMap((model) => selectionEffortsForModel(provider, model, options).map((effort) => mergeProviderModel(provider, model, effort)));
    // 全模型都被弃用的供应商整家不出现，与后端一致
    if (items.length === 0) continue;
    buckets.push({ provider, items });
  }
  return buckets;
}

/** 选择器可选项（扁平形态）：等级记忆、底部调档条、按 id 取项都吃这一份。 */
export function buildSelectionApiConfigs(
  providers: ApiProviderConfigItem[] | null | undefined,
  capability: ApiConfigSelectionCapability,
  options?: ApiConfigSelectionOptions,
): ApiConfigItem[] {
  return collectProviderSelectionBuckets(providers, capability, options).flatMap((bucket) => bucket.items);
}

function stableValue(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(stableValue);
  if (value && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>)
        .sort(([left], [right]) => left.localeCompare(right))
        .map(([key, item]) => [key, stableValue(item)]),
    );
  }
  return value;
}

function modelPublicConfiguration(item: ApiConfigItem): Record<string, unknown> {
  // 备注名（`displayName`）只是展示文案：外部智能体改名或升级都会换它，但它不影响任何行为。
  // 放进分组键会让改名前记下的思考档位失配、静默回落到第一档，所以一并排除。
  const {
    id: _id,
    name: _name,
    reasoningEffort: _reasoningEffort,
    model: _model,
    displayName: _displayName,
    ...configuration
  } = item;
  return stableValue(configuration) as Record<string, unknown>;
}

/** 与建树时的模型分组粒度一致，供等级记忆按同一粒度取 key。 */
export function apiConfigModelGroupKey(item: ApiConfigItem): string {
  return JSON.stringify({
    model: String(item.model || "").trim(),
    configuration: modelPublicConfiguration(item),
  });
}

function summaryFieldValue(item: ApiConfigItem, field: ApiConfigSelectionSummaryField): unknown {
  if (field === "temperature") {
    return item.customTemperatureEnabled ? Number(item.temperature) : null;
  }
  if (field === "maxOutputTokens") {
    return item.customMaxOutputTokensEnabled ? Number(item.maxOutputTokens) : null;
  }
  return item[field];
}

function distinctSummaryFields(models: ApiConfigSelectionModel[]): ApiConfigSelectionSummaryField[] {
  return SUMMARY_FIELDS.filter((field) => new Set(
    models.map((model) => JSON.stringify(summaryFieldValue(model.representative, field))),
  ).size > 1);
}

function buildModelGroups(
  items: ApiConfigItem[],
  translate?: (key: string, params?: Record<string, unknown>) => string,
  options?: ApiConfigSelectionOptions,
): ApiConfigSelectionModel[] {
  const preserveRaw = options?.modelReasoningEfforts === true;
  const effortOf = (item: ApiConfigItem) => (preserveRaw
    ? normalizeRawReasoningEffortValue(item.reasoningEffort)
    : normalizeReasoningEffortValue(item.reasoningEffort) || "medium");
  const labelOf = (effort: string) => (preserveRaw
    ? rawReasoningEffortDisplayLabel(effort, translate) || effort
    : reasoningEffortDisplayLabel(effort, translate) || effort);
  const groups: ApiConfigSelectionModel[] = [];
  const groupByKey = new Map<string, ApiConfigSelectionModel>();
  for (const item of items) {
    const key = apiConfigModelGroupKey(item);
    let group = groupByKey.get(key);
    if (!group) {
      group = {
        key,
        name: String(item.displayName || "").trim() || String(item.model || "").trim(),
        summaryFields: [],
        leaves: [],
        representative: item,
      };
      groupByKey.set(key, group);
      groups.push(group);
    }
    const effort = effortOf(item);
    group.leaves.push({
      id: item.id,
      label: labelOf(effort),
      item,
    });
  }

  const byModelName = new Map<string, ApiConfigSelectionModel[]>();
  for (const group of groups) {
    const siblings = byModelName.get(group.name) || [];
    siblings.push(group);
    byModelName.set(group.name, siblings);
    const orderedEfforts = preserveRaw
      ? sortRawReasoningEffortValues(group.leaves.map((leaf) => effortOf(leaf.item)))
      : sortReasoningEffortValues(group.leaves.map((leaf) => effortOf(leaf.item)));
    const effortRank = new Map(orderedEfforts.map((value, index) => [value, index]));
    group.leaves.sort((left, right) => (effortRank.get(effortOf(left.item)) ?? 0) - (effortRank.get(effortOf(right.item)) ?? 0));
  }
  for (const siblings of byModelName.values()) {
    const fields = siblings.length > 1 ? distinctSummaryFields(siblings) : [];
    for (const group of siblings) group.summaryFields = fields;
  }
  return groups;
}

/**
 * 直接读嵌套的「供应商 → 模型」建选择树。
 *
 * 供应商的身份与名称来自配置里的供应商本身，不再从模型行反推，
 * 所以改一个模型不会牵连供应商的名字或去留。模型只按「模型名 + 公开配置」分组，
 * 不按 displayName 去重——同名但 id 不同的两条是两个可选对象。
 */
export function buildApiConfigSelectionTree(
  providers: ApiProviderConfigItem[] | null | undefined,
  capability: ApiConfigSelectionCapability = "text",
  translate?: (key: string, params?: Record<string, unknown>) => string,
  options?: ApiConfigSelectionOptions,
): ApiConfigSelectionProvider[] {
  return collectProviderSelectionBuckets(providers, capability, options).map((bucket) => ({
    id: String(bucket.provider.id || "").trim(),
    name: String(bucket.provider.name || "").trim() || String(bucket.provider.id || "").trim(),
    models: buildModelGroups(bucket.items, translate, options),
  }));
}

export function apiConfigSelectionSummary(
  item: ApiConfigItem,
  fields: ApiConfigSelectionSummaryField[],
  labels: Record<ApiConfigSelectionSummaryField, string>,
): string {
  return fields.map((field) => {
    if (field === "contextWindowTokens") return `${labels[field]} ${Math.round(Number(item.contextWindowTokens || 0) / 1000)}K`;
    if (field === "maxOutputTokens") return `${labels[field]} ${Math.round(Number(item.maxOutputTokens || 0) / 1000)}K`;
    if (field === "temperature") return `${labels[field]} ${Number(item.temperature || 0).toFixed(1)}`;
    return `${labels[field]} ${item[field] ? "✓" : "—"}`;
  }).join(" · ");
}
