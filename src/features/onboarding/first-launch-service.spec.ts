import { describe, expect, it, vi } from "vitest";
import type { AppConfig, ApiConfigItem, ChatSettings, PersonaProfile } from "../../types/app";
import {
  FirstLaunchInitializationError,
  submitFirstLaunchPage,
  type CompleteFirstLaunchInput,
  type FirstLaunchInvoke,
} from "./first-launch-service";
import {
  defaultSimpleSetupDraft,
  SIMPLE_SETUP_PROVIDER_ID,
  simpleSetupEndpointId,
} from "../config/quick-setup/quick-setup-provider";
import { LEGACY_COMPLETED_ONBOARDING_PAGES } from "./onboarding-pages";

function makeConfig(overrides: Partial<AppConfig> = {}): AppConfig {
  return {
    hotkey: "Alt+·",
    redaction: { builtins: [], custom: [] },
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
    ...overrides,
  };
}

function makeUsableEndpoint(): ApiConfigItem {
  return {
    id: "existing::m1",
    name: "Existing",
    requestFormat: "openai",
    allowConcurrentRequests: true,
    maxConcurrentRequests: null,
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableVideo: false,
    enableTools: true,
    baseUrl: "https://existing.example/v1",
    apiKey: "sk-existing",
    model: "m1",
    reasoningEfforts: [],
    temperature: 1,
    customTemperatureEnabled: false,
    contextWindowTokens: 256000,
    customMaxOutputTokensEnabled: false,
    maxOutputTokens: 4096,
  } as ApiConfigItem;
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

function createHarness(options: {
  memoryEnabled?: boolean;
  failSave?: boolean;
  refreshResult?: boolean;
  draftComplete?: boolean;
  config?: AppConfig;
} = {}) {
  const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
  const agents = makeAgents();
  let currentConfig = options.config ?? makeConfig();
  const savedConfigs: AppConfig[] = [];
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
      const config = args?.config as AppConfig;
      currentConfig = config;
      savedConfigs.push(config);
      return { config };
    }
    throw new Error(`unexpected command: ${command}`);
  });

  const draft = options.draftComplete === false ? defaultSimpleSetupDraft() : makeDraft();
  return {
    calls,
    invoke,
    loadBootstrapSnapshot,
    agents,
    savedConfigs,
    getConfig: () => currentConfig,
    run: (pageId: string, overrides: Partial<CompleteFirstLaunchInput> = {}) => submitFirstLaunchPage(
      pageId,
      {
        draft,
        assistantName: " 小助手 ",
        userAlias: " 新用户 ",
        memoryEnabled: options.memoryEnabled ?? false,
        assistantAgentId: "default-agent",
        ...overrides,
      },
      {
        invoke: invoke as unknown as FirstLaunchInvoke,
        buildConfigPayload: () => currentConfig,
        loadBootstrapSnapshot,
        providerName: "简单供应商",
        fallbackAssistantName: "Pai",
        fallbackUserAlias: "用户",
      },
    ),
  };
}

