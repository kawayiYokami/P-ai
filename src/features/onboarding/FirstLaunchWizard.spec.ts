// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../i18n";
import type { AppConfig, PersonaProfile } from "../../types/app";
import FirstLaunchWizard from "./FirstLaunchWizard.vue";
import { useAppTheme } from "../shell/composables/use-app-theme";
import { simpleSetupEndpointId } from "../config/quick-setup/quick-setup-provider";
import { ONBOARDING_PAGES, type OnboardingPageDefinition } from "./onboarding-pages";

const configState: { current: AppConfig | null } = { current: null };

const invokeMock = vi.hoisted(() => vi.fn());
const emitTransportEventMock = vi.hoisted(() => vi.fn(async () => {}));

vi.mock("../../services/tauri-api", () => ({
  invokeTauri: invokeMock,
  emitTransportEvent: emitTransportEventMock,
  isDesktopTauriHost: () => false,
  getTransportCapabilities: () => ({
    localFileSystem: false,
    localPathPicker: false,
    windowControls: false,
  }),
}));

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

const agents: PersonaProfile[] = [
  {
    id: "default-agent",
    name: "Pai",
    systemPrompt: "",
    memoryRecallMode: "auto",
    privateMemoryEnabled: true,
    createdAt: "",
    updatedAt: "",
  },
];

const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
};

function findButton(root: ParentNode, text: string): HTMLButtonElement {
  const button = Array.from(root.querySelectorAll<HTMLButtonElement>("button")).find((item) =>
    String(item.textContent || "").includes(text),
  );
  if (!button) throw new Error(`button not found: ${text}`);
  return button;
}

function inputByPlaceholder(root: ParentNode, placeholder: string): HTMLInputElement[] {
  return Array.from(root.querySelectorAll<HTMLInputElement>(`input[placeholder="${placeholder}"]`));
}

async function setInputValue(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await nextTick();
}

async function mountWizard(
  configOverrides: Partial<AppConfig> = {},
  options: { pendingPages?: OnboardingPageDefinition[]; isFirstRun?: boolean } = {},
) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const emitted = { initialized: 0, completed: 0, guide: 0, expert: 0, chat: 0 };
  const initializedPayloads: Array<{ defaultModelId: string }> = [];
  const config = makeConfig(configOverrides);
  configState.current = config;
  const app = createApp({
    render: () => h(FirstLaunchWizard, {
      config,
      personas: agents,
      assistantAgentId: "default-agent",
      userAlias: "红豆",
      pendingPages: options.pendingPages ?? [...ONBOARDING_PAGES],
      isFirstRun: options.isFirstRun ?? true,
      hideWindowHeader: false,
      buildConfigPayload: () => ({
        ...(configState.current || config),
        onboardingCompletedPages: [...((configState.current || config).onboardingCompletedPages || [])],
      }),
      loadBootstrapSnapshot: vi.fn(async () => true),
      onInitialized: (payload: { defaultModelId: string }) => {
        emitted.initialized += 1;
        initializedPayloads.push(payload);
      },
      onCompleted: () => {
        emitted.completed += 1;
      },
      onGuide: () => {
        emitted.guide += 1;
      },
      onExpert: () => {
        emitted.expert += 1;
      },
      onChat: () => {
        emitted.chat += 1;
      },
    }),
  });
  app.use(i18n);
  app.mount(host);
  await settle();
  return { host, app, emitted, initializedPayloads, config };
}

async function goToModelStep(host: HTMLElement) {
  await findButton(host, i18n.global.t("onboarding.actions.next")).click();
  await settle();
  await findButton(host, i18n.global.t("onboarding.actions.next")).click();
  await settle();
  await findButton(host, i18n.global.t("onboarding.actions.next")).click();
  await settle();
}

async function fillModelForm(host: HTMLElement) {
  const [baseUrl] = inputByPlaceholder(host, "https://api.example.com/v1");
  const [apiKey] = inputByPlaceholder(host, "sk-...");
  const models = inputByPlaceholder(host, "model");
  if (!baseUrl || !apiKey || models.length < 2) throw new Error("model form inputs not found");
  await setInputValue(baseUrl, "https://api.example.com/v1");
  await setInputValue(apiKey, "sk-test");
  await setInputValue(models[0], "quick-model");
  await setInputValue(models[1], "expert-model");
}

