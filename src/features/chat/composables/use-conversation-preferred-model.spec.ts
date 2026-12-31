// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ref } from "vue";
import { i18n } from "../../../i18n";
import type { AppConfig } from "../../../types/app";
import { useConversationPreferredModel } from "./use-conversation-preferred-model";

const invokeMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: invokeMock,
}));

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
    expertApiConfigId: "simple-setup-provider::expert-model",
    shellWorkspaces: [],
    mcpServers: [],
    remoteImChannels: [],
    apiProviders: [],
    imageProviders: [],
    apiConfigs: [
      {
        id: "simple-setup-provider::expert-model",
        name: "默认模型",
        requestFormat: "openai",
        allowConcurrentRequests: true,
        maxConcurrentRequests: null,
        enableText: true,
        enableImage: false,
        enableAudio: false,
        enableVideo: false,
        enableTools: true,
        baseUrl: "https://api.example.com/v1",
        apiKey: "sk-test",
        model: "expert-model",
        reasoningEfforts: [],
        temperature: 1,
        customTemperatureEnabled: false,
        contextWindowTokens: 256000,
        customMaxOutputTokensEnabled: false,
        maxOutputTokens: 4096,
      } as any,
    ],
  } as AppConfig;
}

function makeHook(preferredId = "legacy-model") {
  const currentChatConversationId = ref("draft-conversation");
  const currentChatPreferredApiConfigId = ref(preferredId);
  const setStatus = vi.fn();
  const setStatusError = vi.fn();
  const hook = useConversationPreferredModel({
    config: makeConfig(),
    currentChatConversationId,
    currentChatPreferredApiConfigId,
    setStatus,
    setStatusError,
  });
  return { hook, currentChatPreferredApiConfigId, setStatus, setStatusError };
}

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockResolvedValue({
    conversationId: "draft-conversation",
    preferredApiConfigId: "simple-setup-provider::expert-model",
  });
});

describe("useConversationPreferredModel", () => {
  it("silent 时写入成功但不弹「模型已切换」提示", async () => {
    const { hook, currentChatPreferredApiConfigId, setStatus, setStatusError } = makeHook();

    const ok = await hook.updateConversationPreferredApiConfig(
      "simple-setup-provider::expert-model",
      { silent: true },
    );

    expect(ok).toBe(true);
    expect(currentChatPreferredApiConfigId.value).toBe("simple-setup-provider::expert-model");
    expect(invokeMock).toHaveBeenCalledWith("conversation.preferredModel.set", {
      input: {
        conversationId: "draft-conversation",
        preferredApiConfigId: "simple-setup-provider::expert-model",
      },
    });
    expect(setStatus).not.toHaveBeenCalled();
    expect(setStatusError).not.toHaveBeenCalled();
    expect(i18n.global.t("chat.localTools.modelSwitched")).toBeTruthy();
  });

  it("非 silent 时成功仍提示模型已切换", async () => {
    const { hook, setStatus } = makeHook();

    const ok = await hook.updateConversationPreferredApiConfig("simple-setup-provider::expert-model");

    expect(ok).toBe(true);
    expect(setStatus).toHaveBeenCalledWith(i18n.global.t("chat.localTools.modelSwitched"));
  });

  it("silent 时写入失败仍报错并回滚本地显示", async () => {
    invokeMock.mockRejectedValueOnce(new Error("boom"));
    const { hook, currentChatPreferredApiConfigId, setStatus, setStatusError } = makeHook();

    const ok = await hook.updateConversationPreferredApiConfig(
      "simple-setup-provider::expert-model",
      { silent: true },
    );

    expect(ok).toBe(false);
    expect(currentChatPreferredApiConfigId.value).toBe("legacy-model");
    expect(setStatus).not.toHaveBeenCalled();
    expect(setStatusError).toHaveBeenCalledWith("status.saveConfigFailed", expect.any(Error));
  });
});
