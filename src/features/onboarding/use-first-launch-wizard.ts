import { computed, reactive, ref } from "vue";
import { useI18n } from "vue-i18n";
import { i18n, normalizeLocale } from "../../i18n";
import { invokeTauri } from "../../services/tauri-api";
import type { AppConfig, PersonaProfile } from "../../types/app";
import { useAppTheme } from "../shell/composables/use-app-theme";
import type { ThemeModeKind } from "../shell/theme/theme-types";
import {
  defaultSimpleSetupDraft,
  hydrateSimpleSetupDraftFromConfig,
  isSimpleSetupDraftComplete,
  type SimpleSetupDraft,
} from "../config/quick-setup/quick-setup-provider";
import { useQuickModelSetup } from "../config/quick-setup/use-quick-model-setup";
import {
  FIRST_LAUNCH_ASSISTANT_FALLBACK,
  resolveOnboardingAssistantName,
} from "./first-launch";
import type { OnboardingPageDefinition } from "./onboarding-pages";
import {
  FirstLaunchInitializationError,
  submitFirstLaunchPage,
} from "./first-launch-service";

export type FirstLaunchPhase = "wizard" | "choices";

export interface FirstLaunchWizardOptions {
  config: AppConfig;
  personas: PersonaProfile[];
  assistantAgentId: string;
  userAlias: string;
  /** 待补页列表，由 FirstLaunchOnboarding 解析传入。 */
  pendingPages: OnboardingPageDefinition[];
  /** 原先没有可用聊天模型（完整首次运行）还是老用户单独补页。 */
  isFirstRun: boolean;
  buildConfigPayload: () => AppConfig;
  loadBootstrapSnapshot: () => Promise<boolean>;
  /** 单测可注入；运行态走 invokeTauri。 */
  invoke?: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
}

export function useFirstLaunchWizard(options: FirstLaunchWizardOptions) {
  const { t, locale } = useI18n();
  const { themeMode, setThemeMode } = useAppTheme();

  const pendingPages = Array.isArray(options.pendingPages) ? [...options.pendingPages] : [];
  const pageIndex = ref(0);
  const currentPage = computed<OnboardingPageDefinition | undefined>(() => pendingPages[pageIndex.value]);
  const isLastPage = computed(() => pageIndex.value >= pendingPages.length - 1);
  const phase = ref<FirstLaunchPhase>("wizard");
  const initializing = ref(false);
  const errorText = ref("");
  const statusText = ref("");
  /** 保存回执里的默认模型端点 id，供父级绑定到向导后新开的草稿。 */
  const savedDefaultModelId = ref("");

  const selectedThemeMode = ref<ThemeModeKind>(themeMode.value);
  const assistantName = ref(resolveOnboardingAssistantName(options.personas, options.assistantAgentId));
  const userAliasInput = ref(String(options.userAlias || "").trim() || t("archives.roleUser"));
  const memoryEnabled = ref(true);

  const draft = reactive<SimpleSetupDraft>(defaultSimpleSetupDraft());
  draft.uiLanguage = normalizeLocale(options.config.uiLanguage || "zh-CN");
  hydrateSimpleSetupDraftFromConfig(draft, options.config);

  const {
    showApiKey,
    refreshingCustomModels,
    modelConnectionTesting,
    modelConnectionResult,
    testModelConnection,
    refreshCustomModels,
    syncCustomModelCapabilities,
  } = useQuickModelSetup({ draft, errorText, statusText });

  const canAdvance = computed(() => (
    currentPage.value?.id !== "models" || isSimpleSetupDraftComplete(draft)
  ));
  const showModelIncompleteHint = computed(() => (
    currentPage.value?.id === "models" && !isSimpleSetupDraftComplete(draft)
  ));

  function previewLanguage(value: AppConfig["uiLanguage"]) {
    const lang = normalizeLocale(value);
    draft.uiLanguage = lang;
    options.config.uiLanguage = lang;
    locale.value = lang;
    i18n.global.locale.value = lang;
    if (typeof document !== "undefined") {
      document.documentElement.lang = lang;
    }
  }

  function previewTheme(mode: ThemeModeKind) {
    selectedThemeMode.value = mode;
    setThemeMode(mode);
  }

  async function goNext() {
    if (initializing.value) return;
    if (!canAdvance.value) {
      errorText.value = t("onboarding.errors.modelIncomplete");
      return;
    }
    errorText.value = "";
    statusText.value = "";
    const ok = await submit();
    if (!ok) return;
    if (pageIndex.value < pendingPages.length - 1) {
      pageIndex.value += 1;
    }
  }

  function goBack() {
    if (initializing.value) return;
    errorText.value = "";
    statusText.value = "";
    if (pageIndex.value > 0) {
      pageIndex.value -= 1;
    }
  }

  function snapshotDraft(): SimpleSetupDraft {
    return {
      ...draft,
      models: {
        quick: { ...draft.models.quick },
        expert: { ...draft.models.expert },
      },
      customModelOptions: [...draft.customModelOptions],
      customModelCapabilities: { ...draft.customModelCapabilities },
    };
  }

  async function submit(): Promise<boolean> {
    if (initializing.value) return false;
    const page = currentPage.value;
    if (!page) return false;
    if (page.id === "models" && !isSimpleSetupDraftComplete(draft)) {
      errorText.value = t("onboarding.errors.modelIncomplete");
      return false;
    }
    initializing.value = true;
    errorText.value = "";
    statusText.value = "";
    try {
      // 模型页保存前补齐能力识别结果，避免首次引导生成的模型能力全为关闭
      if (page.id === "models") {
        await syncCustomModelCapabilities();
      }
      const result = await submitFirstLaunchPage(
        page.id,
        {
          draft: snapshotDraft(),
          assistantName: assistantName.value,
          userAlias: userAliasInput.value,
          memoryEnabled: memoryEnabled.value,
          assistantAgentId: options.assistantAgentId,
        },
        {
          invoke: options.invoke || invokeTauri,
          buildConfigPayload: options.buildConfigPayload,
          loadBootstrapSnapshot: options.loadBootstrapSnapshot,
          providerName: t("simpleSetup.providerName"),
          fallbackAssistantName: FIRST_LAUNCH_ASSISTANT_FALLBACK,
          fallbackUserAlias: t("archives.roleUser"),
        },
      );
      savedDefaultModelId.value = String(result.config?.expertApiConfigId || "").trim();
      if (isLastPage.value && options.isFirstRun) {
        phase.value = "choices";
      }
      return true;
    } catch (error) {
      if (error instanceof FirstLaunchInitializationError) {
        errorText.value = t(`onboarding.errors.${error.code}`);
      } else {
        errorText.value = t("onboarding.errors.saveFailed", { error: String(error ?? "unknown") });
      }
      return false;
    } finally {
      initializing.value = false;
    }
  }

  return {
    pageIndex,
    pendingPages,
    currentPage,
    isLastPage,
    phase,
    initializing,
    errorText,
    statusText,
    savedDefaultModelId,
    selectedThemeMode,
    assistantName,
    userAliasInput,
    memoryEnabled,
    draft,
    showApiKey,
    refreshingCustomModels,
    modelConnectionTesting,
    modelConnectionResult,
    testModelConnection,
    refreshCustomModels,
    canAdvance,
    showModelIncompleteHint,
    previewLanguage,
    previewTheme,
    goNext,
    goBack,
    submit,
  };
}