describe("submitFirstLaunchPage", () => {
  it("language 页保存语言并追加完成记录，刷新界面", async () => {
    const harness = createHarness();
    const result = await harness.run("language");

    expect(harness.calls.map((call) => call.command)).toEqual(["save_config"]);
    const config = harness.calls[0].args?.config as AppConfig;
    expect(config.uiLanguage).toBe("zh-TW");
    expect(config.onboardingCompletedPages).toEqual(["language"]);
    expect(harness.loadBootstrapSnapshot).toHaveBeenCalledTimes(1);
    expect(result.config.uiLanguage).toBe("zh-TW");
  });

  it("theme 页只写完成记录进 save_config", async () => {
    const harness = createHarness();
    await harness.run("theme");

    expect(harness.calls.map((call) => call.command)).toEqual(["save_config"]);
    const config = harness.calls[0].args?.config as AppConfig;
    expect(config.onboardingCompletedPages).toEqual(["theme"]);
  });

  it("names 页保存称呼、人格并追加完成记录", async () => {
    const harness = createHarness();
    const result = await harness.run("names");

    expect(harness.calls.map((call) => call.command)).toEqual([
      "patch_chat_settings",
      "load_agents",
      "save_agents",
      "save_config",
    ]);
    expect(harness.calls[0].args).toEqual({ input: { userAlias: "新用户" } });

    const savedAgents = (harness.calls[2].args?.input as { agents: PersonaProfile[] }).agents;
    expect(savedAgents.find((agent) => agent.id === "default-agent")?.name).toBe("小助手");
    expect(savedAgents.find((agent) => agent.id === "default-agent")?.privateMemoryEnabled).toBe(true);
    expect(savedAgents.find((agent) => agent.id === "default-agent")?.memoryRecallMode).toBe("auto");
    expect(savedAgents.find((agent) => agent.id === "custom-agent")).toEqual(harness.agents[2]);
    expect(savedAgents.find((agent) => agent.id === "user-persona")).toEqual(harness.agents[0]);
    expect((harness.calls[3].args?.config as AppConfig).onboardingCompletedPages).toEqual(["names"]);
    expect(result.targetAgentId).toBe("default-agent");
  });

  it("models 页写入快速模型与完成记录，空值不污染配置", async () => {
    const harness = createHarness();
    await harness.run("models");

    expect(harness.calls.map((call) => call.command)).toEqual(["save_config"]);
    const config = harness.calls[0].args?.config as AppConfig;
    expect(config.uiLanguage).toBe("zh-TW");
    expect(config.onboardingCompletedPages).toEqual(["models"]);
    expect(config.apiProviders.some((provider) => provider.id === SIMPLE_SETUP_PROVIDER_ID)).toBe(true);
    expect(config.expertApiConfigId).toBe(simpleSetupEndpointId("expert-model"));
    expect(config.toolReviewApiConfigId).toBe(simpleSetupEndpointId("quick-model"));
  });

  it("models 页参数不完整时直接拒绝，不发起任何命令", async () => {
    const harness = createHarness({ draftComplete: false });
    await expect(harness.run("models")).rejects.toMatchObject({ code: "modelIncomplete" });
    expect(harness.calls).toHaveLength(0);
    expect(harness.loadBootstrapSnapshot).not.toHaveBeenCalled();
  });

  it("models 页草稿不产生可用模型时报 noUsableModel，不写盘", async () => {
    const harness = createHarness();
    const draft = makeDraft();
    draft.customRequestFormat = "openai_stt";
    await expect(harness.run("models", { draft })).rejects.toMatchObject({ code: "noUsableModel" });
    expect(harness.calls).toHaveLength(0);
  });

  it("memory 页选不需要记忆时关闭目标主助理记忆，再写完成记录", async () => {
    const harness = createHarness({ memoryEnabled: false });
    const result = await harness.run("memory");

    expect(harness.calls.map((call) => call.command)).toEqual([
      "load_agents",
      "set_agent_memory_recall_mode",
      "save_config",
    ]);
    expect(harness.calls[1].args).toEqual({ input: { agentId: "default-agent", mode: "off" } });
    expect((harness.calls[2].args?.config as AppConfig).onboardingCompletedPages).toEqual(["memory"]);
    expect(result.targetAgentId).toBe("default-agent");
  });

  it("memory 页选需要记忆时不调用关闭记忆命令", async () => {
    const harness = createHarness({ memoryEnabled: true });
    await harness.run("memory");

    expect(harness.calls.map((call) => call.command)).toEqual(["save_config"]);
    expect((harness.calls[0].args?.config as AppConfig).onboardingCompletedPages).toEqual(["memory"]);
  });

  it("老用户补新增页时把基线 5 页与新页一并写入完成记录", async () => {
    const legacyConfig = makeConfig({
      apiConfigs: [makeUsableEndpoint()],
      expertApiConfigId: "existing::m1",
    });
    const harness = createHarness({ config: legacyConfig });
    await harness.run("dummy");

    expect(harness.calls.map((call) => call.command)).toEqual(["save_config"]);
    const config = harness.calls[0].args?.config as AppConfig;
    expect(config.onboardingCompletedPages).toEqual([
      ...LEGACY_COMPLETED_ONBOARDING_PAGES,
      "dummy",
    ]);
    expect(config.apiConfigs.some((endpoint) => endpoint.id === "existing::m1")).toBe(true);
  });

  it("逐页提交最终数据结果与一次性保存一致：完成记录累计 5 页", async () => {
    const harness = createHarness({ memoryEnabled: false });
    for (const pageId of ["language", "theme", "names", "models", "memory"]) {
      await harness.run(pageId);
    }

    expect(harness.loadBootstrapSnapshot).toHaveBeenCalledTimes(5);
    const finalConfig = harness.getConfig();
    expect(finalConfig.onboardingCompletedPages).toEqual([
      "language",
      "theme",
      "names",
      "models",
      "memory",
    ]);
    expect(finalConfig.expertApiConfigId).toBe(simpleSetupEndpointId("expert-model"));
    expect(finalConfig.apiProviders.some((provider) => provider.id === SIMPLE_SETUP_PROVIDER_ID)).toBe(true);
  });

  it("保存配置失败时不刷新界面，完成记录不追加该页 id", async () => {
    const harness = createHarness({ failSave: true });
    await expect(harness.run("language")).rejects.toThrow("disk full");
    expect(harness.loadBootstrapSnapshot).not.toHaveBeenCalled();
    expect(harness.savedConfigs).toHaveLength(0);
    expect(harness.calls[harness.calls.length - 1].command).toBe("save_config");
  });

  it("刷新失败时抛出可重试错误", async () => {
    const harness = createHarness({ refreshResult: false });
    await expect(harness.run("theme")).rejects.toBeInstanceOf(FirstLaunchInitializationError);
    await expect(harness.run("theme")).rejects.toMatchObject({ code: "refreshFailed" });
  });
});
