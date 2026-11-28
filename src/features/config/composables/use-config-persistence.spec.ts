import { computed, ref, type Ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppConfig, PdfReadMode } from "../../../types/app";

const invokeMock = vi.fn();

// 加载链要真走 invokeTauri("load_config")，其余传输函数在这条用例里用不到。
vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: (...args: unknown[]) => invokeMock(...args),
  updateTransportRecordBackgroundWake: vi.fn(),
  updateTransportRecordHotkey: vi.fn(),
}));

import { useConfigCore } from "./use-config-core";
import { useConfigPersistence } from "./use-config-persistence";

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
function createPersistence(config: AppConfig) {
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
    personas: ref([]),
    assistantPersonas: computed(() => []),
    assistantAgentId: ref("default-agent"),
    personaEditorId: ref("default-agent"),
    userAlias: ref(""),
    selectedResponseStyleId: ref(""),
    selectedPdfReadMode: ref<PdfReadMode>("text"),
    backgroundVoiceScreenshotKeywords: ref(""),
    backgroundVoiceScreenshotMode: ref("desktop"),
    instructionPresets: ref([]),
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
  return { core, persistence: useConfigPersistence(options) };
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
