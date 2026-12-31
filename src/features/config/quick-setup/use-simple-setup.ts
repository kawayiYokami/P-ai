import { copyRedaction } from "../types/redaction";
import { onBeforeUnmount, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";
import { i18n, normalizeLocale } from "../../../i18n";
import { invokeTauri } from "../../../services/tauri-api";
import type { AppConfig, ChatSettings } from "../../../types/app";
import { useAppTheme } from "../../shell/composables/use-app-theme";
import { hasUsableTextLlm } from "./usable-text-llm";
import {
  applyLlmDraftToConfig,
  clearSimpleSetupDraft,
  defaultSimpleSetupDraft,
  hydrateSimpleSetupDraftFromConfig,
  isSimpleSetupDraftComplete,
  loadSimpleSetupDraft,
  saveSimpleSetupDraft,
  type SimpleSetupDraft,
} from "./quick-setup-provider";
import { useQuickModelSetup } from "./use-quick-model-setup";

export {
  SIMPLE_MODEL_CARDS,
  SIMPLE_SETUP_DRAFT_KEY,
  SIMPLE_SETUP_PROVIDER_ID,
  buildProviderAndEndpoints,
  clearSimpleSetupDraft,
  createDraftModelCard,
  defaultSimpleSetupDraft,
  loadSimpleSetupDraft,
  parseSimpleSetupDraft,
  saveSimpleSetupDraft,
  simpleSetupEndpointId,
  simpleSetupProtocolOptions,
} from "./quick-setup-provider";
export type { SimpleModelCard, SimpleSetupDraft } from "./quick-setup-provider";

export function useSimpleSetup() {
  const { t, locale } = useI18n();
  const { restoreThemeFromStorage } = useAppTheme();

  const loading = ref(true);
  const saving = ref(false);
  const errorText = ref("");
  const statusText = ref("");
  const hotkeyCaptureTarget = ref<"summon" | "record" | null>(null);
  const hotkeyCaptureHint = ref(t("quickSetup.hotkeyHints.idle"));
  let hotkeyCaptureHandler: ((event: KeyboardEvent) => void) | null = null;

  const config = reactive<AppConfig>(defaultConfig());
  const chatSettings = reactive<ChatSettings>(defaultChatSettings());

  const draft = reactive<SimpleSetupDraft>(defaultSimpleSetupDraft());
  const hasDraft = ref(false);

  const {
    showApiKey,
    refreshingCustomModels,
    modelConnectionTesting,
    modelConnectionResult,
    testModelConnection,
    refreshCustomModels,
    syncCustomModelCapabilities,
  } = useQuickModelSetup({ draft, errorText, statusText });

  const languageOptions = [
    { value: "zh-CN" as const, label: t("quickSetup.languages.zhCN") },
    { value: "zh-TW" as const, label: t("quickSetup.languages.zhTW") },
    { value: "en-US" as const, label: t("quickSetup.languages.enUS") },
  ];

  function defaultConfig(): AppConfig {
    return {
      hotkey: "Alt+·",
      redaction: copyRedaction(),
      uiLanguage: "zh-CN",
      uiFont: "auto",
      codeFont: "auto",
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

  function applySnapshot(snapshot: { config: AppConfig; chatSettings: ChatSettings }) {
    Object.assign(config, defaultConfig(), snapshot.config || {});
    Object.assign(chatSettings, defaultChatSettings(), snapshot.chatSettings || {});
    hydrateSimpleSetupDraftFromConfig(draft, config);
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

  function resetHotkeyDefault(target: "summon" | "record") {
    if (target === "summon") {
      draft.hotkey = "Alt+·";
    } else {
      draft.recordHotkey = "CapsLock";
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
    if (!isSimpleSetupDraftComplete(draft)) {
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
      // 老草稿或未刷新过能力的候选模型，保存前补齐能力识别结果
      await syncCustomModelCapabilities();
      applyLlmDraftToConfig(config, draft, t("simpleSetup.providerName"));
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
