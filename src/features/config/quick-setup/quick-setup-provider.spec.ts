import { describe, expect, it } from "vitest";
import {
  SIMPLE_SETUP_PROVIDER_ID,
  applyLlmDraftToConfig,
  buildProviderAndEndpoints,
  defaultSimpleSetupDraft,
  simpleSetupEndpointId,
} from "./quick-setup-provider";
import type { AppConfig } from "../../../types/app";

function makeConfig(): AppConfig {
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
  };
}

describe("获取并设置全部模型后的配置产出", () => {
  it("拉取到的全部模型都生成模型定义与端点，两个槽位只引用其中两个", () => {
    const draft = defaultSimpleSetupDraft();
    draft.customBaseUrl = "https://api.example.com/v1";
    draft.apiKey = "sk-test";
    draft.customModelOptions = ["m1", "m2", "m3"];
    draft.models.quick.model = "m1";
    draft.models.expert.model = "m2";

    const { endpoints, ...provider } = buildProviderAndEndpoints(draft, "我的模型");

    expect(provider.models.map((model) => model.model)).toEqual(["m1", "m2", "m3"]);
    expect(provider.cachedModelOptions).toEqual(["m1", "m2", "m3"]);
    expect(endpoints.map((endpoint) => endpoint.id)).toEqual([
      simpleSetupEndpointId("m1"),
      simpleSetupEndpointId("m2"),
      simpleSetupEndpointId("m3"),
    ]);

    const config = makeConfig();
    applyLlmDraftToConfig(config, draft, "我的模型");
    expect(config.apiProviders?.[0]?.id).toBe(SIMPLE_SETUP_PROVIDER_ID);
    expect(config.expertApiConfigId).toBe(simpleSetupEndpointId("m2"));
    expect(config.toolReviewApiConfigId).toBe(simpleSetupEndpointId("m1"));
  });

  it("模型元数据识别出的能力会写进所有生成的模型定义与端点", () => {
    const draft = defaultSimpleSetupDraft();
    draft.customBaseUrl = "https://api.example.com/v1";
    draft.apiKey = "sk-test";
    draft.customModelOptions = ["vision-model", "text-model"];
    draft.models.quick.model = "vision-model";
    draft.models.expert.model = "text-model";
    draft.customModelCapabilities = {
      "vision-model": {
        enableImage: true,
        enableAudio: false,
        enableVideo: false,
        enableTools: true,
        contextWindowTokens: 128000,
      },
      "text-model": {
        enableImage: false,
        enableAudio: false,
        enableVideo: false,
        enableTools: false,
      },
    };

    const { endpoints, ...provider } = buildProviderAndEndpoints(draft, "我的模型");

    const visionModel = provider.models.find((model) => model.model === "vision-model");
    const textModel = provider.models.find((model) => model.model === "text-model");
    expect(visionModel?.enableImage).toBe(true);
    expect(visionModel?.contextWindowTokens).toBe(128000);
    expect(textModel?.enableTools).toBe(false);
    expect(provider.enableImage).toBe(true);

    const visionEndpoint = endpoints.find((endpoint) => endpoint.model === "vision-model");
    expect(visionEndpoint?.enableImage).toBe(true);
    expect(visionEndpoint?.contextWindowTokens).toBe(128000);
  });

  it("候选列表为空时仍然只生成两个槽位的模型", () => {
    const draft = defaultSimpleSetupDraft();
    draft.customBaseUrl = "https://api.example.com/v1";
    draft.apiKey = "sk-test";
    draft.models.quick.model = "quick-model";
    draft.models.expert.model = "expert-model";

    const { endpoints } = buildProviderAndEndpoints(draft, "我的模型");

    expect(endpoints.map((endpoint) => endpoint.model)).toEqual(["quick-model", "expert-model"]);
  });
});
