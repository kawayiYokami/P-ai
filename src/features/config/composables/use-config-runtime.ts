import type { ComputedRef, Ref } from "vue";
import { watch } from "vue";
import { invokeTauri, syncTransportTrayIcon } from "../../../services/tauri-api";
import type {
  ApiConfigItem,
  ApiProviderConfigItem,
  PersonaProfile,
  ToolLoadStatus,
} from "../../../types/app";

type TrFn = (key: string, params?: Record<string, unknown>) => string;

type UseConfigRuntimeOptions = {
  t: TrFn;
  setStatus: (text: string, tone?: "default" | "error" | "success") => void;
  setStatusError: (key: string, error: unknown) => void;
  personas: Ref<PersonaProfile[]>;
  assistantAgentId: Ref<string>;
  toolAgentId: Readonly<Ref<string>>;
  avatarSaving: Ref<boolean>;
  avatarError: Ref<string>;
  selectedApiConfig: ComputedRef<ApiConfigItem | null>;
  selectedApiProvider: ComputedRef<ApiProviderConfigItem | null>;
  refreshingModels: Ref<boolean>;
  modelRefreshError: Ref<string>;
  apiModelOptions: Ref<Record<string, string[]>>;
  modelRefreshOkFlags: Ref<Record<string, boolean>>;
  toolApiConfig: ComputedRef<ApiConfigItem | null>;
  checkingToolsStatus: Ref<boolean>;
  toolStatuses: Ref<ToolLoadStatus[]>;
  ensureAvatarCached: (path?: string, updatedAt?: string) => Promise<void>;
};

