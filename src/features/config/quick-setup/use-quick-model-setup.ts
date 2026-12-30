import { reactive, ref, type Ref } from "vue";
import { useI18n } from "vue-i18n";
import { invokeTauri } from "../../../services/tauri-api";
import { normalizeApiRequestFormat } from "../utils/api-request-format";
import { loadModelMetadata, modelRecommendation, refreshModelCatalog, type ModelMetadata } from "../utils/model-catalog";
import {
  SIMPLE_MODEL_CARDS,
  type SimpleModelCard,
  type SimpleSetupDraft,
} from "./quick-setup-provider";

export interface QuickModelConnectionResult {
  success: boolean;
  latencyMs?: number;
  error?: string;
}

/**
 * 快速模型表单的共享行为：API Key 显隐、刷新模型候选、逐模型连通性测试。
 * 快速设置页与首次启动向导共用这一份状态与请求逻辑。
 */
export function useQuickModelSetup(options: {
  draft: SimpleSetupDraft;
  errorText: Ref<string>;
  statusText: Ref<string>;
}) {
  const { draft, errorText, statusText } = options;
  const { t } = useI18n();

  const showApiKey = ref(false);
  const refreshingCustomModels = ref(false);
  const modelConnectionTesting = reactive<Record<SimpleModelCard, boolean>>({
    quick: false,
    expert: false,
  });
  const modelConnectionResult = reactive<Record<SimpleModelCard, QuickModelConnectionResult | null>>({
    quick: null,
    expert: null,
  });

  function cacheRecommendations(metadata: Map<string, ModelMetadata>) {
    for (const [name, capability] of metadata) {
      if (capability.metadataFound) draft.customModelCapabilities[name] = modelRecommendation(capability);
    }
  }

  async function syncCustomModelCapabilities() {
    const baseUrl = draft.customBaseUrl.trim();
    const requestFormat = normalizeApiRequestFormat(draft.customRequestFormat);
    const missing = [...new Set(draft.customModelOptions.filter((name) => !draft.customModelCapabilities[name]))];
    if (baseUrl && missing.length) cacheRecommendations(await loadModelMetadata({ baseUrl, requestFormat }, missing));
  }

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
      const { names: fetchedModels, metadata } = await refreshModelCatalog({
        baseUrl, apiKey, requestFormat: normalizeApiRequestFormat(draft.customRequestFormat),
        providerId: null, codexAuthMode: "read_local", codexLocalAuthPath: "~/.codex/auth.json",
      });
      draft.customModelCapabilities = {};
      cacheRecommendations(metadata);
      draft.customModelOptions = fetchedModels;
      // 获取即设置：槽位为空或已不在列表里的模型，用列表首个模型补上；已有且仍在列表里的选择保留
      const fallbackModel = fetchedModels[0] || "";
      if (fallbackModel) {
        for (const card of SIMPLE_MODEL_CARDS) {
          const current = String(draft.models[card].model || "").trim();
          if (!current || !fetchedModels.includes(current)) {
            draft.models[card].model = fallbackModel;
          }
        }
      }
      statusText.value = t("simpleSetup.refreshModelsDone", { count: fetchedModels.length });
    } catch (error) {
      errorText.value = t("simpleSetup.refreshModelsFailed", { error: String(error ?? "unknown") });
    } finally {
      refreshingCustomModels.value = false;
    }
  }

  return {
    showApiKey,
    refreshingCustomModels,
    modelConnectionTesting,
    modelConnectionResult,
    testModelConnection,
    refreshCustomModels,
    syncCustomModelCapabilities,
  };
}
