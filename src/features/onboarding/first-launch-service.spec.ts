import { describe, expect, it, vi } from "vitest";
import type { AppConfig, ChatSettings, PersonaProfile } from "../../types/app";
import {
  FirstLaunchInitializationError,
  completeFirstLaunchOnboarding,
  type FirstLaunchInvoke,
} from "./first-launch-service";
import { defaultSimpleSetupDraft, SIMPLE_SETUP_PROVIDER_ID, simpleSetupEndpointId } from "../config/quick-setup/quick-setup-provider";

function makeConfig(): AppConfig {
  return {
    hotkey: "Alt+·",
    uiLanguage: "zh-CN",
    uiFont: "auto",
    codeFont: "auto",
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
    shellWorkspaces: [],
    mcpServers: [],
    remoteImChannels: [],
    apiProviders: [],
    imageProviders: [],
    apiConfigs: [],
  };
}

function makeAgents(): PersonaProfile[] {
  return [
    { id: "user-persona", name: "红豆", systemPrompt: "", isBuiltInUser: true, createdAt: "", updatedAt: "" },
    {
      id: "default-agent",
      name: "Pai",
      systemPrompt: "",
      memoryRecallMode: "auto",
      privateMemoryEnabled: true,
      createdAt: "",
      updatedAt: "",
    },
    {
      id: "custom-agent",
      name: "自建",
      systemPrompt: "",
      memoryRecallMode: "manual",
      privateMemoryEnabled: true,
      createdAt: "",
      updatedAt: "",
    },
  ];
}

function makeDraft() {
  const draft = defaultSimpleSetupDraft();
  draft.customBaseUrl = " https://api.example.com/v1 ";
  draft.customRequestFormat = "openai";
  draft.apiKey = " sk-test ";
  draft.models.quick.model = "quick-model";
  draft.models.expert.model = "expert-model";
  draft.uiLanguage = "zh-TW";
  return draft;
}

function createHarness(options: { memoryEnabled?: boolean; failSave?: boolean; refreshResult?: boolean; draftComplete?: boolean } = {}) {
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const agents = makeAgents();
  const loadBootstrapSnapshot = vi.fn(async () => options.refreshResult ?? true);
  const invoke = vi.fn(async (command: string, args?: Record<string, unknown>): Promise<unknown> => {
    calls.push({ command, args });
    if (command === "patch_chat_settings") {
      return { userAlias: "新用户", assistantAgentId: "default-agent", pdfReadMode: "text" } as ChatSettings;
    }
    if (command === "load_agents") return agents;
    if (command === "save_agents") return (args?.input as { agents: PersonaProfile[] }).agents;
    if (command === "set_agent_memory_recall_mode") {
      const input = args?.input as { agentId: string; mode: string };
      return { agentId: input.agentId, mode: input.mode };
    }
    if (command === "save_config") {
      if (options.failSave) throw new Error("disk full");
      return { config: args?.config as AppConfig };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  const draft = options.draftComplete === false ? defaultSimpleSetupDraft() : makeDraft();
  return {
    calls,
    invoke,
    loadBootstrapSnapshot,
    agents,
    run: () => completeFirstLaunchOnboarding(
      {
        draft,
        assistantName: " 小助手 ",
        userAlias: " 新用户 ",
        memoryEnabled: options.memoryEnabled ?? false,
        assistantAgentId: "default-agent",
      },
      {
        invoke: invoke as unknown as FirstLaunchInvoke,
        buildConfigPayload: makeConfig,
        loadBootstrapSnapshot,
        providerName: "简单供应商",
        fallbackAssistantName: "Pai",
        fallbackUserAlias: "用户",
      },
    ),
  };
}

describe("completeFirstLaunchOnboarding", () => {
  it("按约定顺序保存：称呼 → 人格与记忆 → 配置最后提交 → 刷新", async () => {
    const harness = createHarness({ memoryEnabled: false });
    const result = await harness.run();

    expect(harness.calls.map((call) => call.command)).toEqual([
      "patch_chat_settings",
      "load_agents",
      "save_agents",
      "set_agent_memory_recall_mode",
      "save_config",
    ]);
    expect(harness.loadBootstrapSnapshot).toHaveBeenCalledTimes(1);
    expect(result.targetAgentId).toBe("default-agent");

    expect(harness.calls[0].args).toEqual({ input: { userAlias: "新用户" } });

    const savedAgents = (harness.calls[2].args?.input as { agents: PersonaProfile[] }).agents;
    expect(savedAgents.find((agent) => agent.id === "default-agent")?.name).toBe("小助手");
    expect(savedAgents.find((agent) => agent.id === "default-agent")?.privateMemoryEnabled).toBe(true);
    expect(savedAgents.find((agent) => agent.id === "default-agent")?.memoryRecallMode).toBe("auto");
    expect(savedAgents.find((agent) => agent.id === "custom-agent")).toEqual(harness.agents[2]);
    expect(savedAgents.find((agent) => agent.id === "user-persona")).toEqual(harness.agents[0]);

    expect(harness.calls[3].args).toEqual({ input: { agentId: "default-agent", mode: "off" } });

    const config = harness.calls[4].args?.config as AppConfig;
    expect(config.uiLanguage).toBe("zh-TW");
    expect(config.apiProviders.some((provider) => provider.id === SIMPLE_SETUP_PROVIDER_ID)).toBe(true);
    expect(config.expertApiConfigId).toBe(simpleSetupEndpointId("expert-model"));
    expect(config.toolReviewApiConfigId).toBe(simpleSetupEndpointId("quick-model"));
  });

  it("选需要记忆时不调用关闭记忆命令，保留人格原设置", async () => {
    const harness = createHarness({ memoryEnabled: true });
    await harness.run();

    expect(harness.calls.map((call) => call.command)).toEqual([
      "patch_chat_settings",
      "load_agents",
      "save_agents",
      "save_config",
    ]);
    const savedAgents = (harness.calls[2].args?.input as { agents: PersonaProfile[] }).agents;
    expect(savedAgents.find((agent) => agent.id === "default-agent")?.memoryRecallMode).toBe("auto");
  });

  it("参数不完整时直接拒绝，不发起任何命令", async () => {
    const harness = createHarness({ draftComplete: false });
    await expect(harness.run()).rejects.toMatchObject({ code: "modelIncomplete" });
    expect(harness.calls).toHaveLength(0);
    expect(harness.loadBootstrapSnapshot).not.toHaveBeenCalled();
  });

  it("保存配置失败时不刷新界面，重试可由调用方重新发起", async () => {
    const harness = createHarness({ failSave: true });
    await expect(harness.run()).rejects.toThrow("disk full");
    expect(harness.loadBootstrapSnapshot).not.toHaveBeenCalled();
    expect(harness.calls[harness.calls.length - 1].command).toBe("save_config");
  });

  it("刷新失败时抛出可重试错误", async () => {
    const harness = createHarness({ refreshResult: false });
    await expect(harness.run()).rejects.toBeInstanceOf(FirstLaunchInitializationError);
    await expect(harness.run()).rejects.toMatchObject({ code: "refreshFailed" });
  });
});
