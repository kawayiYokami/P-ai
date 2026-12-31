// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, ref } from "vue";
import FirstLaunchOnboarding from "./FirstLaunchOnboarding.vue";
import type { AppConfig, ApiConfigItem } from "../../types/app";

const openTransportSettingsMock = vi.hoisted(() => vi.fn(async () => true));
const emitTransportEventMock = vi.hoisted(() => vi.fn(async () => {}));
const wizardPropsLog: Array<{ pendingPages: unknown[]; isFirstRun: boolean }> = [];

vi.mock("../../services/tauri-api", () => ({
  openTransportSettings: openTransportSettingsMock,
  emitTransportEvent: emitTransportEventMock,
}));

vi.mock("./FirstLaunchWizard.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return {
    default: defineComponent({
      name: "FirstLaunchWizardStub",
      props: [
        "config",
        "personas",
        "assistantAgentId",
        "userAlias",
        "pendingPages",
        "isFirstRun",
        "hideWindowHeader",
        "buildConfigPayload",
        "loadBootstrapSnapshot",
      ],
      emits: ["initialized", "completed", "guide", "expert", "chat"],
      setup(props, { emit }) {
        wizardPropsLog.push({
          pendingPages: Array.isArray(props.pendingPages) ? [...(props.pendingPages as unknown[])] : [],
          isFirstRun: !!props.isFirstRun,
        });
        return () => h("div", { "data-test-wizard": "" }, [
          h("button", {
            "data-test-initialized": "",
            onClick: () => emit("initialized", { defaultModelId: "simple-setup-provider::expert-model" }),
          }, "initialized"),
          h("button", { "data-test-completed": "", onClick: () => emit("completed") }, "completed"),
          h("button", { "data-test-guide": "", onClick: () => emit("guide") }, "guide"),
          h("button", { "data-test-expert": "", onClick: () => emit("expert") }, "expert"),
          h("button", { "data-test-chat": "", onClick: () => emit("chat") }, "chat"),
        ]);
      },
    }),
  };
});

vi.mock("./FirstLaunchGuideOverlay.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return {
    default: defineComponent({
      name: "FirstLaunchGuideOverlayStub",
      emits: ["close"],
      setup(_props, { emit }) {
        return () => h("div", { "data-test-guide-overlay": "" }, [
          h("button", { "data-test-guide-close": "", onClick: () => emit("close") }, "close"),
        ]);
      },
    }),
  };
});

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

function usableEndpoint(): ApiConfigItem {
  return {
    id: "usable::model",
    name: "Usable",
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
    model: "model",
    reasoningEfforts: [],
    temperature: 1,
    customTemperatureEnabled: false,
    contextWindowTokens: 256000,
    customMaxOutputTokensEnabled: false,
    maxOutputTokens: 4096,
  } as ApiConfigItem;
}

const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
};

function mountHost(options: {
  config: AppConfig;
  startupDataReady?: boolean;
  onInitialized?: (payload: { defaultModelId: string }) => void;
}) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({
    render: () => h(FirstLaunchOnboarding, {
      config: options.config,
      personas: [],
      assistantAgentId: "default-agent",
      userAlias: "用户",
      startupDataReady: options.startupDataReady ?? true,
      hideWindowHeader: false,
      buildConfigPayload: () => options.config,
      loadBootstrapSnapshot: vi.fn(async () => true),
      onInitialized: options.onInitialized,
    }),
  });
  app.mount(host);
  return { host, app };
}

