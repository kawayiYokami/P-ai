// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h } from "vue";
import { i18n } from "../../../i18n";

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    onTransportNotification: vi.fn(() => () => {}),
    getTransportCapabilities: () => ({ windowControls: true, localFileSystem: true, localPathPicker: false }),
  };
});

import AppWindowHeader from "./AppWindowHeader.vue";

function mountHeader() {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const events: string[] = [];
  const app = createApp({
    render: () =>
      h(AppWindowHeader, {
        viewMode: "chat",
        currentTheme: "light",
        titleText: "对话",
        currentPersonaName: "队长",
        sideConversationListVisible: false,
        toolReviewPanelOpenVisible: false,
        chatSidePanelWidths: { leftWidth: 260, rightWidth: 260 },
        activeConversationId: "conv-1",
        conversationItems: [],
        userAlias: "红豆",
        userAvatarUrl: "",
        personaNameMap: {},
        personaAvatarUrlMap: {},
        maximized: false,
        windowReady: true,
        pipelineStatusEnabled: false,
        onOpenFirstLaunch: () => events.push("open-first-launch"),
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    events,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("AppWindowHeader 开发入口", () => {
  it("dev 构建在标题栏左侧按钮组渲染一键打开首次启动向导的入口并抛出事件", () => {
    const { container, events, unmount } = mountHeader();
    const button = container.querySelector<HTMLButtonElement>("[data-dev-first-launch-entry]");
    expect(button).not.toBeNull();
    expect(button!.getAttribute("title")).toBe(i18n.global.t("onboarding.devEntry.label"));

    button!.click();
    expect(events).toEqual(["open-first-launch"]);
    unmount();
  });
});
