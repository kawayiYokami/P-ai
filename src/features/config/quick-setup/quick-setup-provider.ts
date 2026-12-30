import type { ModelRecommendation } from "../utils/model-catalog";
import type {
  ApiConfigItem,
  ApiModelConfigItem,
  ApiProviderConfigItem,
  ApiRequestFormat,
  AppConfig,
} from "../../../types/app";
import { normalizeApiRequestFormat } from "../utils/api-request-format";
import { apiConfigDisplayName, reasoningEffortsForRequestFormat } from "../utils/api-config-display";

export type SimpleModelCard = "quick" | "expert";

export interface SimpleSetupDraft {
  apiKey: string;
  customBaseUrl: string;
  /** 自定义供应商的 API 协议（requestFormat） */
  customRequestFormat: ApiRequestFormat;
  models: Record<SimpleModelCard, ApiModelConfigItem>;
  /** 刷新模型列表后拉到的候选模型 */
  customModelOptions: string[];
  /** 按模型名缓存识别出的能力，供生成模型定义时写入 */
  customModelCapabilities: Record<string, ModelRecommendation>;
  uiLanguage: AppConfig["uiLanguage"];
  hotkey: string;
  recordHotkey: string;
}

export const SIMPLE_SETUP_DRAFT_KEY = "pai.simple-setup.draft.v1";
export const SIMPLE_SETUP_PROVIDER_ID = "simple-setup-provider";
export const SIMPLE_MODEL_CARDS: SimpleModelCard[] = ["quick", "expert"];

/** 端点 id = 供应商 id::模型名；两个槽位选到同一模型时就指向同一个端点。 */
export function simpleSetupEndpointId(modelName: string): string {
  const name = String(modelName || "").trim();
  return name ? `${SIMPLE_SETUP_PROVIDER_ID}::${name}` : "";
}

/** 简单页可选的文本协议（与高级配置页 text 能力列表一致） */
export const simpleSetupProtocolOptions: Array<{ value: ApiRequestFormat; label: string }> = [
  { value: "auto", label: "Auto" },
  { value: "openai", label: "OpenAI Compatible" },
  { value: "deepseek", label: "DeepSeek" },
  { value: "openai_responses", label: "OpenAI Responses" },
  { value: "codex", label: "OpenAI Codex" },
  { value: "gemini", label: "Google Gemini" },
  { value: "anthropic", label: "Anthropic" },
  { value: "fireworks", label: "Fireworks" },
  { value: "together", label: "Together AI" },
  { value: "groq", label: "Groq" },
  { value: "mimo", label: "Mimo" },
  { value: "minimax", label: "MiniMax" },
  { value: "moonshot", label: "Moonshot/Kimi" },
  { value: "nebius", label: "Nebius" },
  { value: "xai", label: "xAI" },
  { value: "zai", label: "Zai" },
  { value: "bigmodel", label: "BigModel" },
  { value: "aliyun", label: "Aliyun" },
  { value: "baidu", label: "Baidu" },
  { value: "cohere", label: "Cohere" },
  { value: "ollama", label: "Ollama" },
  { value: "ollama_cloud", label: "Ollama Cloud" },
  { value: "vertex", label: "Google Vertex AI" },
  { value: "github_copilot", label: "GitHub Copilot" },
  { value: "opencode_go", label: "OpenCode Go" },
  { value: "bedrock_api", label: "AWS Bedrock API" },
];

export function createDraftModelCard(model: string): ApiModelConfigItem {
  return {
    model,
    displayName: "",
    enableImage: false,
    enableAudio: false,
    enableVideo: false,
    enableTools: true,
    temperature: 1,
    customTemperatureEnabled: false,
    contextWindowTokens: 256000,
    customMaxOutputTokensEnabled: false,
    maxOutputTokens: 4096,
  };
}

export function defaultSimpleSetupDraft(): SimpleSetupDraft {
  return {
    apiKey: "",
    customBaseUrl: "",
    customRequestFormat: "auto",
    models: {
      quick: createDraftModelCard(""),
      expert: createDraftModelCard(""),
    },
    customModelOptions: [],
    customModelCapabilities: {},
    uiLanguage: "zh-CN",
    hotkey: "Alt+·",
    recordHotkey: "CapsLock",
  };
}