beforeEach(() => {
  wizardPropsLog.length = 0;
  openTransportSettingsMock.mockReset();
  openTransportSettingsMock.mockResolvedValue(true);
  emitTransportEventMock.mockReset();
  emitTransportEventMock.mockResolvedValue(undefined);
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("FirstLaunchOnboarding", () => {
  it("启动就绪且无可用模型时显示向导；未就绪不显示；有可用模型不显示", async () => {
    const beforeReady = mountHost({ config: makeConfig(), startupDataReady: false });
    await settle();
    expect(beforeReady.host.querySelector("[data-test-wizard]")).toBeNull();
    beforeReady.app.unmount();

    const usable = mountHost({
      config: makeConfig({ apiConfigs: [usableEndpoint()], expertApiConfigId: "usable::model" }),
    });
    await settle();
    expect(usable.host.querySelector("[data-test-wizard]")).toBeNull();
    usable.app.unmount();

    const needsSetup = mountHost({ config: makeConfig() });
    await settle();
    expect(needsSetup.host.querySelector("[data-test-wizard]")).not.toBeNull();
    expect(wizardPropsLog[wizardPropsLog.length - 1]).toMatchObject({
      isFirstRun: true,
    });
    expect(wizardPropsLog[wizardPropsLog.length - 1].pendingPages).toHaveLength(5);
    needsSetup.app.unmount();
  });

  it("老用户已完成基线 5 页时不显示向导；记录缺失但有可用模型也按基线推导", async () => {
    const baseline = mountHost({
      config: makeConfig({
        apiConfigs: [usableEndpoint()],
        expertApiConfigId: "usable::model",
        onboardingCompletedPages: ["language", "theme", "names", "models", "memory"],
      }),
    });
    await settle();
    expect(baseline.host.querySelector("[data-test-wizard]")).toBeNull();
    baseline.app.unmount();
  });

  it("老用户单独补页收到 completed 后关闭覆盖层", async () => {
    const { host, app } = mountHost({ config: makeConfig() });
    await settle();
    expect(host.querySelector("[data-test-wizard]")).not.toBeNull();

    host.querySelector<HTMLButtonElement>("[data-test-completed]")!.click();
    await settle();
    expect(host.querySelector("[data-test-wizard]")).toBeNull();
    app.unmount();
  });

  it("开发入口强制打开：已有可用模型、启动时未展示时，调用 open 也能拉起向导", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const config = makeConfig({ apiConfigs: [usableEndpoint()], expertApiConfigId: "usable::model" });
    const onboardingRef = ref<{ open: (pageId?: string) => void } | null>(null);
    const app = createApp({
      render: () => h(FirstLaunchOnboarding, {
        ref: onboardingRef,
        config,
        personas: [],
        assistantAgentId: "default-agent",
        userAlias: "用户",
        startupDataReady: true,
        hideWindowHeader: false,
        buildConfigPayload: () => config,
        loadBootstrapSnapshot: vi.fn(async () => true),
      }),
    });
    app.mount(host);
    await settle();
    expect(host.querySelector("[data-test-wizard]")).toBeNull();

    onboardingRef.value!.open();
    await settle();
    expect(host.querySelector("[data-test-wizard]")).not.toBeNull();
    expect(wizardPropsLog[wizardPropsLog.length - 1]).toMatchObject({ isFirstRun: true });
    expect(wizardPropsLog[wizardPropsLog.length - 1].pendingPages).toHaveLength(5);

    host.querySelector<HTMLButtonElement>("[data-test-chat]")!.click();
    await settle();
    expect(host.querySelector("[data-test-wizard]")).toBeNull();

    onboardingRef.value!.open("theme");
    await settle();
    expect(host.querySelector("[data-test-wizard]")).not.toBeNull();
    expect(wizardPropsLog[wizardPropsLog.length - 1]).toMatchObject({ isFirstRun: false });
    expect(wizardPropsLog[wizardPropsLog.length - 1].pendingPages).toHaveLength(1);
    app.unmount();
  });

  it("初始化完成事件透传给父级，用于开启新对话并携带默认模型", async () => {
    const payloads: Array<{ defaultModelId: string }> = [];
    const { host, app } = mountHost({ config: makeConfig(), onInitialized: (payload) => { payloads.push(payload); } });
    await settle();

    host.querySelector<HTMLButtonElement>("[data-test-initialized]")!.click();
    await settle();
    expect(payloads).toEqual([{ defaultModelId: "simple-setup-provider::expert-model" }]);
    app.unmount();
  });

  it("新手选择进入单页标注层，关闭后回到正常对话页", async () => {
    const { host, app } = mountHost({ config: makeConfig() });
    await settle();

    host.querySelector<HTMLButtonElement>("[data-test-guide]")!.click();
    await settle();
    expect(host.querySelector("[data-test-guide-overlay]")).not.toBeNull();
    expect(host.querySelector("[data-test-wizard]")).toBeNull();

    host.querySelector<HTMLButtonElement>("[data-test-guide-close]")!.click();
    await settle();
    expect(host.querySelector("[data-test-guide-overlay]")).toBeNull();
    expect(host.querySelector("[data-test-wizard]")).toBeNull();

    app.unmount();
  });

  it("专家选择打开设置窗口并请求切回欢迎页", async () => {
    const { host, app } = mountHost({ config: makeConfig() });
    await settle();

    host.querySelector<HTMLButtonElement>("[data-test-expert]")!.click();
    await settle();

    expect(openTransportSettingsMock).toHaveBeenCalledTimes(1);
    expect(emitTransportEventMock).toHaveBeenCalledWith("config.navigate", {
      tab: "welcome",
      exitSimpleSetup: true,
    });
    expect(host.querySelector("[data-test-wizard]")).toBeNull();
    app.unmount();
  });

  it("很急选择直接关闭覆盖层，不打开设置窗口", async () => {
    const { host, app } = mountHost({ config: makeConfig() });
    await settle();

    host.querySelector<HTMLButtonElement>("[data-test-chat]")!.click();
    await settle();
    expect(host.querySelector("[data-test-wizard]")).toBeNull();
    expect(openTransportSettingsMock).not.toHaveBeenCalled();
    expect(emitTransportEventMock).not.toHaveBeenCalled();
    app.unmount();
  });
});
