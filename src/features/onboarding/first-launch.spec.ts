import { describe, expect, it } from "vitest";
import type { AppConfig, ApiConfigItem, PersonaProfile } from "../../types/app";
import {
  buildOnboardingAgents,
  buildOnboardingConfig,
  resolveOnboardingAssistantName,
  resolveOnboardingTargetAgentId,
  shouldShowFirstLaunchWizard,
} from "./first-launch";
import {
  defaultSimpleSetupDraft,
  SIMPLE_SETUP_PROVIDER_ID,
  simpleSetupEndpointId,
} from "../config/quick-setup/quick-setup-provider";
import { hasUsableTextLlm } from "../config/quick-setup/usable-text-llm";

function makeConfig(overrides: Partial<AppConfig> = {}): AppConfig {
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
    ...overrides,
  };
}

function makeEndpoint(overrides: Partial<ApiConfigItem> = {}): ApiConfigItem {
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
    ...overrides,
  } as ApiConfigItem;
}

function makePersona(overrides: Partial<PersonaProfile> = {}): PersonaProfile {
  return {
    id: "default-agent",
    name: "Pai",
    systemPrompt: "",
    memoryRecallMode: "auto",
    privateMemoryEnabled: true,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    ...overrides,
  };
}

function completeDraft() {
  const draft = defaultSimpleSetupDraft();
  draft.customBaseUrl = "https://api.example.com/v1";
  draft.customRequestFormat = "openai";
  draft.apiKey = "sk-new";
  draft.models.quick.model = "quick-model";
  draft.models.expert.model = "expert-model";
  draft.customModelOptions = ["quick-model", "expert-model"];
  draft.uiLanguage = "en-US";
  return draft;
}

describe("shouldShowFirstLaunchWizard", () => {
  it("没有可用聊天模型时显示，包括只有未配置占位供应商的情况", () => {
    const config = makeConfig({ apiConfigs: [makeEndpoint({ apiKey: "" })] });
    expect(shouldShowFirstLaunchWizard(config)).toBe(true);
  });

  it("存在可用聊天模型且已绑定专家模型时不显示", () => {
    const endpoint = makeEndpoint({ id: "existing::m1" });
    const config = makeConfig({ apiConfigs: [endpoint], expertApiConfigId: "existing::m1" });
    expect(shouldShowFirstLaunchWizard(config)).toBe(false);
  });
});

describe("resolveOnboardingAssistantName", () => {
  it("预填当前主助理名字，缺失时回退 Pai", () => {
    expect(resolveOnboardingAssistantName([
      makePersona({ id: "default-agent", name: "小助手" }),
    ], "default-agent")).toBe("小助手");
    expect(resolveOnboardingAssistantName([], "default-agent")).toBe("Pai");
  });
});

describe("buildOnboardingAgents", () => {
  it("只修改目标主助理称呼，其他自建人格与记忆字段保持原样", () => {
    const agents = [
      makePersona({ id: "default-agent", name: "Pai", memoryRecallMode: "auto", privateMemoryEnabled: true }),
      makePersona({ id: "custom", name: "自定义", memoryRecallMode: "manual", privateMemoryEnabled: false }),
      makePersona({ id: "user-persona", name: "用户", isBuiltInUser: true }),
    ];
    const updated = buildOnboardingAgents(agents, "default-agent", "新名字");
    expect(updated[0].name).toBe("新名字");
    expect(updated[0].memoryRecallMode).toBe("auto");
    expect(updated[0].privateMemoryEnabled).toBe(true);
    expect(updated[1]).toEqual(agents[1]);
    expect(updated[2]).toEqual(agents[2]);
  });

  it("解析默认主助理时跳过用户与系统人格", () => {
    const agents = [
      makePersona({ id: "user-persona", isBuiltInUser: true }),
      makePersona({ id: "system-persona", isBuiltInSystem: true }),
      makePersona({ id: "default-agent", name: "Pai" }),
      makePersona({ id: "custom", name: "自定义" }),
    ];
    expect(resolveOnboardingTargetAgentId("missing", agents)).toBe("default-agent");
    expect(resolveOnboardingTargetAgentId("custom", agents)).toBe("custom");
  });
});

describe("buildOnboardingConfig", () => {
  it("写入语言与快速模型，只替换快速供应商并保留其他供应商", () => {
    const base = makeConfig({
      uiLanguage: "zh-CN",
      simpleSetupMode: true,
      expertApiConfigId: "existing::m1",
      apiProviders: [
        {
          id: "existing-provider",
          name: "Existing",
          deprecated: false,
          requestFormat: "openai",
          allowConcurrentRequests: true,
          maxConcurrentRequests: null,
          enableText: true,
          enableImage: false,
          enableAudio: false,
          enableVideo: false,
          enableTools: true,
          baseUrl: "https://existing.example/v1",
          apiKeys: ["sk-existing"],
          keyCursor: 0,
          cachedModelOptions: ["m1"],
          models: [],
          failureRetryCount: 5,
        },
        {
          id: SIMPLE_SETUP_PROVIDER_ID,
          name: "旧快速供应商",
          deprecated: false,
          requestFormat: "openai",
          allowConcurrentRequests: true,
          maxConcurrentRequests: null,
          enableText: true,
          enableImage: false,
          enableAudio: false,
          enableVideo: false,
          enableTools: true,
          baseUrl: "https://old.example/v1",
          apiKeys: ["sk-old"],
          keyCursor: 0,
          cachedModelOptions: [],
          models: [],
          failureRetryCount: 5,
        },
      ],
      apiConfigs: [
        makeEndpoint({ id: "existing::m1" }),
        makeEndpoint({ id: `${SIMPLE_SETUP_PROVIDER_ID}::old-model`, model: "old-model" }),
      ],
    });
    const draft = completeDraft();

    const next = buildOnboardingConfig(base, draft, "简单供应商");

    expect(next.uiLanguage).toBe("en-US");
    expect(next.simpleSetupMode).toBe(false);
    expect(next.visionApiConfigId).toBe("");
    expect(hasUsableTextLlm(next)).toBe(true);
    expect(next.expertApiConfigId).toBe(simpleSetupEndpointId("expert-model"));
    expect(next.toolReviewApiConfigId).toBe(simpleSetupEndpointId("quick-model"));
    expect(next.apiProviders.map((provider) => provider.id)).toEqual([
      "existing-provider",
      SIMPLE_SETUP_PROVIDER_ID,
    ]);
    expect(next.apiConfigs.some((endpoint) => endpoint.id === "existing::m1")).toBe(true);
    expect(next.apiConfigs.some((endpoint) => endpoint.id.includes("old-model"))).toBe(false);
    expect(next.apiConfigs.filter((endpoint) => endpoint.id.startsWith(`${SIMPLE_SETUP_PROVIDER_ID}::`))).toHaveLength(2);
    expect(next.apiProviders.find((provider) => provider.id === SIMPLE_SETUP_PROVIDER_ID)?.name).toBe("简单供应商");
    // 不能污染保存前的基线配置
    expect(base.uiLanguage).toBe("zh-CN");
    expect(base.apiConfigs).toHaveLength(2);
  });
});