export function parseSimpleSetupDraft(raw: unknown): SimpleSetupDraft | null {
  if (!raw || typeof raw !== "object") return null;
  const draft = defaultSimpleSetupDraft();
  const obj = raw as Record<string, unknown>;
  draft.apiKey = String(obj.apiKey || "");
  draft.customBaseUrl = String(obj.customBaseUrl || "");
  draft.customRequestFormat = normalizeApiRequestFormat(obj.customRequestFormat);
  const models = (obj.models && typeof obj.models === "object" ? obj.models : {}) as Record<string, Record<string, unknown>>;
  for (const card of SIMPLE_MODEL_CARDS) {
    const cardRaw = models[card] || {};
    const model = String(cardRaw.model || "");
    if (model) draft.models[card].model = model;
    const displayName = String(cardRaw.displayName || "");
    if (displayName) draft.models[card].displayName = displayName;
    if (typeof cardRaw.enableImage === "boolean") draft.models[card].enableImage = cardRaw.enableImage;
    if (typeof cardRaw.enableAudio === "boolean") draft.models[card].enableAudio = cardRaw.enableAudio;
    if (typeof cardRaw.enableVideo === "boolean") draft.models[card].enableVideo = cardRaw.enableVideo;
    if (typeof cardRaw.enableTools === "boolean") draft.models[card].enableTools = cardRaw.enableTools;
    if (typeof cardRaw.contextWindowTokens === "number") draft.models[card].contextWindowTokens = cardRaw.contextWindowTokens;
    if (typeof cardRaw.maxOutputTokens === "number") draft.models[card].maxOutputTokens = cardRaw.maxOutputTokens;
    if (typeof cardRaw.temperature === "number") draft.models[card].temperature = cardRaw.temperature;
    if (typeof cardRaw.customTemperatureEnabled === "boolean") draft.models[card].customTemperatureEnabled = cardRaw.customTemperatureEnabled;
    if (typeof cardRaw.customMaxOutputTokensEnabled === "boolean") draft.models[card].customMaxOutputTokensEnabled = cardRaw.customMaxOutputTokensEnabled;
  }
  const customModels = obj.customModelOptions;
  if (Array.isArray(customModels)) {
    draft.customModelOptions = customModels.map((value) => String(value || "").trim()).filter(Boolean);
  }
  const customCapabilities = obj.customModelCapabilities;
  if (customCapabilities && typeof customCapabilities === "object") {
    for (const [rawName, rawCapability] of Object.entries(customCapabilities as Record<string, unknown>)) {
      const name = String(rawName || "").trim();
      if (!name || !rawCapability || typeof rawCapability !== "object") continue;
      const source = rawCapability as Record<string, unknown>;
      const capability: ModelRecommendation = {};
      if (typeof source.enableImage === "boolean") capability.enableImage = source.enableImage;
      if (typeof source.enableAudio === "boolean") capability.enableAudio = source.enableAudio;
      if (typeof source.enableVideo === "boolean") capability.enableVideo = source.enableVideo;
      if (typeof source.enableTools === "boolean") capability.enableTools = source.enableTools;
      if (typeof source.contextWindowTokens === "number" && Number.isFinite(source.contextWindowTokens)) {
        capability.contextWindowTokens = source.contextWindowTokens;
      }
      if (Object.keys(capability).length > 0) draft.customModelCapabilities[name] = capability;
    }
  }
  const lang = String(obj.uiLanguage || "");
  if (lang === "zh-CN" || lang === "zh-TW" || lang === "en-US") draft.uiLanguage = lang;
  const hotkey = String(obj.hotkey || "");
  if (hotkey) draft.hotkey = hotkey;
  const recordHotkey = String(obj.recordHotkey || "");
  if (recordHotkey) draft.recordHotkey = recordHotkey;
  return draft;
}

