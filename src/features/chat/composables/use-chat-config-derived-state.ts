import { computed, type Ref } from "vue";
import type { AppConfig } from "../../../types/app";
import { isTextRequestFormat } from "../../config/utils/api-config-display";
import { MODEL_ROLE_EXPERT_API_CONFIG_ID, resolveModelRoleApiConfigId } from "../../config/utils/model-role-options";

export function useChatConfigDerivedState(config: AppConfig, conversationApiConfigId?: Ref<string>) {
  // 当前生效端点：会话字段优先，空值回落到专家模型角色（角色哨兵一并解析成真实 id）。
  // 全局配置里不再有「上次选中端点」字段，界面展示不能靠它兜底。
  const effectiveApiConfigId = computed(() =>
    resolveModelRoleApiConfigId(
      String(conversationApiConfigId?.value || "").trim() || MODEL_ROLE_EXPERT_API_CONFIG_ID,
      config,
    ),
  );
  const selectedApiConfig = computed(() => config.apiConfigs.find((a) => a.id === effectiveApiConfigId.value) ?? null);
  const selectedApiProvider = computed(() => {
    const [providerId] = effectiveApiConfigId.value.split("::");
    return config.apiProviders.find((provider) => provider.id === providerId) ?? null;
  });
  const textCapableApiConfigs = computed(() =>
    config.apiConfigs.filter((a) => a.enableText && isTextRequestFormat(a.requestFormat)),
  );
  const sttCapableApiConfigs = computed(() =>
    config.apiConfigs.filter((a) => a.requestFormat === "openai_stt" || a.requestFormat === "mimo_asr"),
  );

  type AgentModelFields = {
    isSubagent?: boolean;
    apiConfigIds?: string[];
  };

  function agentOrderedApiConfigIds(agent?: AgentModelFields | null): string[] {
    // 只有子智能体读取 apiConfigIds；普通智能体忽略该字段，与后端 agent_api_config_ids 一致。
    const ids = agent?.isSubagent && Array.isArray(agent.apiConfigIds)
      ? agent.apiConfigIds.map((id) => String(id || "").trim()).filter(Boolean)
      : [];
    // 模型失败自动降级已停用：只保留主模型；未配置时回退「专家」模型角色。
    return [ids[0] || MODEL_ROLE_EXPERT_API_CONFIG_ID];
  }

  function agentPrimaryApiConfigId(agent?: AgentModelFields | null): string {
    return agentOrderedApiConfigIds(agent)[0] || "";
  }

  function agentConversationApiConfigId(agent?: AgentModelFields | null): string {
    const directId = agentPrimaryApiConfigId(agent);
    // 人格未显式指定模型时回退到「专家」模型角色，与后端 agent_api_config_ids 的默认一致。
    const rawId = directId || MODEL_ROLE_EXPERT_API_CONFIG_ID;
    return resolveModelRoleApiConfigId(rawId, config);
  }

  function applyAgentPrimaryApiConfigLocally(
    agent: (AgentModelFields & { id?: string; isBuiltInAssistant?: boolean; updatedAt?: string }) | null | undefined,
    apiConfigId: string,
  ): boolean {
    if (!agent || !agent.isSubagent) return false;
    const nextId = String(apiConfigId || "").trim();
    if (!nextId) return false;
    const next = agentOrderedApiConfigIds(agent);
    if ((next[0] || "") === nextId) {
      return false;
    }
    agent.apiConfigIds = [nextId];
    agent.updatedAt = new Date().toISOString();
    return true;
  }

  function normalizeRuntimeConfigNumbers(
    minValue: unknown,
    maxValue: unknown,
    fallback?: {
      minRecordSeconds?: number;
      maxRecordSeconds?: number;
    },
  ): { minRecordSeconds: number; maxRecordSeconds: number } {
    const MIN_RECORD_SECONDS = 1;
    const MAX_MIN_RECORD_SECONDS = 30;
    const DEFAULT_MAX_RECORD_SECONDS = 60;
    const MAX_RECORD_SECONDS = 600;
    const fallbackMin = Number(fallback?.minRecordSeconds);
    const fallbackMax = Number(fallback?.maxRecordSeconds);
    const nextMin = Number(minValue);
    const nextMax = Number(maxValue);
    const resolvedMin = Number.isFinite(nextMin)
      ? nextMin
      : (Number.isFinite(fallbackMin) ? fallbackMin : MIN_RECORD_SECONDS);
    const minRecordSeconds = Math.max(
      MIN_RECORD_SECONDS,
      Math.min(MAX_MIN_RECORD_SECONDS, Math.round(resolvedMin)),
    );
    const resolvedMax = Number.isFinite(nextMax)
      ? nextMax
      : (Number.isFinite(fallbackMax) ? fallbackMax : DEFAULT_MAX_RECORD_SECONDS);
    const maxRecordSeconds = Math.max(
      minRecordSeconds,
      Math.min(MAX_RECORD_SECONDS, Math.round(resolvedMax)),
    );
    return { minRecordSeconds, maxRecordSeconds };
  }

  const expertApiConfigId = computed(
    () => String(config.expertApiConfigId || "").trim(),
  );
  const assistantAgentApiConfig = computed(
    () => config.apiConfigs.find((a) => a.id === expertApiConfigId.value) ?? null,
  );
  const hasVisionFallback = computed(() =>
    !!config.visionApiConfigId
    && config.apiConfigs.some((a) =>
      a.id === config.visionApiConfigId
      && (a.enableImage || a.enableAudio || a.enableVideo),
    ),
  );
  const activeSttApiConfig = computed(
    () => sttCapableApiConfigs.value.find((a) => a.id === config.sttApiConfigId) ?? null,
  );
  const shouldUseRemoteStt = computed(() => {
    const cfg = activeSttApiConfig.value;
    if (!cfg) return false;
    return !!cfg.model.trim() && !!cfg.baseUrl.trim() && !!cfg.apiKey.trim();
  });

  return {
    isTextRequestFormat,
    selectedApiConfig,
    selectedApiProvider,
    textCapableApiConfigs,
    sttCapableApiConfigs,
    agentPrimaryApiConfigId,
    agentOrderedApiConfigIds,
    agentConversationApiConfigId,
    applyAgentPrimaryApiConfigLocally,
    normalizeRuntimeConfigNumbers,
    expertApiConfigId,
    assistantAgentApiConfig,
    hasVisionFallback,
    activeSttApiConfig,
    shouldUseRemoteStt,
  };
}
