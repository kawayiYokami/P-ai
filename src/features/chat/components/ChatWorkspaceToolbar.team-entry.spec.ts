// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../i18n";
import type { TeamMemberTileItem } from "./team-member-tile";

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    onTransportNotification: vi.fn(() => () => {}),
  };
});

import ChatWorkspaceToolbar from "./ChatWorkspaceToolbar.vue";

/**
 * 守卫：工具栏右侧那颗队友按钮是「直接打开队友会话」的入口。
 *
 * 之前这个入口只存在于首页磁贴；在会话里想看一眼某个队员必须回到首页。
 * 三条口径钉在这里：按钮任何时候都要在（不看会话能不能拥有名册）、
 * 点一行抛 selectTeamMember 并收起面板、没有队员时写空态而不是一张空白色板。
 */

function member(overrides: Partial<TeamMemberTileItem> = {}): TeamMemberTileItem {
  return {
    conversationId: "conv-member",
    title: "李工",
    teamName: "李工",
    agentName: "李工",
    memberState: "idle",
    ...overrides,
  };
}

function mountToolbar(props: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const opened: string[] = [];
  const app = createApp({
    render: () =>
      h(ChatWorkspaceToolbar, {
        chatting: false,
        frozen: false,
        workspaceButtonLabel: "工作区",
        workspaceButtonName: "easy_call_ai",
        teamMembers: [member()],
        ...props,
        onSelectTeamMember: (conversationId: string) => {
          opened.push(conversationId);
        },
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    opened,
    trigger: () => container.querySelector<HTMLElement>("[data-team-entry-trigger]"),
    openPanel: async () => {
      const trigger = container.querySelector<HTMLElement>("[data-team-entry-trigger]");
      if (!trigger) throw new Error("队友按钮不存在");
      trigger.click();
      await nextTick();
      // Reka 的 Popover 走 Portal + 延迟测量，happy-dom 下要多等一个宏任务才能看到面板。
      await new Promise((resolve) => setTimeout(resolve, 0));
      await nextTick();
    },
    memberRows: () => Array.from(document.body.querySelectorAll<HTMLElement>("[data-team-member-row]")),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("输入面板工具栏的队友入口", () => {
  it("能拥有名册的会话显示队友按钮，点一下展开队员列表", async () => {
    const toolbar = mountToolbar();
    expect(toolbar.trigger()).not.toBeNull();

    await toolbar.openPanel();
    expect(toolbar.memberRows()).toHaveLength(1);
    expect(document.body.textContent).toContain("李工");

    toolbar.unmount();
  });

  it("任何时候都显示队友按钮，不依赖会话能否拥有名册", async () => {
    // 群聊 / 追问这类会话（teamVisible = false）以前会把按钮藏起来，现在一律常驻
    const toolbar = mountToolbar({ teamMembers: [] });
    expect(toolbar.trigger()).not.toBeNull();

    await toolbar.openPanel();
    expect(toolbar.memberRows()).toHaveLength(0);
    expect(document.body.textContent).toContain("队伍里还没有队员");

    toolbar.unmount();
  });

  it("点某一队员抛 selectTeamMember，并收起面板", async () => {
    const toolbar = mountToolbar();
    await toolbar.openPanel();

    const row = toolbar.memberRows()[0];
    row.click();
    await nextTick();
    await new Promise((resolve) => setTimeout(resolve, 0));
    await nextTick();

    expect(toolbar.opened).toEqual(["conv-member"]);
    // 面板收起：列表不再挂在文档里
    expect(toolbar.memberRows()).toHaveLength(0);

    toolbar.unmount();
  });

  it("队伍里没有队员时写空态", async () => {
    const toolbar = mountToolbar({ teamMembers: [] });
    await toolbar.openPanel();

    expect(toolbar.memberRows()).toHaveLength(0);
    expect(document.body.textContent).toContain("队伍里还没有队员");

    toolbar.unmount();
  });
});
