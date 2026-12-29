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
