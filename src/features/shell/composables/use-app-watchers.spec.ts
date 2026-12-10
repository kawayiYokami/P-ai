import { computed, effectScope, nextTick, ref } from "vue";
import { describe, expect, it } from "vitest";
import { useAppWatchers, type UseAppWatchersOptions } from "./use-app-watchers";
import { isAssistantSelectablePersona } from "../../config/utils/assistant-persona-selectable";
import type { PersonaProfile } from "../../../types/app";

function persona(overrides: Partial<PersonaProfile>): PersonaProfile {
  return {
    id: "p",
    name: "p",
    systemPrompt: "",
    createdAt: "2026-12-10T00:00:00Z",
    updatedAt: "2026-12-10T00:00:00Z",
    ...overrides,
  };
}

/**
 * 只搭出「主助理回落」这一条需要的状态，其余给空桩。
 *
 * watch 的 getter 在建立时会跑一次收集依赖，所以每个被 getter 读到的字段都得有个真值；
 * 留空的字段如果某天被新的 getter 引用，这里会当场炸出来（比静默通过更有用）。
 */
function setupWatchers(initialPersonas: PersonaProfile[], initialAssistantAgentId: string) {
  const personas = ref<PersonaProfile[]>(initialPersonas);
  const assistantAgentId = ref(initialAssistantAgentId);
  const assistantPersonas = computed(() => personas.value.filter((p) => isAssistantSelectablePersona(p)));
  const options = {
    config: {} as UseAppWatchersOptions["config"],
    configTab: ref("welcome"),
    viewMode: ref("chat"),
    personas,
    userPersona: computed(() => null),
    assistantPersonas,
    assistantAgentId,
    personaEditorId: ref(""),
    selectedApiConfig: computed(() => null),
    toolApiConfig: computed(() => null),
    modelRefreshError: ref(""),
    toolStatuses: ref([]),
    t: (key: string) => key,
    normalizeApiBindingsLocal: () => {},
    syncUserAliasFromPersona: () => {},
    syncTrayIcon: async () => {},
    refreshToolsStatus: async () => {},
  } as UseAppWatchersOptions;
  const scope = effectScope();
  scope.run(() => useAppWatchers(options));
  return { scope, personas, assistantAgentId };
}

describe("主助理回落到合法选项", () => {
  it("状态建好时列表已经在、当前主助理是子智能体：立刻换成首个可选", () => {
    // 这就是「列表先加载、watcher 后建立」的顺序：只有 watch 里的 immediate 才救得回来。
    const { scope, assistantAgentId } = setupWatchers(
      [
        persona({ id: "deputy-agent", name: "worker", isSubagent: true }),
        persona({ id: "default-agent", name: "助理" }),
        persona({ id: "custom-1", name: "自定义" }),
      ],
      "deputy-agent",
    );
    expect(assistantAgentId.value).toBe("default-agent");
    scope.stop();
  });

  it("当前主助理的人格被删掉后重置到列表首个", async () => {
    const { scope, personas, assistantAgentId } = setupWatchers(
      [
        persona({ id: "default-agent", name: "助理" }),
        persona({ id: "custom-1", name: "自定义" }),
      ],
      "custom-1",
    );
    expect(assistantAgentId.value).toBe("custom-1");
    personas.value = [persona({ id: "default-agent", name: "助理" })];
    await nextTick();
    expect(assistantAgentId.value).toBe("default-agent");
    scope.stop();
  });

  it("当前 id 仍在列表里就不动它", async () => {
    const { scope, personas, assistantAgentId } = setupWatchers(
      [
        persona({ id: "default-agent", name: "助理" }),
        persona({ id: "custom-1", name: "自定义" }),
      ],
      "custom-1",
    );
    personas.value = [
      persona({ id: "default-agent", name: "助理" }),
      persona({ id: "custom-1", name: "自定义" }),
      persona({ id: "custom-2", name: "新人格" }),
    ];
    await nextTick();
    expect(assistantAgentId.value).toBe("custom-1");
    scope.stop();
  });
});
