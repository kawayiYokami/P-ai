import type { Ref } from "vue";
import { applyUiSizeScale } from "../../shell/composables/use-ui-size-appearance";
import type { AppConfig, PersonaProfile } from "../../../types/app";
import {
  normalizeImageGenerationModelId,
  normalizeImageGenerationProviders,
} from "../utils/image-generation-config";

type RuntimeNumberNormalizer = (
  minValue: unknown,
  maxValue: unknown,
  fallback?: { minRecordSeconds?: number; maxRecordSeconds?: number },
) => { minRecordSeconds: number; maxRecordSeconds: number };

function normalizeWebAccessPort(value: unknown): number {
  const parsed = Math.round(Number(value));
  if (Number.isFinite(parsed) && parsed >= 1024 && parsed <= 65535) {
    return parsed;
  }
  return 8429;
}

/**
 * `applyConfigBootstrapUpdate` 实际处理的 `AppConfig` 字段清单。
 *
 * 与 `types/app.ts` 里 `AppConfig` 的字段集合必须完全一致：守护测试
 * （use-config-bootstrap-sync.test.ts）会把两边做差集，多出或漏掉任何一个字段就让测试失败，
 * 并报错指名是哪个字段。给 AppConfig 加字段时，必须同时在这里登记并在同步函数里加分支。
 */
export const CONFIG_BOOTSTRAP_SYNC_FIELDS = [
  "hotkey",
  "uiLanguage",
  "uiFont",
  "codeFont",
  "uiSizeScale",
  "webAccessPort",
  "webAccessEnabled",
  "webAccessPassword",
  "githubUpdateMethod",
  "skippedGithubUpdateVersion",
  "recordHotkey",
  "recordBackgroundWakeEnabled",
  "minRecordSeconds",
  "maxRecordSeconds",
  "toolMaxIterations",
  "llmRoundLogCapacity",
  "messageNotificationEnabled",
  "messageNotificationSoundEnabled",
  "desktopOperationNoticeEnabled",
  "desktopOperateEnabled",
  "expertApiConfigId",
  "visionApiConfigId",
  "imageGenerationModelId",
  "imageToVideoModelId",
  "toolReviewApiConfigId",
  "sttApiConfigId",
  "sttAutoSend",
  "terminalShellKind",
  "pythonExecutorPath",
  "simpleSetupMode",
  "onboardingCompletedPages",
  "shellWorkspaces",
  "mcpServers",
  "remoteImChannels",
  "searchEngines",
  "searchMode",
  "providerNonStreamBaseUrls",
  "apiProviders",
  "imageProviders",
  "apiConfigs",
] as const;

function normalizeBootstrapLlmRoundLogCapacity(value: unknown): 1 | 3 | 10 {
  const numeric = Math.round(Number(value));
  if (numeric === 1 || numeric === 3 || numeric === 10) return numeric;
  if (!Number.isFinite(numeric) || numeric <= 0) return 3;
  if (numeric < 3) return 1;
  if (numeric < 10) return 3;
  return 10;
}

function normalizeBootstrapUiLanguage(value: unknown): AppConfig["uiLanguage"] | null {
  return value === "zh-CN" || value === "en-US" || value === "zh-TW" ? value : null;
}

export function applyConversationApiBootstrapUpdate(bindings: {
  config: AppConfig;
}, payload: Record<string, unknown>) {
  bindings.config.expertApiConfigId = String(payload.expertApiConfigId ?? "").trim();
  bindings.config.visionApiConfigId = payload.visionApiConfigId as string | undefined;
  bindings.config.toolReviewApiConfigId = payload.toolReviewApiConfigId as string | undefined;
  bindings.config.sttApiConfigId = payload.sttApiConfigId as string | undefined;
  if ("sttAutoSend" in payload) bindings.config.sttAutoSend = !!payload.sttAutoSend;
}

export function applyChatSettingsBootstrapUpdate(bindings: {
  assistantAgentId: Ref<string>;
  personaEditorId: Ref<string>;
  userAlias: Ref<string>;
  selectedPdfReadMode: Ref<"text" | "image">;
  backgroundVoiceScreenshotKeywords: Ref<string>;
  backgroundVoiceScreenshotMode: Ref<"desktop" | "focused_window">;
}, payload: Record<string, unknown>) {
  if ("assistantAgentId" in payload) {
    const nextAgentId = String(payload.assistantAgentId ?? "").trim();
    bindings.assistantAgentId.value = nextAgentId;
    if (bindings.personaEditorId.value !== nextAgentId) bindings.personaEditorId.value = nextAgentId;
  }
  if ("userAlias" in payload) bindings.userAlias.value = String(payload.userAlias ?? "");
  if (payload.pdfReadMode === "text" || payload.pdfReadMode === "image") {
    bindings.selectedPdfReadMode.value = payload.pdfReadMode;
  }
  if ("backgroundVoiceScreenshotKeywords" in payload) {
    bindings.backgroundVoiceScreenshotKeywords.value = String(payload.backgroundVoiceScreenshotKeywords ?? "");
  }
  if (payload.backgroundVoiceScreenshotMode === "desktop" || payload.backgroundVoiceScreenshotMode === "focused_window") {
    bindings.backgroundVoiceScreenshotMode.value = payload.backgroundVoiceScreenshotMode;
  }
}