export function loadSimpleSetupDraft(): SimpleSetupDraft | null {
  try {
    const raw = localStorage.getItem(SIMPLE_SETUP_DRAFT_KEY);
    if (!raw) return null;
    return parseSimpleSetupDraft(JSON.parse(raw));
  } catch {
    return null;
  }
}

export function saveSimpleSetupDraft(draft: SimpleSetupDraft) {
  try {
    localStorage.setItem(SIMPLE_SETUP_DRAFT_KEY, JSON.stringify(draft));
  } catch {
    // 忽略草稿写入失败
  }
}

export function clearSimpleSetupDraft() {
  try {
    localStorage.removeItem(SIMPLE_SETUP_DRAFT_KEY);
  } catch {
    // 忽略
  }
}

export function findSimpleSetupConfig(config: AppConfig): ApiConfigItem | undefined {
  return (config.apiConfigs || []).find((api) => api.id.startsWith(`${SIMPLE_SETUP_PROVIDER_ID}::`));
}

/** 把已有配置里快速设置或首个可用文本模型回填到草稿，避免重新打开时丢地址和 Key。 */
export function hydrateSimpleSetupDraftFromConfig(draft: SimpleSetupDraft, config: AppConfig): void {
  const existing = findSimpleSetupConfig(config) || (config.apiConfigs || []).find(isUsableTextLlmConfig);
  if (!existing) return;
  draft.customBaseUrl = String(existing.baseUrl || "").trim();
  draft.customRequestFormat = existing.requestFormat;
  draft.apiKey = existing.apiKey;
  draft.models.quick.model = existing.model || "";
  draft.models.expert.model = existing.model || "";
  draft.models.quick.displayName = String(existing.displayName || "").trim();
  draft.models.expert.displayName = String(existing.displayName || "").trim();
}

export function isUsableTextLlmConfig(api: ApiConfigItem): boolean {
  return !!api.enableText
    && !["openai_stt", "mimo_asr", "openai_embedding", "openai_rerank", "gemini_embedding"].includes(api.requestFormat)
    && !!String(api.baseUrl || "").trim()
    && !!String(api.apiKey || "").trim()
    && !!String(api.model || "").trim();
}

/** 快速设置只需四项必填：地址、Key、快速模型、默认模型；协议始终有默认值。 */
export function isSimpleSetupDraftComplete(draft: SimpleSetupDraft): boolean {
  return !!String(draft.customBaseUrl || "").trim()
    && !!String(draft.apiKey || "").trim()
    && !!String(draft.models.quick.model || "").trim()
    && !!String(draft.models.expert.model || "").trim();
}

/**
 * 按草稿构建自定义供应商与模型端点。
 * 思考等级只由请求协议决定；模型能力取自动识别并缓存在草稿里的结果，两个槽位同模型时合并成一个端点。
 */
