import { copyRedaction } from "../types/redaction";
import { computed } from "vue";
import { describe, expect, it } from "vitest";
import type { AppConfig } from "../../../types/app";
import { createImageGenerationProvider, imageGenerationEndpointId, imageModelKey } from "../utils/image-generation-config";
import { useConfigCore } from "./use-config-core";

function createConfig(): AppConfig {
  const imageProvider = createImageGenerationProvider("openai", "test");
  // 生图与生视频各自引用一个端点，用来验证两个字段都会被带出去。
  imageProvider.models.push({
    ...imageProvider.models[0],
    name: "video",
    model: "grok-imagine-video",
  });
  return {
    hotkey: "Alt+·",
    redaction: copyRedaction(),
    uiLanguage: "zh-CN",
    uiFont: "auto",
    codeFont: "auto",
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
    imageGenerationModelId: imageGenerationEndpointId(imageProvider.id, imageModelKey(imageProvider.models[0])),
    imageToVideoModelId: imageGenerationEndpointId(imageProvider.id, "grok-imagine-video"),
    toolReviewApiConfigId: undefined,
    sttApiConfigId: undefined,
    sttAutoSend: false,
    terminalShellKind: "auto",
    pythonExecutorPath: "",
    shellWorkspaces: [],
    mcpServers: [],
    remoteImChannels: [],
    apiProviders: [],
    imageProviders: [imageProvider],
    apiConfigs: [],
  };
}

describe("redaction", () => {
  it("缺省全部关闭，显式清空与停用的表达式随保存载荷和快照往返", () => {
    const config = createConfig();
    const core = useConfigCore({ config, textCapableApiConfigs: computed(() => []) });
    expect(config.redaction).toEqual({ builtins: [], custom: [] });
    config.redaction.builtins.push("token", "email");
    expect(core.buildConfigPayload().redaction.builtins).toEqual(["email", "token"]);
    const before = core.buildConfigSnapshotJson();
    config.redaction.builtins.reverse();
    expect(core.buildConfigSnapshotJson()).toBe(before);
    config.redaction.builtins = [];
    config.redaction.custom.push({ enabled: false, kind: "regex", pattern: " demo+ ", label: "" });
    const unlabeled = core.buildConfigSnapshotJson();
    config.redaction.custom[0].label = "Project_2";
    expect(core.buildConfigSnapshotJson()).not.toBe(unlabeled);
    expect(core.buildConfigSnapshotJson()).not.toBe(before);
    expect(JSON.parse(core.buildConfigSnapshotJson()).redaction).toEqual(config.redaction);
    const payload = core.buildConfigPayload();
    expect(payload.redaction).toEqual(config.redaction);
    config.redaction.custom[0].pattern = "changed";
    expect(payload.redaction.custom[0].pattern).toBe(" demo+ ");
  });
});

describe("useConfigCore image generation", () => {
  it("应在保存载荷和脏检查快照中保留独立生图与生视频配置", () => {
    const config = createConfig();
    const core = useConfigCore({
      config,
      textCapableApiConfigs: computed(() => []),
    });

    const payload = core.buildConfigPayload();
    const snapshot = JSON.parse(core.buildConfigSnapshotJson()) as AppConfig;

    expect(payload.imageProviders).toHaveLength(1);
    expect(payload.imageGenerationModelId).toBe(config.imageGenerationModelId);
    expect(payload.imageToVideoModelId).toBe(config.imageToVideoModelId);
    expect(snapshot.imageProviders[0]?.models[0]?.model).toBe("gpt-image-2");
    expect(snapshot.imageGenerationModelId).toBe(config.imageGenerationModelId);
    expect(snapshot.imageToVideoModelId).toBe(config.imageToVideoModelId);
  });
});

