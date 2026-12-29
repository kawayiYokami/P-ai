// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../i18n";
import TeamRecruitMenu from "./TeamRecruitMenu.vue";
import type { AgentPersonaOption } from "../../shared/agent-persona-options";

/**
 * 守卫：队员栏加号是「招募」，不是「新建空白会话」。
 *
 * 三件事必须同时成立，少一件用户就会招到不该招的人或点出空面板：
 * 1) 队长本人在下拉里被排掉（后端也会拒，但不能让用户点了才看到红字）
 * 2) 点一项抛 recruit，交给上层走那条既有的招募命令
 * 3) 招募失败时错误摊在面板里，面板不收，能原地重试
 */

function option(agentId: string, name = agentId): AgentPersonaOption {
  return {
    id: agentId,
    agentId,
    agentName: name,
    label: name,
    name,
    ownerAgentId: agentId,
    ownerName: name,
    childAgentIds: [],
  };
}

function mountMenu(props: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const recruited: string[] = [];
  const app = createApp({
    render: () =>
      h(TeamRecruitMenu, {
        options: [option("agent-leader"), option("agent-mona", "莫娜"), option("agent-wang", "王工")],
        leaderAgentId: "agent-leader",
        ...props,
        onRecruit: (agentId: string) => {
          recruited.push(agentId);
        },
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    recruited,
    /** 面板 Teleport 到 body，查它要出 container */
    panelRows: () => Array.from(document.body.querySelectorAll<HTMLElement>("[data-team-recruit-agent]")),
    openPanel: async () => {
      const trigger = container.querySelector<HTMLElement>("[data-team-recruit-trigger]");
      if (!trigger) throw new Error("招募触发按钮不存在");
      trigger.click();
      await nextTick();
      // Reka 的 Popover 走 Portal + 延迟测量，happy-dom 下要多等一个宏任务才能看到面板。
      await new Promise((resolve) => setTimeout(resolve, 0));
      await nextTick();
    },
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("队员栏加号下拉", () => {
  it("下拉里没有队长，其余智能体一人一行", async () => {
    const menu = mountMenu();
    await menu.openPanel();

    const ids = menu.panelRows().map((row) => row.dataset.teamRecruitAgent);
    expect(ids).toEqual(["agent-mona", "agent-wang"]);
    expect(ids).not.toContain("agent-leader");

    menu.unmount();
  });

  it("点一项抛 recruit，带上该项的 agentId", async () => {
    const menu = mountMenu();
    await menu.openPanel();

    const row = menu.panelRows().find((item) => item.dataset.teamRecruitAgent === "agent-wang");
    if (!row) throw new Error("王工那一行不存在");
    row.click();
    await nextTick();

    expect(menu.recruited).toEqual(["agent-wang"]);

    menu.unmount();
  });

  it("忙碌时行不可点，避免重复提交", async () => {
    const menu = mountMenu({ busy: true });
    await menu.openPanel();

    const rows = menu.panelRows();
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.every((row) => (row as HTMLButtonElement).disabled)).toBe(true);

    menu.unmount();
  });

  it("招募失败时错误摊在面板里，面板保持打开可重试", async () => {
    const failed = mountMenu({ errorText: "队员智能体不存在：agent-x" });
    await failed.openPanel();

    expect(document.body.textContent).toContain("队员智能体不存在：agent-x");
    // 错误状态下列表仍可点（重试），不是只剩一行红字
    expect(failed.panelRows().length).toBeGreaterThan(0);

    failed.unmount();
  });

  it("可招募名单为空时写空态，不显示一张空白面板", async () => {
    const menu = mountMenu({ options: [option("agent-leader")], leaderAgentId: "agent-leader" });
    await menu.openPanel();

    expect(menu.panelRows()).toHaveLength(0);
    expect(document.body.textContent).toContain("没有可招募的智能体");

    menu.unmount();
  });
});
