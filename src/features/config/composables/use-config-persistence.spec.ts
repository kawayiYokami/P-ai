import { computed, ref, type Ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppConfig, ChatSettings, PdfReadMode, PersonaProfile } from "../../../types/app";

const invokeMock = vi.fn();

// 加载链要真走 invokeTauri("load_config")，其余传输函数在这条用例里用不到。
vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: (...args: unknown[]) => invokeMock(...args),
  updateTransportRecordBackgroundWake: vi.fn(),
  updateTransportRecordHotkey: vi.fn(),
}));

import { useConfigCore } from "./use-config-core";
import { useConfigPersistence } from "./use-config-persistence";
import { isAssistantSelectablePersona } from "../utils/assistant-persona-selectable";

type PersistenceOptions = Parameters<typeof useConfigPersistence>[0];

function createConfig(): AppConfig {
  return {
    hotkey: "Alt+·",
    uiLanguage: "zh-CN",
    uiFont: "auto",
    codeFont: "auto",
    uiSizeScale: 100,
    webAccessPort: 8429,
    webAccessEnabled: true,
    webAccessPassword: "",
    githubUpdateMethod: "auto",
    skippedGithubUpdateVersion: "",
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
    visionApiConfigId: undefined,
    imageGenerationModelId: "",
    imageToVideoModelId: "",
    toolReviewApiConfigId: undefined,
    sttApiConfigId: undefined,
    sttAutoSend: false,
    terminalShellKind: "auto",
    shellWorkspaces: [],
    mcpServers: [],
    remoteImChannels: [],
    apiProviders: [],
    imageProviders: [],
    apiConfigs: [],
  };
}

/** 造一份满足类型的 persistence options：加载链只用到其中 config / createApiConfig / 状态回调等少数几个。 */
function createPersistence(config: AppConfig, personasRef: Ref<PersonaProfile[]> = ref([])) {
  const core = useConfigCore({ config, textCapableApiConfigs: computed(() => []) });
  const lastSavedConfigJson: Ref<string> = ref("");
  const noop = () => {};
  const options: PersistenceOptions = {
    t: (key: string) => key,
    setStatus: noop,
    setStatusError: noop,
    config,
    locale: ref("zh-CN"),
    normalizeLocale: () => "zh-CN",
    suppressAutosave: ref(false),
    loading: ref(false),
    saving: ref(false),
    savingPersonas: ref(false),
    personas: personasRef,
    // 与真实调用点同源：主助理选项排除子智能体与内置用户/系统人格。
    assistantPersonas: computed(() => personasRef.value.filter((p) => isAssistantSelectablePersona(p))),
    assistantAgentId: ref("default-agent"),
    personaEditorId: ref("default-agent"),
    userAlias: ref(""),
    selectedResponseStyleId: ref(""),
    selectedPdfReadMode: ref<PdfReadMode>("text"),
    backgroundVoiceScreenshotKeywords: ref(""),
    backgroundVoiceScreenshotMode: ref("desktop"),
    responseStyleIds: computed(() => []),
    createApiConfig: core.createApiConfig,
    normalizeApiBindingsLocal: noop,
    buildConfigPayload: core.buildConfigPayload,
    buildConfigSnapshotJson: core.buildConfigSnapshotJson,
    lastSavedConfigJson,
    buildPersonasSnapshotJson: () => "[]",
    lastSavedPersonasJson: ref("[]"),
    syncUserAliasFromPersona: noop,
    preloadPersonaAvatars: async () => {},
    syncTrayIcon: async () => {},
  };
  return { core, persistence: useConfigPersistence(options), options };
}

function backendProvider(models: unknown[]) {
  return {
    id: "provider-a",
    name: "Provider A",
    requestFormat: "openai",
    enableText: true,
    enableImage: true,
    enableAudio: false,
    enableTools: true,
    baseUrl: "https://example.com/v1",
    apiKeys: [""],
    cachedModelOptions: [],
    models,
  };
}

function backendModel(overrides: Record<string, unknown> = {}) {
  return {
    model: "gpt-5.6-terra",
    displayName: "gpt-5.6-terra",
    deprecated: false,
    enableImage: true,
    enableAudio: false,
    enableTools: true,
    temperature: 1,
    customTemperatureEnabled: false,
    contextWindowTokens: 128_000,
    customMaxOutputTokensEnabled: false,
    maxOutputTokens: 4096,
    ...overrides,
  };
}

