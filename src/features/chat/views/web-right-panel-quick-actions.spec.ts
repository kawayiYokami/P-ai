// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../i18n";
import chatViewSource from "./ChatView.vue?raw";
import ChatTitlebarQuickActions from "../components/ChatTitlebarQuickActions.vue";

function mountQuickActions(props: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const events: string[] = [];
  const app = createApp({
    render: () =>
      h(ChatTitlebarQuickActions, {
        ...props,
        onOpenFiles: () => events.push("files"),
        onOpenBrowser: () => events.push("browser"),
        onOpenTeam: () => events.push("team"),
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    events,
    buttons: () =>
      Array.from(container.querySelectorAll<HTMLButtonElement>("[data-titlebar-quick-actions] button")),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("Web 右面板顶部快捷入口", () => {
  it("Web 无本地文件系统能力时仍有文件夹 / 浏览器入口，点击可切换面板", async () => {
    const mounted = mountQuickActions();
    const buttons = mounted.buttons();

    expect(buttons).toHaveLength(2);
    expect(buttons[0].title).toBeTruthy();
    expect(buttons[1].title).toBeTruthy();

    buttons[0].click();
    buttons[1].click();
    await nextTick();

    expect(mounted.events).toEqual(["files", "browser"]);
    mounted.unmount();
  });

  it("showTeam 打开时队伍入口也在，点击通知宿主打开队伍面板", async () => {
    const mounted = mountQuickActions({ showTeam: true });
    const buttons = mounted.buttons();

    expect(buttons).toHaveLength(3);
    buttons[2].click();
    await nextTick();

    expect(mounted.events).toEqual(["team"]);
    mounted.unmount();
  });

  it("无标题栏宿主时右面板内部顶栏渲染快捷入口；有宿主时仍走 Teleport 不重复", () => {
    // ChatView 体量太大无法在测试环境挂载，这里钉接线与显隐条件。
    const occurrences = chatViewSource.split("<ChatTitlebarQuickActions").length - 1;
    expect(occurrences).toBe(2);

    expect(chatViewSource).toContain(
      'v-if="titlebarQuickActionsTarget && effectiveToolReviewPanelOpen"',
    );
    expect(chatViewSource).toContain('to="#chat-titlebar-quick-actions"');

    const fallbackStart = chatViewSource.indexOf('v-if="!titlebarQuickActionsTarget"');
    expect(fallbackStart).toBeGreaterThan(-1);
    const fallbackBlock = chatViewSource.slice(fallbackStart, fallbackStart + 1400);

    expect(fallbackBlock).toContain("<ChatTitlebarQuickActions");
    expect(fallbackBlock).toContain(':show-team="Boolean(props.teamVisible)"');
    expect(fallbackBlock).toContain('@open-files="selectChatRightPanelMode(\'reader\')"');
    expect(fallbackBlock).toContain('@open-browser="selectChatRightPanelMode(\'browser\')"');
    expect(fallbackBlock).toContain('@open-team="emit(\'openTeamManagement\')"');
    // 窄屏顶部不挤出横向滚动
    expect(fallbackBlock).toContain("min-w-0");
    expect(fallbackBlock).toContain("overflow-hidden");
  });
});