export function applyConfigBootstrapUpdate(bindings: {
  config: AppConfig;
  createApiConfig: (id: string) => AppConfig["apiConfigs"][number];
  buildConfigSnapshotJson: () => string;
  lastSavedConfigJson: Ref<string>;
  normalizeUiSizeScale: (value: unknown) => AppConfig["uiSizeScale"];
  updateGithubUpdateMethod: (value: unknown) => void;
  normalizeRuntimeConfigNumbers?: RuntimeNumberNormalizer;
}, payload: Record<string, unknown>) {
  if (!payload || typeof payload !== "object") return;
  if ("hotkey" in payload) bindings.config.hotkey = String(payload.hotkey ?? "").trim();
  if ("uiLanguage" in payload) {
    const language = normalizeBootstrapUiLanguage(payload.uiLanguage);
    if (language) bindings.config.uiLanguage = language;
  }
  if ("uiFont" in payload) bindings.config.uiFont = String(payload.uiFont ?? "");
  if ("codeFont" in payload) bindings.config.codeFont = String(payload.codeFont ?? "");
  if ("uiSizeScale" in payload) {
    bindings.config.uiSizeScale = bindings.normalizeUiSizeScale(payload.uiSizeScale);
    applyUiSizeScale(bindings.config.uiSizeScale);
  }
  if ("webAccessPort" in payload) bindings.config.webAccessPort = normalizeWebAccessPort(payload.webAccessPort);
  if ("webAccessEnabled" in payload) bindings.config.webAccessEnabled = payload.webAccessEnabled !== false;
  if ("webAccessPassword" in payload) bindings.config.webAccessPassword = String(payload.webAccessPassword || "").trim();
  if ("githubUpdateMethod" in payload) bindings.updateGithubUpdateMethod(payload.githubUpdateMethod);
  if ("skippedGithubUpdateVersion" in payload) {
    bindings.config.skippedGithubUpdateVersion = String(payload.skippedGithubUpdateVersion ?? "").trim();
  }
  if ("recordHotkey" in payload) bindings.config.recordHotkey = String(payload.recordHotkey ?? "");
  if ("recordBackgroundWakeEnabled" in payload) bindings.config.recordBackgroundWakeEnabled = !!payload.recordBackgroundWakeEnabled;
  if (bindings.normalizeRuntimeConfigNumbers && ("minRecordSeconds" in payload || "maxRecordSeconds" in payload)) {
    const normalized = bindings.normalizeRuntimeConfigNumbers(
      "minRecordSeconds" in payload ? payload.minRecordSeconds : bindings.config.minRecordSeconds,
      "maxRecordSeconds" in payload ? payload.maxRecordSeconds : bindings.config.maxRecordSeconds,
      {
        minRecordSeconds: bindings.config.minRecordSeconds,
        maxRecordSeconds: bindings.config.maxRecordSeconds,
      },
    );
    bindings.config.minRecordSeconds = normalized.minRecordSeconds;
    bindings.config.maxRecordSeconds = normalized.maxRecordSeconds;
  }
  if ("toolMaxIterations" in payload) {
    const parsed = Math.round(Number(payload.toolMaxIterations));
    if (Number.isFinite(parsed)) {
      bindings.config.toolMaxIterations = Math.min(100, Math.max(1, parsed));
    }
  }
  if ("llmRoundLogCapacity" in payload) {
    bindings.config.llmRoundLogCapacity = normalizeBootstrapLlmRoundLogCapacity(payload.llmRoundLogCapacity);
  }
  if ("messageNotificationEnabled" in payload) {
    bindings.config.messageNotificationEnabled = payload.messageNotificationEnabled !== false;
  }
  if ("messageNotificationSoundEnabled" in payload) {
    bindings.config.messageNotificationSoundEnabled = payload.messageNotificationSoundEnabled === true;
  }
  if ("desktopOperationNoticeEnabled" in payload) {
    bindings.config.desktopOperationNoticeEnabled = payload.desktopOperationNoticeEnabled !== false;
  }
  if ("desktopOperateEnabled" in payload) {
    bindings.config.desktopOperateEnabled = payload.desktopOperateEnabled !== false;
  }
  if ("expertApiConfigId" in payload) bindings.config.expertApiConfigId = String(payload.expertApiConfigId ?? "").trim();
  if ("visionApiConfigId" in payload) bindings.config.visionApiConfigId = payload.visionApiConfigId as string | undefined;
  if ("imageProviders" in payload) {
    bindings.config.imageProviders = normalizeImageGenerationProviders(payload.imageProviders);
  }
  if ("imageGenerationModelId" in payload || "imageProviders" in payload) {
    bindings.config.imageGenerationModelId = normalizeImageGenerationModelId(
      "imageGenerationModelId" in payload
        ? payload.imageGenerationModelId
        : bindings.config.imageGenerationModelId,
      bindings.config.imageProviders,
    );
  }
  if ("imageToVideoModelId" in payload || "imageProviders" in payload) {
    bindings.config.imageToVideoModelId = normalizeImageGenerationModelId(
      "imageToVideoModelId" in payload
        ? payload.imageToVideoModelId
        : bindings.config.imageToVideoModelId,
      bindings.config.imageProviders,
    );
  }
  if ("toolReviewApiConfigId" in payload) bindings.config.toolReviewApiConfigId = payload.toolReviewApiConfigId as string | undefined;
  if ("sttApiConfigId" in payload) bindings.config.sttApiConfigId = payload.sttApiConfigId as string | undefined;
  if ("sttAutoSend" in payload) bindings.config.sttAutoSend = !!payload.sttAutoSend;
  if ("terminalShellKind" in payload) bindings.config.terminalShellKind = String(payload.terminalShellKind ?? "");
  if ("pythonExecutorPath" in payload) bindings.config.pythonExecutorPath = String(payload.pythonExecutorPath ?? "");
  if ("simpleSetupMode" in payload) bindings.config.simpleSetupMode = !!payload.simpleSetupMode;
  if ("onboardingCompletedPages" in payload) {
    bindings.config.onboardingCompletedPages = Array.isArray(payload.onboardingCompletedPages)
      ? payload.onboardingCompletedPages
          .map((item: unknown) => String(item ?? "").trim())
          .filter(Boolean)
      : [];
  }
  if ("shellWorkspaces" in payload) {
    bindings.config.shellWorkspaces = Array.isArray(payload.shellWorkspaces)
      ? payload.shellWorkspaces.map((item: any) => ({ ...(item || {}) }))
      : [];
  }
  if ("mcpServers" in payload) {
    bindings.config.mcpServers = Array.isArray(payload.mcpServers)
      ? payload.mcpServers.map((item: any) => ({
        ...(item || {}),
        toolPolicies: Array.isArray(item?.toolPolicies)
          ? item.toolPolicies.map((policy: any) => ({ ...(policy || {}) }))
          : item?.toolPolicies,
        cachedTools: Array.isArray(item?.cachedTools)
          ? item.cachedTools.map((tool: any) => ({ ...(tool || {}) }))
          : item?.cachedTools,
      }))
      : [];
  }
  if ("remoteImChannels" in payload) {
    bindings.config.remoteImChannels = Array.isArray(payload.remoteImChannels)
      ? payload.remoteImChannels.map((item: any) => ({
        ...(item || {}),
        credentials: { ...((item?.credentials || {}) as Record<string, unknown>) },
      }))
      : [];
  }
  if ("searchEngines" in payload) {
    // 密钥是打码形态：与初始加载同一口径，后端按掩码对齐旧值时能沿用磁盘上的真密钥。
    bindings.config.searchEngines = Array.isArray(payload.searchEngines)
      ? payload.searchEngines.map((entry: any) => ({
        id: String(entry?.id || "").trim(),
        apiKeys: (Array.isArray(entry?.apiKeys) ? entry.apiKeys : []).map((key: unknown) => String(key || "")),
      }))
      : [];
  }
  if ("searchMode" in payload) {
    const mode = payload.searchMode as { mode?: unknown; engineId?: unknown } | null;
    bindings.config.searchMode = mode?.mode === "fixed"
      ? { mode: "fixed", engineId: String(mode.engineId || "").trim() }
      : { mode: "auto" };
  }
  if ("providerNonStreamBaseUrls" in payload) {
    const seen = new Set<string>();
    bindings.config.providerNonStreamBaseUrls = (Array.isArray(payload.providerNonStreamBaseUrls)
      ? payload.providerNonStreamBaseUrls
      : []
    )
      .map((item: unknown) => String(item || "").trim())
      .filter((item) => {
        if (!item || seen.has(item)) return false;
        seen.add(item);
        return true;
      });
  }
  if ("apiProviders" in payload) {
    bindings.config.apiProviders = Array.isArray(payload.apiProviders)
      ? payload.apiProviders.map((provider: any) => ({
        ...provider,
        deprecated: !!provider.deprecated,
        apiKeys: Array.isArray(provider.apiKeys) ? [...provider.apiKeys] : [],
        cachedModelOptions: Array.isArray(provider.cachedModelOptions) ? [...provider.cachedModelOptions] : [],
        models: Array.isArray(provider.models) ? provider.models.map((model: any) => ({ ...model, deprecated: !!model.deprecated })) : [],
        tools: Array.isArray(provider.tools)
          ? provider.tools.map((tool: any) => ({
            ...tool,
            args: Array.isArray(tool.args) ? [...tool.args] : [],
            values: { ...((tool.values || {}) as Record<string, unknown>) },
          }))
          : [],
      }))
      : [];
  }
  // apiConfigs 是 apiProviders 的派生展开：只有 payload 真带了非空列表时才覆盖。
  // 空数组或缺失多半是裁剪后的残缺载荷，无条件 splice 会把本窗口的模型列表刷成
  // 一条默认配置，看起来就跟「配置没更新」一模一样——保持现状，不要动。
  if ("apiConfigs" in payload && Array.isArray(payload.apiConfigs) && payload.apiConfigs.length > 0) {
    bindings.config.apiConfigs.splice(
      0,
      bindings.config.apiConfigs.length,
      ...payload.apiConfigs.map((item: any) => ({
        ...item,
        tools: Array.isArray(item.tools)
          ? item.tools.map((tool: any) => ({
            ...tool,
            args: Array.isArray(tool.args) ? [...tool.args] : [],
            values: { ...((tool.values || {}) as Record<string, unknown>) },
          }))
          : [],
      })),
    );
  }
  bindings.lastSavedConfigJson.value = bindings.buildConfigSnapshotJson();
}