describe("useConfigCore search engines", () => {
  it("保存载荷带多把密钥，掩码原样带回、空行保留占位", () => {
    const config = createConfig();
    config.searchEngines = [
      { id: "exa", apiKeys: ["sk***ab", "sk-sec"] },
      { id: "tavily", apiKeys: [] },
    ];
    config.searchMode = { mode: "fixed", engineId: "exa" };
    const core = useConfigCore({
      config,
      textCapableApiConfigs: computed(() => []),
    });

    const payload = core.buildConfigPayload() as AppConfig & {
      searchEngines: Array<{ id: string; apiKeys: string[] }>;
      searchMode: { mode: string; engineId?: string };
    };

    expect(payload.searchEngines).toEqual([
      { id: "exa", apiKeys: ["sk***ab", "sk-sec"] },
      { id: "tavily", apiKeys: [] },
    ]);
    expect(payload.searchMode).toEqual({ mode: "fixed", engineId: "exa" });
  });

  it("模式缺省时保存载荷写出自动模式", () => {
    const config = createConfig();
    const core = useConfigCore({
      config,
      textCapableApiConfigs: computed(() => []),
    });

    const payload = core.buildConfigPayload() as unknown as { searchMode: { mode: string } };
    expect(payload.searchMode).toEqual({ mode: "auto" });
  });

  it("快照要与保存载荷同形带上搜索字段，否则脏判定永远看不到搜索改动", () => {
    const config = createConfig();
    config.searchEngines = [{ id: "exa", apiKeys: ["sk***ab"] }];
    config.searchMode = { mode: "fixed", engineId: "exa" };
    const core = useConfigCore({
      config,
      textCapableApiConfigs: computed(() => []),
    });

    const snapshot = JSON.parse(core.buildConfigSnapshotJson()) as AppConfig;
    expect(snapshot.searchEngines).toEqual([{ id: "exa", apiKeys: ["sk***ab"] }]);
    expect(snapshot.searchMode).toEqual({ mode: "fixed", engineId: "exa" });

    // configDirty 比的就是两份快照 JSON：改一个搜索字段必须让它变化。
    const before = core.buildConfigSnapshotJson();
    config.searchEngines = [{ id: "exa", apiKeys: ["sk***ab", "sk-new"] }];
    expect(core.buildConfigSnapshotJson()).not.toBe(before);
  });
});

describe("useConfigCore onboarding completed pages", () => {
  it("保存载荷与脏检查快照都带上完成记录，配置窗口保存不丢", () => {
    const config = createConfig();
    config.onboardingCompletedPages = ["language", "theme"];
    const core = useConfigCore({
      config,
      textCapableApiConfigs: computed(() => []),
    });

    const payload = core.buildConfigPayload();
    const snapshot = JSON.parse(core.buildConfigSnapshotJson()) as AppConfig;

    expect(payload.onboardingCompletedPages).toEqual(["language", "theme"]);
    expect(snapshot.onboardingCompletedPages).toEqual(["language", "theme"]);
    // 载荷是新数组，避免后续改写污染当前配置
    config.onboardingCompletedPages!.push("names");
    expect(payload.onboardingCompletedPages).toEqual(["language", "theme"]);
  });
});

describe("useConfigCore api provider displayName", () => {
  it("应在保存载荷与脏检查快照中保留模型显示名", () => {
    const config = createConfig();
    const core = useConfigCore({
      config,
      textCapableApiConfigs: computed(() => []),
    });

    const provider = core.createApiProvider("display-name-seed", "gpt-4o-mini");
    provider.models[0].displayName = "我的显示名";
    config.apiProviders = [provider];

    const payload = core.buildConfigPayload();
    const snapshot = JSON.parse(core.buildConfigSnapshotJson()) as AppConfig;

    expect(payload.apiProviders[0]?.models[0]?.displayName).toBe("我的显示名");
    expect(snapshot.apiProviders[0]?.models[0]?.displayName).toBe("我的显示名");
  });

  it("全局脏检查快照应忽略运行态 cachedModelOptions，防止切页时误判未保存", () => {
    const config = createConfig();
    const core = useConfigCore({
      config,
      textCapableApiConfigs: computed(() => []),
    });

    const provider = core.createApiProvider("cache-guard", "gpt-4o-mini");
    config.apiProviders = [provider];
    const before = core.buildConfigSnapshotJson();

    provider.cachedModelOptions = ["deepseek-flash", "glm-5.3"];
    expect(core.buildConfigSnapshotJson()).toBe(before);
  });
});