export function buildProviderAndEndpoints(
  draft: SimpleSetupDraft,
  providerName: string,
): ApiProviderConfigItem & { endpoints: ApiConfigItem[] } {
  const baseUrl = draft.customBaseUrl.trim();
  const apiKey = draft.apiKey.trim();
  const requestFormat = normalizeApiRequestFormat(draft.customRequestFormat);
  const reasoningEfforts = reasoningEffortsForRequestFormat(requestFormat);
  const enableText = requestFormat !== "openai_stt" && requestFormat !== "mimo_asr" && requestFormat !== "openai_embedding" && requestFormat !== "openai_rerank" && requestFormat !== "gemini_embedding";
  const configuredModelNames = [
    draft.models.quick.model.trim(),
    draft.models.expert.model.trim(),
  ].filter(Boolean);
  // 「获取并设置全部模型」拉到的全部模型都直接生成（模型定义 + 端点），保证两个槽位只做选择
  const cachedModelOptions = Array.from(new Set([
    ...draft.customModelOptions.map((name) => String(name || "").trim()).filter(Boolean),
    ...configuredModelNames,
  ]));
  const slotByModelName = new Map<string, ApiModelConfigItem>();
  for (const card of [draft.models.quick, draft.models.expert]) {
    const name = String(card.model || "").trim();
    if (name && !slotByModelName.has(name)) slotByModelName.set(name, card);
  }
  const models: ApiProviderConfigItem["models"] = cachedModelOptions.map((name) => {
    const slot = slotByModelName.get(name);
    const capability = draft.customModelCapabilities[name] || {};
    const contextWindowTokens = typeof capability.contextWindowTokens === "number"
      && Number.isFinite(capability.contextWindowTokens)
      ? Math.round(capability.contextWindowTokens)
      : 256000;
    return {
      model: name,
      displayName: String(slot?.displayName || "").trim() || undefined,
      deprecated: false,
      enableImage: capability.enableImage === true,
      enableAudio: capability.enableAudio === true,
      enableVideo: capability.enableVideo === true,
      enableTools: enableText && capability.enableTools !== false,
      reasoningEfforts: [...reasoningEfforts],
      temperature: 1,
      customTemperatureEnabled: false,
      contextWindowTokens,
      customMaxOutputTokensEnabled: false,
      maxOutputTokens: 4096,
    };
  });
  const provider: ApiProviderConfigItem = {
    id: SIMPLE_SETUP_PROVIDER_ID,
    name: providerName,
    deprecated: false,
    requestFormat,
    allowConcurrentRequests: true,
    maxConcurrentRequests: null,
    enableText,
    enableImage: models.some((model) => model.enableImage),
    enableAudio: models.some((model) => model.enableAudio === true),
    enableVideo: models.some((model) => model.enableVideo === true),
    enableTools: models.some((model) => model.enableTools),
    baseUrl,
    codexAuthMode: "read_local",
    codexLocalAuthPath: "~/.codex/auth.json",
    codexCustomUrl: "",
    codexCustomApiKey: "",
    codexOriginator: "codex-tui",
    codexResidencyRequirement: undefined,
    apiKeys: apiKey ? [apiKey] : [],
    keyCursor: 0,
    cachedModelOptions,
    models,
    failureRetryCount: 5,
    clientUserAgent: null,
  };
  const endpoints: ApiConfigItem[] = provider.models.map((model) => ({
    id: simpleSetupEndpointId(model.model),
    name: apiConfigDisplayName(provider.name, model.model, "medium"),
    requestFormat: provider.requestFormat,
    allowConcurrentRequests: true,
    maxConcurrentRequests: null,
    enableText: provider.enableText,
    enableImage: model.enableImage,
    enableAudio: model.enableAudio ?? provider.enableAudio,
    enableVideo: model.enableVideo ?? false,
    enableTools: model.enableTools,
    baseUrl: provider.baseUrl,
    apiKey,
    codexAuthMode: "read_local",
    codexLocalAuthPath: "~/.codex/auth.json",
    model: model.model,
    displayName: String(model.displayName || "").trim() || undefined,
    reasoningEfforts: [...reasoningEfforts],
    temperature: 1,
    customTemperatureEnabled: false,
    contextWindowTokens: model.contextWindowTokens,
    customMaxOutputTokensEnabled: false,
    maxOutputTokens: model.maxOutputTokens ?? 4096,
  }));
  return { ...provider, endpoints };
}

/** 把快速模型草稿写回整份配置；只替换快速供应商及其端点，其余配置原样保留。 */
export function applyLlmDraftToConfig(config: AppConfig, draft: SimpleSetupDraft, providerName: string): void {
  const { endpoints, ...provider } = buildProviderAndEndpoints(draft, providerName);
  config.apiProviders = [
    ...(config.apiProviders || []).filter((item) => item.id !== SIMPLE_SETUP_PROVIDER_ID),
    provider,
  ];
  config.apiConfigs = [
    ...(config.apiConfigs || []).filter((item) => !item.id.startsWith(`${SIMPLE_SETUP_PROVIDER_ID}::`)),
    ...endpoints,
  ];
  config.expertApiConfigId = simpleSetupEndpointId(draft.models.expert.model);
  config.toolReviewApiConfigId = simpleSetupEndpointId(draft.models.quick.model);
  // 多模态模型不再单独配置，默认不绑定，留给完整设置按需开启。
  config.visionApiConfigId = "";
}
