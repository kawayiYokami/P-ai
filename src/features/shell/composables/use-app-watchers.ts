import { watch, type ComputedRef, type Ref } from "vue";
import type { ApiConfigItem, AppConfig, PersonaProfile, ToolLoadStatus } from "../../../types/app";
import { defaultToolBindings } from "../../config/utils/builtin-tools";

type TrFn = (key: string, params?: Record<string, unknown>) => string;

export type UseAppWatchersOptions = {
  config: AppConfig;
  configTab: Ref<"welcome" | "hotkey" | "api" | "imageGeneration" | "tools" | "mcp" | "skill" | "catalog" | "persona" | "subagent" | "chatSettings" | "notification" | "networkAccess" | "remoteIm" | "usage" | "memory" | "timer" | "logs" | "appearance" | "migration" | "about">;
  viewMode: Ref<"chat" | "archives" | "config">;
  personas: Ref<PersonaProfile[]>;
  userPersona: ComputedRef<PersonaProfile | null>;
  assistantPersonas: ComputedRef<PersonaProfile[]>;
  assistantAgentId: Ref<string>;
  personaEditorId: Ref<string>;
  selectedApiConfig: ComputedRef<ApiConfigItem | null>;
  toolApiConfig: ComputedRef<ApiConfigItem | null>;
  modelRefreshError: Ref<string>;
  toolStatuses: Ref<ToolLoadStatus[]>;
  t: TrFn;
  normalizeApiBindingsLocal: () => void;
  syncUserAliasFromPersona: () => void;
  syncTrayIcon: (id?: string) => Promise<void>;
  refreshToolsStatus: () => Promise<void>;
};

export function useAppWatchers(options: UseAppWatchersOptions) {
  watch(
    () => options.userPersona.value?.name,
    () => {
      options.syncUserAliasFromPersona();
    },
  );

  // 主助理必须始终指向一个真在列表里的选项。
  //
  // `immediate` 是必须的：列表可能在本状态建立之前就已经加载完（重新载入快照、测试里注入数据），
  // 只看「列表变化」会漏掉那一次，留下一个指向不存在选项的空选择。
  // 过滤掉子智能体后，「当前主助理是某个子智能体」的老配置就会走到下面那个分支，自愈成列表首个。
  watch(
    () => options.assistantPersonas.value.map((p) => p.id).join("|"),
    () => {
      // 列表为空时没有任何合法选项可退，只能保留原值：此时整份人格数据都还没到位。
      if (options.assistantPersonas.value.length === 0) return;
      if (!options.assistantPersonas.value.some((p) => p.id === options.assistantAgentId.value)) {
        options.assistantAgentId.value = options.assistantPersonas.value[0].id;
      }
    },
    { immediate: true },
  );

  watch(
    () => options.personas.value.map((p) => p.id).join("|"),
    () => {
      if (options.personas.value.length === 0) return;
      if (!options.personas.value.some((p) => p.id === options.personaEditorId.value)) {
        options.personaEditorId.value = options.assistantAgentId.value;
      }
    },
  );

  // 当前助理人格只由运行时状态（chat settings）决定，不再从组织成员列表的首位反推，
  // 避免调整组织关系时把当前助理人格一并改掉。
  watch(
    () => options.assistantAgentId.value,
    (id) => {
      if (!id) return;
      void options.syncTrayIcon(id);
    },
  );

  watch(
    () => options.selectedApiConfig.value?.id ?? "",
    () => {
      options.modelRefreshError.value = "";
    },
  );

  watch(
    () => [
      options.toolApiConfig.value?.id ?? "",
      options.assistantAgentId.value,
      options.toolApiConfig.value?.enableTools,
      options.toolApiConfig.value?.enableImage,
      String(options.config.terminalShellKind || ""),
      JSON.stringify(
        options.personas.value.map((item) => ({
          id: item.id,
          apiConfigIds: [...(item.apiConfigIds || [])],
          childAgentIds: [...(item.childAgentIds || [])],
          permissionControl: item.permissionControl ?? null,
        })),
      ),
    ],
    async ([id]) => {
      if (options.configTab.value !== "tools") return;
      if (!id) return;
      try {
        await options.refreshToolsStatus();
      } catch (error) {
        console.error("[监听] refreshToolsStatus failed:", error);
        options.toolStatuses.value = defaultToolBindings().map((tool) => ({
          id: tool.id,
          status: "failed",
          detail: String(error),
        }));
      }
    },
  );
}