async function goToMemoryStep(host: HTMLElement) {
  await goToModelStep(host);
  await fillModelForm(host);
  const next = findButton(host, i18n.global.t("onboarding.actions.next"));
  expect(next.disabled).toBe(false);
  next.click();
  await settle();
}

function mockInitInvoke(options: { failSave?: boolean } = {}) {
  invokeMock.mockImplementation(async (command: string, args: Record<string, unknown>) => {
    if (command === "patch_chat_settings") {
      return {
        assistantAgentId: "default-agent",
        userAlias: "新用户",
        pdfReadMode: "text",
        backgroundVoiceScreenshotKeywords: "",
        backgroundVoiceScreenshotMode: "desktop",
      };
    }
    if (command === "load_agents") return agents;
    if (command === "refresh_models") return ["auto/m1", "auto/m2", "auto/m3"];
    if (command === "save_agents") return (args.input as { agents: PersonaProfile[] }).agents;
    if (command === "set_agent_memory_recall_mode") {
      const input = args.input as { agentId: string; mode: string };
      return { agentId: input.agentId, mode: input.mode };
    }
    if (command === "save_config") {
      if (options.failSave) throw new Error("保存失败");
      configState.current = args.config as AppConfig;
      return { config: args.config as AppConfig };
    }
    return undefined;
  });
}

beforeEach(() => {
  localStorage.clear();
  i18n.global.locale.value = "zh-CN";
  document.documentElement.lang = "zh-CN";
  invokeMock.mockReset();
  emitTransportEventMock.mockReset();
  emitTransportEventMock.mockResolvedValue(undefined);
  useAppTheme().restoreThemeFromStorage();
});

afterEach(() => {
  document.body.innerHTML = "";
  localStorage.clear();
  i18n.global.locale.value = "zh-CN";
});

