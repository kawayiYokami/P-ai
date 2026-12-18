// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { createApp, createSSRApp, h, nextTick } from "vue";
import { renderToString } from "vue/server-renderer";
import TeamMemberTileGrid from "./TeamMemberTileGrid.vue";
import { teamMemberWorkRank, type TeamMemberTileItem } from "./team-member-tile";
import { i18n } from "../../../i18n";

/**
 * 磁贴的口径：
 * 有在办议题就直接写「#3 标题」，没有才显示自己的运行时三态。
 * 议题状态不再单独占一只徽章；队员名从会话绑定的 agent 取，不读会话标题。
 */
async function render(
  items: TeamMemberTileItem[],
  extraProps: Record<string, unknown> = {},
): Promise<string> {
  const app = createSSRApp({
    render: () => h(TeamMemberTileGrid, { members: items, ...extraProps }),
  });
  app.use(i18n);
  return renderToString(app);
}

/**
 * 去掉 HTML 注释后的可见部分。
 * 模板注释里就写着「负责」「忙碌」这些词，SSR 会原样输出注释，
 * 拿整段 HTML 做 toContain / not.toContain 等于在断言注释，改一句说明就能让测试红掉。
 */
function visibleHtml(html: string): string {
  return html.replace(/<!--[\s\S]*?-->/g, "");
}

/** 只取徽章元素自己的正文 */
function badgeTexts(html: string): string[] {
  return [...visibleHtml(html).matchAll(/class="[^"]*\bbadge\b[^"]*"[^>]*>([^<]*)</g)]
    .map((match) => match[1].trim())
    .filter((text) => text.length > 0);
}

function member(overrides: Partial<TeamMemberTileItem> = {}): TeamMemberTileItem {
  return {
    conversationId: "conv-member",
    title: "李工",
    teamName: "李工",
    agentName: "李工",
    ...overrides,
  };
}

