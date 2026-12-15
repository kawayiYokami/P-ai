import { onBeforeUnmount, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";
import { i18n, normalizeLocale } from "../../../i18n";
import { invokeTauri } from "../../../services/tauri-api";
import type { ApiConfigItem, ApiModelConfigItem, ApiProviderConfigItem, AppConfig, ChatSettings, ApiRequestFormat } from "../../../types/app";
import { useAppTheme } from "../../shell/composables/use-app-theme";
import { applyUiSizeScale } from "../../shell/composables/use-ui-size-appearance";
import { normalizeApiRequestFormat } from "../utils/api-request-format";
import { apiConfigDisplayName, reasoningEffortsForRequestFormat } from "../utils/api-config-display";
import { hasUsableTextLlm } from "./usable-text-llm";

export type SimpleModelCard = "quick" | "expert";

export interface SimpleSetupDraft {
  apiKey: string;
  customBaseUrl: string;
  /** 自定义供应商的 API 协议（requestFormat） */
  customRequestFormat: ApiRequestFormat;
  models: Record<SimpleModelCard, ApiModelConfigItem>;
  /** 刷新模型列表后拉到的候选模型 */
  customModelOptions: string[];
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
    uiLanguage: "zh-CN",
    hotkey: "Alt+·",
    recordHotkey: "CapsLock",
  };
}