describe("useConfigPersistence 模型思考等级", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  it("加载后保存不丢思考等级：后端给的复数数组原样带回去", async () => {
    const efforts = ["low", "medium", "high", "xhigh", "max"];
    invokeMock.mockResolvedValueOnce({
      ...createConfig(),
      apiProviders: [backendProvider([backendModel({ reasoningEfforts: efforts })])],
    } as unknown as AppConfig);

    const config = createConfig();
    const { core, persistence } = createPersistence(config);
    await persistence.loadConfig();

    // 加载映射必须把等级接进 state，否则保存载荷只剩默认值
    expect(config.apiProviders[0].models[0].reasoningEfforts).toEqual(efforts);

    const payload = core.buildConfigPayload();
    expect(payload.apiProviders[0].models[0].reasoningEfforts).toEqual(efforts);
  });

  it("未知等级原样透传，重复值与顺序都不动", async () => {
    const efforts = ["none", "xhigh", "low", "low"];
    invokeMock.mockResolvedValueOnce({
      ...createConfig(),
      apiProviders: [backendProvider([backendModel({ reasoningEfforts: efforts })])],
    } as unknown as AppConfig);

    const config = createConfig();
    const { core, persistence } = createPersistence(config);
    await persistence.loadConfig();

    // 加载映射不做归一化：等级是不透明字符串
    expect(config.apiProviders[0].models[0].reasoningEfforts).toEqual(efforts);
  });

  it("后端没给等级时才回落默认值", async () => {
    invokeMock.mockResolvedValueOnce({
      ...createConfig(),
      apiProviders: [
        backendProvider([
          backendModel({ model: "no-field" }),
          backendModel({ model: "empty-array", reasoningEfforts: [] }),
          backendModel({ model: "blank-items", reasoningEfforts: ["", "  "] }),
        ]),
      ],
    } as unknown as AppConfig);

    const config = createConfig();
    const { persistence } = createPersistence(config);
    await persistence.loadConfig();

    const models = config.apiProviders[0].models;
    for (const model of models) {
      expect(model.reasoningEfforts).toEqual(["medium"]);
    }
  });
});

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
 * 守卫：老配置里的主助理指向子智能体时，启动后必须落到一个合法项。
 *
 * 这条用例刻意按真实启动顺序走：人格先装载、chatSettings 后写回。
 * 只靠「列表变化时回落」的 watch 在这个顺序下救不回来——那一次列表变化发生在
 * 磁盘值写回之前，之后列表不再变，watch 不会触发第二次。
 */
describe("useConfigPersistence 主助理回落", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  function chatSettings(assistantAgentId: string): ChatSettings {
    return {
      assistantAgentId,
      userAlias: "",
      responseStyleId: "",
      pdfReadMode: "text",
      backgroundVoiceScreenshotKeywords: "",
      backgroundVoiceScreenshotMode: "desktop",
    };
  }

  it("升级后主助理指向子智能体：装载完成即回落到首个可选人格", async () => {
    const config = createConfig();
    const personas = ref<PersonaProfile[]>([]);
    const { persistence, options } = createPersistence(config, personas);
    // 真实顺序里 use-app-watchers 先建立、此时列表还是空的
    expect(personas.value).toEqual([]);

    invokeMock.mockResolvedValueOnce({
      config,
      agents: [
        persona({ id: "deputy-agent", name: "worker", isSubagent: true }),
        persona({ id: "reviewer", name: "reviewer", isSubagent: true }),
        persona({ id: "default-agent", name: "助理" }),
      ],
      chatSettings: chatSettings("deputy-agent"),
    });

    await persistence.loadBootstrapSnapshot();

    expect(options.assistantAgentId.value).toBe("default-agent");
    expect(options.personaEditorId.value).toBe("default-agent");
  });

  it("主助理本来就合法时不动它", async () => {
    const config = createConfig();
    const personas = ref<PersonaProfile[]>([]);
    const { persistence, options } = createPersistence(config, personas);

    invokeMock.mockResolvedValueOnce({
      config,
      agents: [
        persona({ id: "default-agent", name: "助理" }),
        persona({ id: "custom-1", name: "自定义" }),
      ],
      chatSettings: chatSettings("custom-1"),
    });

    await persistence.loadBootstrapSnapshot();

    expect(options.assistantAgentId.value).toBe("custom-1");
  });
});