describe("TeamMemberTileGrid 状态口径", () => {
  it("名下有一条在办议题时，正文写标题、编号放行尾（转圈之前）", async () => {
    const html = visibleHtml(
      await render([
        member({
          activeIssue: { number: 3, title: "修复登录超时", status: "in_progress" },
          runtimeState: "assistant_streaming",
          memberState: "busy",
        }),
      ]),
    );
    expect(html).not.toContain("#3 修复登录超时");
    expect(html).toContain("修复登录超时");
    // 编号排在标题之后，且紧挨在转圈之前
    const titlePos = html.indexOf("修复登录超时");
    const numberPos = html.indexOf("#3");
    const loadingPos = html.indexOf("app-loading");
    expect(numberPos).toBeGreaterThan(titlePos);
    expect(numberPos).toBeLessThan(loadingPos);
    expect(html).not.toContain("负责");
    // 议题状态不再单独占一只徽章：解决中 / 待审这些词不该出现在磁贴上
    expect(html).not.toContain("解决中");
    expect(badgeTexts(html)).toEqual([]);
  });

  it("有议题但议题标题为空时，只写编号", async () => {
    const html = visibleHtml(
      await render([member({ activeIssue: { number: 7, title: "  ", status: "blocked" } })]),
    );
    expect(html).toContain("#7");
  });

  it("没有议题时不写工作内容，只显示运行时状态：忙碌", async () => {
    const html = visibleHtml(await render([member({ memberState: "busy" })]));
    expect(html).not.toContain("负责");
    expect(badgeTexts(html)).toEqual(["忙碌"]);
  });

  it("没有议题时显示运行时状态：空闲", async () => {
    const html = await render([member({ memberState: "idle" })]);
    expect(badgeTexts(html)).toEqual(["空闲"]);
  });

  it("没有议题时显示运行时状态：出错", async () => {
    const html = await render([member({ memberState: "error" })]);
    expect(badgeTexts(html)).toEqual(["出错"]);
  });

  it("运行时状态字段缺失时按空闲兜底，不显示空徽章", async () => {
    const html = await render([member()]);
    expect(badgeTexts(html)).toEqual(["空闲"]);
  });

  it("调度进行中时最右边挂转圈，有议题也不被顶掉", async () => {
    const html = await render([
      member({
        activeIssue: { number: 3, title: "修复登录超时", status: "in_progress" },
        runtimeState: "assistant_streaming",
      }),
    ]);
    expect(html).toContain("app-loading");
  });

  it("队员名优先取名册显示名（含多实例编号），不取会话标题", async () => {
    const html = visibleHtml(
      await render([member({ agentName: "莫娜", teamName: "莫娜 #2", title: "修复登录超时" })]),
    );
    expect(html).toContain("莫娜 #2");
    // 标题是内容标题，拿来当名字会让队员名随话题变
    expect(html).not.toContain("修复登录超时");
  });

  it("名册显示名缺失时退回 agent 名", async () => {
    const html = visibleHtml(
      await render([member({ agentName: "王工", teamName: "", title: "补文档" })]),
    );
    expect(html).toContain("王工");
    expect(html).not.toContain("补文档");
  });

  it("选择面板开启折叠后，无议题且不在工作的队员归入已结束组", async () => {
    const html = visibleHtml(
      await render(
        [
          member({
            conversationId: "active-issue",
            teamName: "有议题",
            memberState: "idle",
            activeIssue: { number: 3, title: "修复登录超时", status: "in_progress" },
          }),
          member({
            conversationId: "active-busy",
            teamName: "运行中",
            runtimeState: "assistant_streaming",
          }),
          member({
            conversationId: "active-state",
            teamName: "忙态",
            memberState: "busy",
          }),
          member({ conversationId: "done-idle", teamName: "空闲队员", memberState: "idle" }),
          member({ conversationId: "done-error", teamName: "出错队员", memberState: "error" }),
        ],
        { collapseFinished: true },
      ),
    );

    const activeStart = html.indexOf('data-team-member-group="active"');
    const finishedStart = html.indexOf('data-team-member-group="finished"');
    expect(activeStart).toBeGreaterThan(-1);
    expect(finishedStart).toBeGreaterThan(activeStart);

    const activeHtml = html.slice(activeStart, finishedStart);
    expect(activeHtml).toContain("有议题");
    expect(activeHtml).toContain("运行中");
    expect(activeHtml).toContain("忙态");
    expect(activeHtml).not.toContain("已结束");
    expect(activeHtml).not.toContain("空闲队员");

    const finishedHtml = html.slice(finishedStart);
    expect(finishedHtml).toContain("已结束");
    expect(finishedHtml).toContain("is-collapsed");
    expect(finishedHtml).toContain("空闲队员");
    expect(finishedHtml).toContain("出错队员");
    expect(badgeTexts(finishedHtml)).toEqual(["出错"]);
  });

  it("已结束折叠组默认收起，点击折叠头可展开", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const app = createApp({
      render: () => h(TeamMemberTileGrid, {
        members: [
          member({
            conversationId: "active",
            teamName: "有议题",
            activeIssue: { number: 3, title: "修复登录超时", status: "in_progress" },
          }),
          member({ conversationId: "done", teamName: "已结束队员", memberState: "idle" }),
        ],
        collapseFinished: true,
      }),
    });
    app.use(i18n);
    app.mount(container);
    await nextTick();

    const group = container.querySelector('[data-team-member-group="finished"]') as HTMLElement;
    const shell = group.querySelector(".collapsible-group-shell") as HTMLElement;
    expect(shell.className).toContain("is-collapsed");
    expect(group.textContent).toContain("已结束");

    (group.querySelector('[role="button"]') as HTMLElement).click();
    await nextTick();
    expect(shell.className).not.toContain("is-collapsed");

    app.unmount();
    container.remove();
  });

  it("默认不分组，首页队伍块不出现已结束折叠头", async () => {
    const html = visibleHtml(
      await render([member({ conversationId: "done", teamName: "空闲队员", memberState: "idle" })]),
    );
    expect(html).not.toContain("已结束");
    expect(html).not.toContain('data-team-member-group="finished"');
    expect(badgeTexts(html)).toEqual(["空闲"]);
  });

  it("teamMemberWorkRank 工作状态权重：有议题或忙碌靠前，空闲靠后", () => {
    const busyAndIssue = member({
      runtimeState: "assistant_streaming",
      activeIssue: { number: 1, title: "任务", status: "in_progress" },
    });
    const busyOnly = member({ runtimeState: "assistant_streaming" });
    const issueOnly = member({ activeIssue: { number: 2, title: "任务", status: "in_progress" } });
    const errorOnly = member({ memberState: "error" });
    const idle = member({ memberState: "idle" });

    expect(teamMemberWorkRank(busyAndIssue)).toBe(0);
    expect(teamMemberWorkRank(busyOnly)).toBe(1);
    expect(teamMemberWorkRank(issueOnly)).toBe(2);
    expect(teamMemberWorkRank(errorOnly)).toBe(3);
    expect(teamMemberWorkRank(idle)).toBe(4);
  });
});