function parseDraft(raw: unknown): SimpleSetupDraft | null {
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
    return parseDraft(JSON.parse(raw));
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

export function useSimpleSetup() {
  const { t, locale } = useI18n();
  const { restoreThemeFromStorage } = useAppTheme();

  const loading = ref(true);
  const saving = ref(false);
  const errorText = ref("");
  const statusText = ref("");
  const showApiKey = ref(false);
  const hotkeyCaptureTarget = ref<"summon" | "record" | null>(null);
  const hotkeyCaptureHint = ref(t("quickSetup.hotkeyHints.idle"));
  let hotkeyCaptureHandler: ((event: KeyboardEvent) => void) | null = null;

  const config = reactive<AppConfig>(defaultConfig());
  const chatSettings = reactive<ChatSettings>(defaultChatSettings());

  const draft = reactive<SimpleSetupDraft>(defaultSimpleSetupDraft());
  const hasDraft = ref(false);

  const languageOptions = [
    { value: "zh-CN" as const, label: t("quickSetup.languages.zhCN") },
    { value: "zh-TW" as const, label: t("quickSetup.languages.zhTW") },
    { value: "en-US" as const, label: t("quickSetup.languages.enUS") },
  ];

  function defaultConfig(): AppConfig {
    return {
      hotkey: "Alt+·",
      uiLanguage: "zh-CN",
      uiFont: "auto",
      codeFont: "auto",
      uiSizeScale: 100,
      webAccessPort: 8429,
      webAccessEnabled: true,
      webAccessPassword: "",
      recordHotkey: "CapsLock",
      recordBackgroundWakeEnabled: false,
      minRecordSeconds: 1,
      maxRecordSeconds: 60,
      llmRoundLogCapacity: 3,
      messageNotificationEnabled: true,
      messageNotificationSoundEnabled: false,
      desktopOperationNoticeEnabled: true,
      desktopOperateEnabled: true,
      expertApiConfigId: "",
      toolReviewApiConfigId: "",
      sttApiConfigId: "",
      sttAutoSend: false,
      shellWorkspaces: [],
      mcpServers: [],
      remoteImChannels: [],
      apiProviders: [],
      imageProviders: [],
      apiConfigs: [],
    };
  }

  function defaultChatSettings(): ChatSettings {
    return {
      assistantAgentId: "default-agent",
      userAlias: t("sidebar.quickSetupUserAlias"),
      pdfReadMode: "text",
      backgroundVoiceScreenshotKeywords: "",
      backgroundVoiceScreenshotMode: "desktop",
    };
  }

  function findSimpleSetupConfig() {
    return (config.apiConfigs || []).find((api) => api.id.startsWith(`${SIMPLE_SETUP_PROVIDER_ID}::`));
  }

  function isUsableTextLlmConfig(api: AppConfig["apiConfigs"][number]): boolean {
    return !!api.enableText
      && !["openai_stt", "mimo_asr", "openai_embedding", "openai_rerank", "gemini_embedding"].includes(api.requestFormat)
      && !!String(api.baseUrl || "").trim()
      && !!String(api.apiKey || "").trim()
      && !!String(api.model || "").trim();
  }

  function applySnapshot(snapshot: { config: AppConfig; chatSettings: ChatSettings }) {
    Object.assign(config, defaultConfig(), snapshot.config || {});
    config.uiSizeScale = applyUiSizeScale(config.uiSizeScale);
    Object.assign(chatSettings, defaultChatSettings(), snapshot.chatSettings || {});
    const existing = findSimpleSetupConfig() || (config.apiConfigs || []).find(isUsableTextLlmConfig);
    if (existing) {
      draft.customBaseUrl = String(existing.baseUrl || "").trim();
      draft.customRequestFormat = existing.requestFormat;
      draft.apiKey = existing.apiKey;
      draft.models.quick.model = existing.model || "";
      draft.models.expert.model = existing.model || "";
      draft.models.quick.displayName = String(existing.displayName || "").trim();
      draft.models.expert.displayName = String(existing.displayName || "").trim();
    }
    draft.hotkey = String(config.hotkey || "Alt+·").trim() || "Alt+·";
    draft.recordHotkey = String(config.recordHotkey || "CapsLock").trim() || "CapsLock";
    draft.uiLanguage = (config.uiLanguage === "zh-CN" || config.uiLanguage === "zh-TW" || config.uiLanguage === "en-US")
      ? config.uiLanguage
      : "zh-CN";
  }

  async function loadSnapshot() {
    try {
      restoreThemeFromStorage();
      const snapshot = await invokeTauri<{ config: AppConfig; chatSettings: ChatSettings }>("load_app_bootstrap_snapshot");
      applySnapshot(snapshot);
      const savedDraft = loadSimpleSetupDraft();
      if (savedDraft) {
        Object.assign(draft, savedDraft);
        hasDraft.value = true;
      }
      hotkeyCaptureHint.value = t("quickSetup.hotkeyHints.idle");
    } catch (error) {
      errorText.value = t("sidebar.quickSetupLoadFailed", { error: String(error ?? "unknown") });
    } finally {
      loading.value = false;
    }
  }

  const refreshingCustomModels = ref(false);
  const modelConnectionTesting = reactive<Record<SimpleModelCard, boolean>>({
    quick: false,
    expert: false,
  });
  const modelConnectionResult = reactive<Record<SimpleModelCard, {
    success: boolean;
    latencyMs?: number;
    error?: string;
  } | null>>({
    quick: null,
    expert: null,
  });

  async function testModelConnection(card: SimpleModelCard) {
    const baseUrl = draft.customBaseUrl.trim();
    const apiKey = draft.apiKey.trim();
    const model = String(draft.models[card].model || "").trim();

    if (!apiKey) {
      modelConnectionResult[card] = {
        success: false,
        error: t("simpleSetup.needKeyToTest"),
      };
      return;
    }
    if (!baseUrl) {
      modelConnectionResult[card] = {
        success: false,
        error: t("simpleSetup.needBaseUrlToTest"),
      };
      return;
    }
    if (!model) {
      modelConnectionResult[card] = {
        success: false,
        error: t("simpleSetup.needModelToTest"),
      };
      return;
    }

    modelConnectionTesting[card] = true;
    modelConnectionResult[card] = null;
    const startTime = performance.now();

    try {
      await invokeTauri<string>("quick_genai_chat", {
        input: {
          loginProvider: "",
          baseUrl,
          apiKey,
          requestFormat: normalizeApiRequestFormat(draft.customRequestFormat),
          model,
          prompt: t("sidebar.quickSetupTestPrompt"),
          providerId: null,
        },
      });

      modelConnectionResult[card] = {
        success: true,
        latencyMs: Math.max(1, Math.round(performance.now() - startTime)),
      };
    } catch (error) {
      modelConnectionResult[card] = {
        success: false,
        error: String(error ?? "unknown"),
      };
    } finally {
      modelConnectionTesting[card] = false;
    }
  }

  function resetHotkeyDefault(target: "summon" | "record") {
    if (target === "summon") {
      draft.hotkey = "Alt+·";
    } else {
      draft.recordHotkey = "CapsLock";
    }
  }

  async function refreshCustomModels() {
    const baseUrl = draft.customBaseUrl.trim();
    const apiKey = draft.apiKey.trim();
    if (!baseUrl || !apiKey) {
      errorText.value = t("simpleSetup.refreshModelsNeedKey");
      return;
    }
    refreshingCustomModels.value = true;
    errorText.value = "";
    statusText.value = "";
    try {
      const models = await invokeTauri<string[]>("refresh_models", {
        input: {
          baseUrl,
          apiKey,
          requestFormat: draft.customRequestFormat,
          providerId: null,
          codexAuthMode: "read_local",
          codexLocalAuthPath: "~/.codex/auth.json",
        },
      });
      draft.customModelOptions = (models || []).map((value) => String(value || "").trim()).filter(Boolean);
      statusText.value = t("simpleSetup.refreshModelsDone", { count: draft.customModelOptions.length });
    } catch (error) {
      errorText.value = t("simpleSetup.refreshModelsFailed", { error: String(error ?? "unknown") });
    } finally {
      refreshingCustomModels.value = false;
    }
  }

  function setUiLanguage(value: AppConfig["uiLanguage"]) {
    const lang = normalizeLocale(value);
    document.documentElement.lang = lang;
    draft.uiLanguage = lang;
    config.uiLanguage = lang;
    locale.value = lang;
    i18n.global.locale.value = lang;
    if (!hotkeyCaptureTarget.value) {
      hotkeyCaptureHint.value = t("quickSetup.hotkeyHints.idle");
    }
  }

  function buildProviderAndEndpoints(): ApiProviderConfigItem & { endpoints: ApiConfigItem[] } {
    const baseUrl = draft.customBaseUrl.trim();
    const apiKey = draft.apiKey.trim();
    const requestFormat = normalizeApiRequestFormat(draft.customRequestFormat);
    // 思考等级只由请求协议决定，不再按槽位手选。
    const reasoningEfforts = reasoningEffortsForRequestFormat(requestFormat);
    const enableText = requestFormat !== "openai_stt" && requestFormat !== "mimo_asr" && requestFormat !== "openai_embedding" && requestFormat !== "openai_rerank" && requestFormat !== "gemini_embedding";
    const configuredModelNames = [
      draft.models.quick.model.trim(),
      draft.models.expert.model.trim(),
    ].filter(Boolean);
    const cachedModelOptions = Array.from(new Set([...draft.customModelOptions, ...configuredModelNames]));
    // 一个模型名一条配置：两个槽位选到同一模型时合并成同一条
    const models: ApiProviderConfigItem["models"] = [];
    const modelByName = new Map<string, ApiModelConfigItem>();
    const pushSlotModel = (card: ApiModelConfigItem) => {
      const name = String(card.model || "").trim();
      if (!name) return;
      if (modelByName.has(name)) return;
      const model: ApiModelConfigItem = {
        model: name,
        displayName: String(card.displayName || "").trim() || undefined,
        deprecated: false,
        enableImage: false,
        enableAudio: false,
        enableVideo: false,
        enableTools: enableText,
        reasoningEfforts: [...reasoningEfforts],
        temperature: 1,
        customTemperatureEnabled: false,
        contextWindowTokens: 256000,
        customMaxOutputTokensEnabled: false,
        maxOutputTokens: 4096,
      };
      modelByName.set(name, model);
      models.push(model);
    };
    pushSlotModel(draft.models.quick);
    pushSlotModel(draft.models.expert);
    const provider: ApiProviderConfigItem = {
      id: SIMPLE_SETUP_PROVIDER_ID,
      name: t("simpleSetup.providerName"),
      deprecated: false,
      requestFormat,
      allowConcurrentRequests: true,
      maxConcurrentRequests: null,
      enableText,
      enableImage: false,
      enableAudio: false,
      enableVideo: false,
      enableTools: enableText,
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
      contextWindowTokens: 256000,
      customMaxOutputTokensEnabled: false,
      maxOutputTokens: 4096,
    }));
    return { ...provider, endpoints };
  }

  function applyLlmDraft() {
    const { endpoints } = buildProviderAndEndpoints();
    config.apiProviders = [
      ...(config.apiProviders || []).filter((item) => item.id !== SIMPLE_SETUP_PROVIDER_ID),
      buildProviderAndEndpoints(),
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

  async function saveChatSettingsOnly() {
    const saved = await invokeTauri<ChatSettings>("patch_chat_settings", {
      input: {
        assistantAgentId: chatSettings.assistantAgentId,
        userAlias: chatSettings.userAlias,
      },
    });
    Object.assign(chatSettings, saved);
  }

  async function saveConfigOnly() {
    try {
      const result = await invokeTauri<{ config: AppConfig }>("save_config", { config: { ...config } });
      Object.assign(config, result.config);
    } catch (error) {
      throw new Error(t("sidebar.quickSetupSaveFailed", { error: String(error ?? "unknown") }));
    }
  }

  async function saveAll() {
    if (saving.value) return;
    const quickModel = draft.models.quick.model.trim();
    const expertModel = draft.models.expert.model.trim();
    const apiKey = draft.apiKey.trim();
    const baseUrl = draft.customBaseUrl.trim();
    if (!baseUrl || !apiKey || !quickModel || !expertModel) {
      errorText.value = t("sidebar.quickSetupLlmRequired");
      return;
    }
    saving.value = true;
    errorText.value = "";
    statusText.value = "";
    try {
      config.hotkey = draft.hotkey.trim() || "Alt+·";
      config.recordHotkey = draft.recordHotkey.trim() || "CapsLock";
      config.uiLanguage = draft.uiLanguage;
      applyLlmDraft();
      await saveChatSettingsOnly();
      await saveConfigOnly();
      if (!hasUsableTextLlm(config)) {
        throw new Error(t("sidebar.quickSetupNoLlmDetected"));
      }
      clearSimpleSetupDraft();
      hasDraft.value = false;
      statusText.value = t("status.saved");
    } catch (error) {
      errorText.value = String(error ?? "unknown");
    } finally {
      saving.value = false;
    }
  }

  function startHotkeyCapture(target: "summon" | "record") {
    stopHotkeyCapture();
    hotkeyCaptureTarget.value = target;
    hotkeyCaptureHint.value = t("quickSetup.hotkeyHints.recording");
    hotkeyCaptureHandler = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === "Escape") {
        if (target === "record") {
          draft.recordHotkey = "";
          hotkeyCaptureHint.value = t("quickSetup.hotkeyHints.cleared");
          stopHotkeyCapture();
          return;
        }
        hotkeyCaptureHint.value = t("quickSetup.hotkeyHints.cancelled");
        stopHotkeyCapture();
        return;
      }
      const combo = keyboardEventToHotkey(event, target === "summon");
      if (!combo) {
        hotkeyCaptureHint.value = target === "summon"
          ? t("quickSetup.hotkeyHints.summonNeedsModifier")
          : t("quickSetup.hotkeyHints.unrecognized");
        return;
      }
      if (target === "summon") draft.hotkey = combo;
      else draft.recordHotkey = combo;
      hotkeyCaptureHint.value = t("quickSetup.hotkeyHints.recorded", { combo });
      stopHotkeyCapture();
    };
    window.addEventListener("keydown", hotkeyCaptureHandler, true);
  }

  function stopHotkeyCapture() {
    if (hotkeyCaptureHandler) {
      window.removeEventListener("keydown", hotkeyCaptureHandler, true);
      hotkeyCaptureHandler = null;
    }
    hotkeyCaptureTarget.value = null;
  }

  onBeforeUnmount(() => stopHotkeyCapture());

  return {
    loading,
    saving,
    errorText,
    statusText,
    showApiKey,
    hotkeyCaptureTarget,
    hotkeyCaptureHint,
    config,
    chatSettings,
    draft,
    hasDraft,
    languageOptions,
    refreshingCustomModels,
    modelConnectionTesting,
    modelConnectionResult,
    testModelConnection,
    resetHotkeyDefault,
    loadSnapshot,
    refreshCustomModels,
    setUiLanguage,
    startHotkeyCapture,
    stopHotkeyCapture,
    saveAll,
    saveSimpleSetupDraft,
  };
}

function keyboardEventToHotkey(event: KeyboardEvent, requireModifier: boolean): string {
  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push("Ctrl");
  if (event.altKey) modifiers.push("Alt");
  if (event.shiftKey) modifiers.push("Shift");
  if (event.metaKey) modifiers.push("Meta");
  const raw = event.key;
  const lower = raw.toLowerCase();
  const modifierOnly: Record<string, string> = { control: "Ctrl", alt: "Alt", shift: "Shift", meta: "Meta" };
  if (modifierOnly[lower]) return requireModifier ? "" : modifierOnly[lower];
  const main = lower === " " ? "Space" : lower === "`" ? "·" : raw.length === 1 ? raw.toUpperCase() : raw;
  if (requireModifier && modifiers.length === 0) return "";
  return [...modifiers, main].join("+");
}
