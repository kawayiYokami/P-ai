// @vitest-environment happy-dom
import { describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import { i18n } from "../../../i18n";
import type { ConversationSidebarTab } from "../utils/conversation-sections";

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
  };
});

import ChatConversationSidebar from "./ChatConversationSidebar.vue";

async function mountSidebar(initialTab: ConversationSidebarTab = "local") {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const onOpenConversationSearch = vi.fn();
  const state = reactive<{ activeTab: ConversationSidebarTab }>({
    activeTab: initialTab,
  });
  const onUpdateActiveTab = vi.fn((tab: ConversationSidebarTab) => {
    state.activeTab = tab;
  });

  const app = createApp({
    render: () =>
      h(
        ChatConversationSidebar,
        {
          items: [],
          activeConversationId: "",
          userAlias: "测试用户",
          userAvatarUrl: "",
          personaNameMap: {},
          personaAvatarUrlMap: {},
          activeTab: state.activeTab,
          chatModelOptions: [],
          apiProviders: [],
          "onUpdate:activeTab": onUpdateActiveTab,
          onOpenConversationSearch,
        },
        {
          "top-actions": () =>
            h("button", { type: "button", "data-test-top-action": "true" }, "收起"),
        },
      ),
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  await nextTick();

  return {
    container,
    state,
    onOpenConversationSearch,
    onUpdateActiveTab,
    quickActions: () => container.querySelector<HTMLElement>('[data-pai-part="sidebar-quick-actions"]'),
    modeIcons: () => container.querySelector<HTMLElement>('[data-pai-part="sidebar-mode-icons"]'),
    modeButtons: () => Array.from(container.querySelectorAll<HTMLButtonElement>('[data-pai-part="sidebar-mode-icons"] > button')),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

describe("侧栏顶部快捷动作与三图标模式切换", () => {
  it("不再渲染旧的 .tabs-border 分段文字 tab", async () => {
    const view = await mountSidebar("local");
    try {
      expect(view.container.querySelector(".tabs-border")).toBeNull();
    } finally {
      view.unmount();
    }
  });

  it("快捷动作行常驻可见，点击新建与搜索会触发对应事件", async () => {
    const view = await mountSidebar("local");
    const openDraftListener = vi.fn();
    window.addEventListener("easy-call:open-draft-conversation", openDraftListener);
    try {
      const quickActions = view.quickActions();
      expect(quickActions).not.toBeNull();
      const createBtn = quickActions!.querySelector<HTMLButtonElement>("[data-pai-theme-create]");
      const searchBtn = quickActions!.querySelector<HTMLButtonElement>(
        `button[aria-label="${i18n.global.t("chat.conversationSearchPanel.openTitle")}"]`,
      );
      expect(createBtn).not.toBeNull();
      expect(createBtn?.getAttribute("aria-label")).toBe(i18n.global.t("chat.newConversation"));
      expect(searchBtn).not.toBeNull();

      createBtn!.click();
      searchBtn!.click();
      expect(openDraftListener).toHaveBeenCalledTimes(1);
      expect(view.onOpenConversationSearch).toHaveBeenCalledTimes(1);

      for (const tab of ["contact", "timer"] as const) {
        view.state.activeTab = tab;
        await nextTick();
        const buttons = view.quickActions()?.querySelectorAll("button") ?? [];
        expect(buttons).toHaveLength(2);
        expect(buttons[0].getAttribute("aria-label")).toBe(i18n.global.t("chat.newConversation"));
        expect(buttons[1].getAttribute("aria-label")).toBe(i18n.global.t("chat.conversationSearchPanel.openTitle"));
      }
    } finally {
      window.removeEventListener("easy-call:open-draft-conversation", openDraftListener);
      view.unmount();
    }
  });

  it("渲染 3 个模式图标按钮并可切换激活态与 aria-pressed", async () => {
    const view = await mountSidebar("local");
    try {
      const group = view.modeIcons();
      expect(group?.getAttribute("role")).toBe("group");
      expect(group?.getAttribute("aria-label")).toBe(i18n.global.t("chat.conversationModeTabsLabel"));

      const buttons = view.modeButtons();
      expect(buttons).toHaveLength(3);
      expect(buttons.map((btn) => btn.getAttribute("aria-pressed"))).toEqual(["true", "false", "false"]);
      expect(buttons[0].getAttribute("data-active")).toBe("true");
      expect(buttons[1].getAttribute("data-active")).toBeNull();
      expect(buttons[2].getAttribute("data-active")).toBeNull();

      buttons[1].click();
      await nextTick();
      expect(view.onUpdateActiveTab).toHaveBeenCalledWith("contact");
      expect(buttons.map((btn) => btn.getAttribute("aria-pressed"))).toEqual(["false", "true", "false"]);
      expect(buttons[1].getAttribute("data-active")).toBe("true");

      buttons[2].click();
      await nextTick();
      expect(view.onUpdateActiveTab).toHaveBeenCalledWith("timer");
      expect(buttons.map((btn) => btn.getAttribute("aria-pressed"))).toEqual(["false", "false", "true"]);
      expect(buttons[2].getAttribute("data-active")).toBe("true");
    } finally {
      view.unmount();
    }
  });

  it("右侧 top-actions 插槽内容正常渲染", async () => {
    const view = await mountSidebar("local");
    try {
      const slotButton = view.modeIcons()?.querySelector<HTMLButtonElement>('[data-test-top-action="true"]');
      expect(slotButton).not.toBeNull();
      expect(slotButton?.textContent?.trim()).toBe("收起");
    } finally {
      view.unmount();
    }
  });
});
