// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../i18n";

/**
 * 守卫：侧栏设置按钮的二级菜单。
 *
 * 钉住三件事——菜单打开后一级卡里有本人昵称、今日用量与版本号按后端返回渲染、
 * 「检查更新」不自己查更新而是跳到设置页的「关于」。
 */
const invokeMock = vi.fn(async (command: string, _args?: unknown) => {
  if (command === "get_app_version") return "1.9.4";
  if (command === "get_usage_trail") return { totals: { totalTokens: 12345 } };
  return null;
});

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: (command: string, args?: unknown) => invokeMock(command, args),
    onTransportNotification: vi.fn(() => () => {}),
  };
});

const openConfigTabMock = vi.fn(async (_tab: string) => {});
vi.mock("../../config/utils/config-navigation", () => ({
  openConfigTab: (tab: string) => openConfigTabMock(tab),
}));

import ChatConversationSidebar from "./ChatConversationSidebar.vue";

async function mountSidebar() {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const opened: string[] = [];
  const app = createApp({
    render: () =>
      h(ChatConversationSidebar, {
        items: [],
        activeConversationId: "",
        userAlias: "红豆",
        userAvatarUrl: "",
        personaNameMap: {},
        personaAvatarUrlMap: {},
        activeTab: "local",
        chatModelOptions: [],
        apiProviders: [],
        onOpenSettings: () => opened.push("settings"),
      }),
  });
  app.use(i18n);
  app.mount(container);
  await flush();
  return {
    opened,
    trigger: () =>
      container.querySelector<HTMLElement>("[data-onboarding-anchor='settings-entry']"),
    text: () => document.body.textContent || "",
    click: async (selector: string) => {
      const el = document.body.querySelector<HTMLElement>(selector) ?? container.querySelector<HTMLElement>(selector);
      if (!el) throw new Error(`找不到元素：${selector}`);
      el.click();
      await flush();
    },
    unmount: () => {
      app.unmount();
      container.remove();
      document.body.innerHTML = "";
    },
  };
}

async function flush() {
  for (let index = 0; index < 6; index += 1) {
    await nextTick();
  }
  await new Promise((resolve) => setTimeout(resolve, 0));
  for (let index = 0; index < 6; index += 1) {
    await nextTick();
  }
}

afterEach(() => {
  invokeMock.mockClear();
  openConfigTabMock.mockClear();
  document.body.innerHTML = "";
});

describe("侧栏设置菜单", () => {
  it("打开后显示本人昵称、今日用量与版本号", async () => {
    const sidebar = await mountSidebar();
    sidebar.trigger()?.click();
    await flush();

    expect(sidebar.text()).toContain("打开设置");
    expect(sidebar.text()).toContain("红豆");
    expect(sidebar.text()).toContain("今日 12.3K");
    expect(sidebar.text()).toContain("v1.9.4");
    sidebar.unmount();
  });

  it("点「检查更新」跳设置页的关于，点「用量」跳用量页", async () => {
    const sidebar = await mountSidebar();
    sidebar.trigger()?.click();
    await flush();

    await sidebar.click("[data-settings-menu-check-update]");
    expect(openConfigTabMock).toHaveBeenCalledWith("about");

    sidebar.trigger()?.click();
    await flush();
    await sidebar.click("[data-settings-menu-usage]");
    expect(openConfigTabMock).toHaveBeenCalledWith("welcome");
    sidebar.unmount();
  });

  it("外观二级面板默认收起，点「外观」才展开", async () => {
    const sidebar = await mountSidebar();
    sidebar.trigger()?.click();
    await flush();
    expect(document.body.querySelector("[data-settings-menu-appearance-panel]")).toBeNull();

    await sidebar.click("[data-settings-menu-appearance]");
    expect(document.body.querySelector("[data-settings-menu-appearance-panel]")).not.toBeNull();
    sidebar.unmount();
  });
});