describe("FirstLaunchWizard 步骤与预览", () => {
  it("第 1 步切换语言即时生效；第 2 步明暗即时切换且不改变皮肤来源", async () => {
    const { host, app } = await mountWizard();

    expect(host.textContent).toContain("选择界面语言");
    await findButton(host, "English").click();
    await settle();
    expect(i18n.global.locale.value).toBe("en-US");
    expect(host.textContent).toContain("Choose your language");

    await findButton(host, "Next").click();
    await settle();
    expect(host.textContent).toContain("Choose light or dark");

    await findButton(host, "Dark").click();
    await settle();
    const persisted = JSON.parse(localStorage.getItem("easy-call.theme-state.v1") || "{}") as {
      mode?: string;
      source?: string;
    };
    expect(persisted.mode).toBe("dark");
    expect(persisted.source).toBe("generated");

    await findButton(host, "Back").click();
    await settle();
    expect(host.textContent).toContain("Choose your language");

    app.unmount();
  });

  it("模型页点「获取并设置全部模型」后自动设置两个槽位，下拉变成只能选择", async () => {
    mockInitInvoke();
    const { host, app } = await mountWizard();
    await goToModelStep(host);

    const [baseUrl] = inputByPlaceholder(host, "https://api.example.com/v1");
    const [apiKey] = inputByPlaceholder(host, "sk-...");
    await setInputValue(baseUrl, "https://api.example.com/v1");
    await setInputValue(apiKey, "sk-test");
    findButton(host, i18n.global.t("config.api.fetchAndSetAllModels")).click();
    await settle();

    expect(invokeMock).toHaveBeenCalledWith("refresh_models", expect.any(Object));
    const models = inputByPlaceholder(host, "model");
    expect(models.map((input) => input.value)).toEqual(["auto/m1", "auto/m1"]);
    expect(models.every((input) => input.readOnly)).toBe(true);
    expect(host.textContent).toContain(i18n.global.t("simpleSetup.refreshModelsDone", { count: 3 }));

    app.unmount();
  });

  it("第 4 步缺项时禁用下一步并提示；填全后可到第 5 步；初始化成功后给出三选一", async () => {
    mockInitInvoke();
    const { host, app, emitted, initializedPayloads } = await mountWizard();
    await goToModelStep(host);

    expect(host.textContent).toContain(i18n.global.t("onboarding.errors.modelIncomplete"));
    expect(findButton(host, i18n.global.t("onboarding.actions.next")).disabled).toBe(true);

    await fillModelForm(host);
    const next = findButton(host, i18n.global.t("onboarding.actions.next"));
    expect(next.disabled).toBe(false);
    next.click();
    await settle();

    expect(host.textContent).toContain(i18n.global.t("onboarding.steps.memory.title"));
    const radios = Array.from(host.querySelectorAll<HTMLInputElement>('input[type="radio"]'));
    expect(radios).toHaveLength(2);
    radios[1].click();
    await nextTick();

    const finish = findButton(host, i18n.global.t("onboarding.actions.initialize"));
    finish.click();
    await settle();
    await settle();

    expect(host.textContent).toContain(i18n.global.t("onboarding.choices.title"));
    expect(invokeMock).toHaveBeenCalledWith("set_agent_memory_recall_mode", {
      input: { agentId: "default-agent", mode: "off" },
    });
    expect(invokeMock.mock.calls.map((call) => call[0])).toEqual([
      "save_config",
      "save_config",
      "patch_chat_settings",
      "load_agents",
      "save_agents",
      "save_config",
      "save_config",
      "load_agents",
      "set_agent_memory_recall_mode",
      "save_config",
    ]);

    await findButton(host, i18n.global.t("onboarding.choices.guide")).click();
    await findButton(host, i18n.global.t("onboarding.choices.expert")).click();
    await findButton(host, i18n.global.t("onboarding.choices.chat")).click();
    expect(emitted).toEqual({ initialized: 1, completed: 0, guide: 1, expert: 1, chat: 1 });
    expect(initializedPayloads).toEqual([
      { defaultModelId: simpleSetupEndpointId("expert-model") },
    ]);

    app.unmount();
  });

  it("初始化失败停留在第 5 步显示错误，修正后可直接重试", async () => {
    mockInitInvoke();
    const { host, app, emitted } = await mountWizard();
    await goToMemoryStep(host);

    mockInitInvoke({ failSave: true });
    findButton(host, i18n.global.t("onboarding.actions.initialize")).click();
    await settle();
    await settle();

    expect(host.textContent).toContain(i18n.global.t("onboarding.steps.memory.title"));
    expect(host.textContent).toContain("保存失败");
    expect(host.textContent).not.toContain(i18n.global.t("onboarding.choices.title"));
    expect(emitted.initialized).toBe(0);

    mockInitInvoke();
    findButton(host, i18n.global.t("onboarding.actions.initialize")).click();
    await settle();
    await settle();
    expect(host.textContent).toContain(i18n.global.t("onboarding.choices.title"));
    expect(emitted.initialized).toBe(1);

    app.unmount();
  });

  it("任意页提交失败时停留在当前页并显示错误，重试后可继续", async () => {
    mockInitInvoke({ failSave: true });
    const { host, app } = await mountWizard();

    await findButton(host, i18n.global.t("onboarding.actions.next")).click();
    await settle();
    await settle();

    expect(host.textContent).toContain(i18n.global.t("onboarding.steps.language.title"));
    expect(host.textContent).toContain("保存失败");

    mockInitInvoke();
    await findButton(host, i18n.global.t("onboarding.actions.next")).click();
    await settle();
    await settle();
    expect(host.textContent).toContain(i18n.global.t("onboarding.steps.theme.title"));

    app.unmount();
  });

  it("老用户单独补页：进度 1/1、无返回键，完成走 completed 且不进三选一", async () => {
    mockInitInvoke();
    const dummyPage: OnboardingPageDefinition = {
      id: "dummy",
      titleKey: "onboarding.steps.language.title",
      descriptionKey: "onboarding.steps.language.description",
    };
    const { host, app, emitted } = await mountWizard({}, {
      pendingPages: [dummyPage],
      isFirstRun: false,
    });

    expect(host.textContent).toContain(i18n.global.t("onboarding.steps.progress", { current: 1, total: 1 }));
    expect(host.textContent).not.toContain(i18n.global.t("onboarding.actions.back"));

    findButton(host, i18n.global.t("onboarding.actions.initialize")).click();
    await settle();
    await settle();

    expect(host.textContent).not.toContain(i18n.global.t("onboarding.choices.title"));
    expect(emitted.initialized).toBe(0);
    expect(emitted.completed).toBe(1);
    expect(configState.current?.onboardingCompletedPages).toContain("dummy");

    app.unmount();
  });
});