export function useConfigRuntime(options: UseConfigRuntimeOptions) {
  function maskKeyPreview(key: string): string {
    const trimmed = String(key || "").trim();
    if (!trimmed) return "(empty)";
    if (trimmed.length <= 8) return `${trimmed.slice(0, 2)}***${trimmed.slice(-2)}`;
    return `${trimmed.slice(0, 4)}***${trimmed.slice(-4)}`;
  }

  // 切换供应商时清除残留状态
  watch(
    () => options.selectedApiProvider.value?.id,
    () => {
      options.modelRefreshError.value = "";
      options.refreshingModels.value = false;
    },
  );

  function normalizeAvatarError(error: unknown): string {
    const raw = String(error ?? "").trim();
    if (!raw) return "unknown";
    if (raw.includes("Agent not found")) {
      return options.t("config.persona.avatarTargetMissing");
    }
    return raw;
  }

  async function syncTrayIcon(agentId?: string) {
    try {
      await syncTransportTrayIcon({ agentId: agentId ?? null });
    } catch (e) {
      console.warn("[托盘] sync icon failed:", e);
    }
  }

  async function saveAgentAvatar(input: { agentId: string; mime: string; bytesBase64: string }) {
    options.avatarSaving.value = true;
    options.avatarError.value = "";
    try {
      const result = await invokeTauri<{ path: string; updatedAt: string }>("save_agent_avatar", {
        input: {
          agentId: input.agentId,
          mime: input.mime,
          bytesBase64: input.bytesBase64,
        },
      });
      const idx = options.personas.value.findIndex((p) => p.id === input.agentId);
      if (idx >= 0) {
        options.personas.value[idx].avatarPath = result.path;
        options.personas.value[idx].avatarUpdatedAt = result.updatedAt;
        options.personas.value[idx].updatedAt = new Date().toISOString();
      }
      await options.ensureAvatarCached(result.path, result.updatedAt);
      if (input.agentId === options.assistantAgentId.value) {
        await syncTrayIcon(input.agentId);
      }
      options.setStatus(options.t("status.avatarSaved"));
    } catch (e) {
      const err = normalizeAvatarError(e);
      options.avatarError.value = err;
      options.setStatus(options.t("status.avatarSaveFailed", { err }));
    } finally {
      options.avatarSaving.value = false;
    }
  }

  async function clearAgentAvatar(input: { agentId: string }) {
    options.avatarError.value = "";
    try {
      await invokeTauri("clear_agent_avatar", { input: { agentId: input.agentId } });
      const idx = options.personas.value.findIndex((p) => p.id === input.agentId);
      if (idx >= 0) {
        options.personas.value[idx].avatarPath = undefined;
        options.personas.value[idx].avatarUpdatedAt = undefined;
        options.personas.value[idx].updatedAt = new Date().toISOString();
      }
      if (input.agentId === options.assistantAgentId.value) {
        await syncTrayIcon(input.agentId);
      }
      options.setStatus(options.t("status.avatarCleared"));
    } catch (e) {
      const err = normalizeAvatarError(e);
      options.avatarError.value = err;
      options.setStatus(options.t("status.avatarClearFailed", { err }));
    }
  }

  /**
   * 刷新指定供应商的模型列表。
   *
   * 不传 provider 时退回 selectedApiProvider：它是「当前选中端点」（providerId::modelId）
   * 的派生值，供应商没有活跃模型时该端点为空，判断不出用户正在看的供应商。供应商页会把
   * 详情页认定的供应商显式传进来，那里才是决定「刷新谁」的唯一来源。
   */
  async function refreshModels(
    target?: ApiProviderConfigItem | null,
    refreshOptions?: {
      silent?: boolean;
      /** 拉取成功后拿到清洗过的模型名列表（用于「获取并设置全部模型」） */
      onModels?: (models: string[]) => void;
      /** 无论成功、失败还是提前返回都会调用，供调用方收掉自己的加载态 */
      onFinish?: () => void;
    },
  ) {
    const silent = refreshOptions?.silent === true;
    const provider = target ?? options.selectedApiProvider.value;
    if (!provider) {
      if (silent) return;
      const msg = "当前未选中 API 供应商，无法刷新模型列表。";
      console.warn("[refreshModels]", msg, { selectedApiProvider: options.selectedApiProvider.value });
      options.setStatus(msg);
      refreshOptions?.onFinish?.();
      return;
    }
    const effectiveRequestFormat = provider.requestFormat ?? "openai";
    const effectiveBaseUrl = String(provider.baseUrl || "").trim();
    const effectiveCodexAuthMode = String(provider.codexAuthMode || "read_local").trim() || "read_local";
    const effectiveCodexLocalAuthPath = String(provider.codexLocalAuthPath || "~/.codex/auth.json").trim() || "~/.codex/auth.json";
    const usesStoredLogin = effectiveRequestFormat === "codex" || provider.loginProvider === "grok";
    if (usesStoredLogin && !silent) {
      console.warn(`[API] 检测到登录凭证模式：跳过 API Key 校验，使用空候选 API Key`);
    }
    const apiKeys = Array.isArray(provider.apiKeys)
      ? provider.apiKeys.map((value) => String(value || "").trim()).filter(Boolean)
      : [];
    const candidateApiKeys = usesStoredLogin
      ? [""]
      : Array.from(new Set(apiKeys.filter(Boolean)));
    if (!silent) {
      options.refreshingModels.value = true;
      options.modelRefreshError.value = "";
    }
    try {
      if (!usesStoredLogin && candidateApiKeys.length === 0) {
        if (silent) return;
        throw new Error("API Key 为空，无法刷新模型列表。");
      }
      const errors: string[] = [];
      let models: string[] | null = null;
      for (const apiKey of candidateApiKeys) {
        try {
          models = await invokeTauri<string[]>("refresh_models", {
            input: {
              loginProvider: provider.loginProvider === "grok" ? "grok" : "",
              baseUrl: effectiveBaseUrl,
              apiKey,
              requestFormat: effectiveRequestFormat,
              providerId: String(provider.id || "").trim() || null,
              codexAuthMode: effectiveCodexAuthMode,
              codexLocalAuthPath: effectiveCodexLocalAuthPath,
            },
          });
          break;
        } catch (error) {
          const err = error instanceof Error ? error : new Error(String(error));
          const stack = String(err.stack || "").trim();
          errors.push(
            [
              `Key ${maskKeyPreview(apiKey)} 刷新模型失败：${err.message}`,
              stack ? `堆栈：${stack}` : "",
            ].filter(Boolean).join("\n"),
          );
        }
      }
      if (!models) {
        if (silent) return;
        throw new Error(
          [
            "刷新模型列表失败。",
            ...errors.filter(Boolean),
          ].join("\n\n"),
        );
      }
      const normalizedModels = models.map((m) => m.trim()).filter(Boolean);
      const prevModels = Array.isArray(provider.cachedModelOptions) ? provider.cachedModelOptions : [];
      const changed = normalizedModels.length !== prevModels.length
        || normalizedModels.some((item, index) => item !== prevModels[index]);
      if (changed) {
        provider.cachedModelOptions = normalizedModels;
      }
      if (!silent) {
        options.setStatus(options.t("status.modelListRefreshed", { count: normalizedModels.length }), "success");
      }
      refreshOptions?.onModels?.(normalizedModels);
    } catch (e) {
      if (!silent) {
        const err = String(e);
        options.modelRefreshError.value = err;
        options.setStatus(options.t("status.refreshModelsFailed", { err }), "error");
      }
    } finally {
      if (!silent) {
        options.refreshingModels.value = false;
      }
      refreshOptions?.onFinish?.();
    }
  }

  async function refreshToolsStatus() {
    const agentId = String(options.toolAgentId.value || "").trim();
    if (!agentId) return;
    options.checkingToolsStatus.value = true;
    try {
      options.toolStatuses.value = await invokeTauri<ToolLoadStatus[]>("check_tools_status", {
        input: {
          agentId,
          apiConfigId: options.toolApiConfig.value?.id ?? null,
        },
      });
    } catch (e) {
      options.toolStatuses.value = [
        {
          id: "tools",
          status: "failed",
          detail: String(e),
        },
      ];
    } finally {
      options.checkingToolsStatus.value = false;
    }
  }

  return {
    syncTrayIcon,
    saveAgentAvatar,
    clearAgentAvatar,
    refreshModels,
    refreshToolsStatus,
  };
}