export type AgentAvatarGeneratedPayload = {
  agentId?: string;
  ok?: boolean;
  path?: string;
  updatedAt?: string;
  error?: string;
  /** 失败事件才带：chat 表示招募时触发，config 表示保存人格时触发。成功事件不带，两个窗口都要换图。 */
  origin?: string;
};

/**
 * 这次头像事件该不该由当前窗口处理。
 *
 * 失败只该弹在触发它的那个窗口（招募人格在 chat、保存人格在 config），
 * 成功则两个窗口都要处理，好让图当场换掉。
 * 后端没带 origin 时按兼容处理——宁可多处理一次，也不要漏掉状态更新。
 */
export function shouldApplyAvatarGenerated(
  payload: AgentAvatarGeneratedPayload | null | undefined,
  host: "chat" | "config",
): boolean {
  if (payload?.ok !== false) return true;
  const origin = String(payload?.origin || "").trim();
  if (!origin) return true;
  return origin === host;
}

/**
 * 应用一次头像生成结果（后端 `persona.avatarGenerated` 事件）。
 * 成功：把人像路径写回人格列表并预热缓存，窗口里的图当场换掉，不用等下次 loadPersonas。
 * 失败：只写 avatarError 状态。
 *
 * TODO 等「切换快速模型」弹窗组件定稿后接到 onFailed 上（招募人格从 chatview 弹、
 * 保存人格从 configview 弹）。在组件定稿前不要在这里写 toast 或 setStatus。
 */
export function applyAgentAvatarGeneratedUpdate(
  bindings: {
    personas: Ref<PersonaProfile[]>;
    avatarError: Ref<string>;
    ensureAvatarCached: (path?: string, updatedAt?: string) => Promise<void>;
    onFailed?: (info: { agentId: string; error: string }) => void;
  },
  payload: AgentAvatarGeneratedPayload | null | undefined,
): void {
  const agentId = String(payload?.agentId || "").trim();
  if (!agentId) return;
  if (payload?.ok === false) {
    const error = String(payload?.error || "").trim() || "unknown";
    // 原始错误不再写进 avatarError：那段会印在人格编辑页头像下面，改成卡片承载。
    bindings.onFailed?.({ agentId, error });
    return;
  }
  const path = String(payload?.path || "").trim();
  if (!path) return;
  const updatedAt = String(payload?.updatedAt || "").trim();
  bindings.avatarError.value = "";
  const index = bindings.personas.value.findIndex((item) => item.id === agentId);
  if (index >= 0) {
    bindings.personas.value[index].avatarPath = path;
    bindings.personas.value[index].avatarUpdatedAt = updatedAt || new Date().toISOString();
  }
  void bindings.ensureAvatarCached(path, updatedAt || undefined).catch(() => {});
}
