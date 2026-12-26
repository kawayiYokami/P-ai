// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import { i18n } from "../../../i18n";
import type { ChatConversationOverviewItem } from "../../../types/app";
import { applyTimerActivePush } from "../composables/use-timer-active-cache";
import PaiTimerSidebarPanel from "./PaiTimerSidebarPanel.vue";
import ChatConversationSidebar from "./ChatConversationSidebar.vue";

vi.mock("../../../services/tauri-api", async (importOriginal) => ({
  ...await importOriginal<typeof import("../../../services/tauri-api")>(),
  invokeTauri: vi.fn(async () => null),
}));

const cleanups: Array<() => void> = [];
const conversation = (id: string, automationCount = 0): ChatConversationOverviewItem => ({
  conversationId: id,
  title: `会话 ${id}`,
  kind: "local_unarchived",
  messageCount: 3,
  automationCount,
  previewMessages: [{ messageId: "old", role: "assistant", createdAt: "", textPreview: "最新对话摘要不应出现" }],
});
const timer = (id: string, conversationId: string | null, message = "定时提醒") => ({
  id, conversationId, message, enabled: true, runAt: "", createdAt: "",
});

async function mountPanel(items: ChatConversationOverviewItem[], searchQuery = "", extraProps: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const selected = vi.fn();
  const layoutChange = vi.fn();
  const props = reactive({ conversationItems: items, searchQuery, activeConversationId: "", onSelect: selected, onLayoutChange: layoutChange, ...extraProps });
  const app = createApp({ render: () => h(PaiTimerSidebarPanel, props) });
  app.use(i18n);
  app.mount(container);
  cleanups.push(() => { app.unmount(); container.remove(); });
  await nextTick();
  return { container, props, selected, layoutChange, rows: () => Array.from(container.querySelectorAll<HTMLButtonElement>(".timer-conversation-row")) };
}

beforeEach(() => applyTimerActivePush([]));
afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  applyTimerActivePush([]);
});

describe("定时器页的会话列表", () => {
  it("有任一任务即显示，每会话一项，固定双行摘要不被最新消息或运行态替换", async () => {
    applyTimerActivePush([timer("a-1", "a"), timer("a-2", "a"), timer("c-1", "c")]);
    const view = await mountPanel([
      conversation("a"), conversation("b", 3), { ...conversation("c", 2), runtimeState: "assistant_streaming" }, conversation("none"),
    ]);
    expect(view.rows()).toHaveLength(3);
    expect(view.rows().map((row) => row.children.length)).toEqual([2, 2, 2]);
    expect(view.rows()[0].textContent).toContain("有 2 个定时器 · 0 个自动化");
    expect(view.rows()[1].textContent).toContain("有 0 个定时器 · 3 个自动化");
    expect(view.rows()[2].textContent).toContain("有 1 个定时器 · 2 个自动化");
    expect(view.container.textContent).not.toContain("最新对话摘要");
    expect(view.container.textContent).not.toContain("会话 none");
  });

  it("远程与 ACP 会话按各自分类列出，有任务即可见且可切换", async () => {
    applyTimerActivePush([timer("remote-1", "remote"), timer("acp-1", "acp")]);
    const remote = {
      ...conversation("remote"),
      kind: "remote_im_contact" as const,
      remoteContactId: "contact-a",
      remoteContactDisplayName: "远程联系人",
      channelId: "channel-a",
      channelName: "微信",
    };
    const acp = { ...conversation("acp", 2), kind: "acp_session" as const, workspaceRootPath: "E:/work/acp-demo" };
    const view = await mountPanel([conversation("local", 1), remote, acp]);
    expect(view.rows()).toHaveLength(3);
    const sections = Array.from(view.container.querySelectorAll<HTMLElement>("section"));
    expect(sections.find((section) => section.textContent?.includes("微信"))?.textContent).toContain("远程联系人");
    expect(sections.find((section) => section.textContent?.includes("acp-demo"))?.textContent).toContain("会话 acp");
    view.rows().find((row) => row.dataset.conversationId === "remote")!.click();
    expect(view.selected).toHaveBeenCalledWith({ conversationId: "remote", kind: "remote_im_contact", remoteContactId: "contact-a" });
    view.rows().find((row) => row.dataset.conversationId === "acp")!.click();
    expect(view.selected).toHaveBeenCalledWith({ conversationId: "acp", kind: "acp_session", remoteContactId: undefined });
  });

  it("跟随侧栏保存的项目与渠道区段顺序", async () => {
    const alpha = { ...conversation("alpha", 1), workspaceRootPath: "E:/work/alpha", workspaceLabel: "项目甲" };
    const beta = { ...conversation("beta", 1), workspaceRootPath: "E:/work/beta", workspaceLabel: "项目乙" };
    const remoteA = {
      ...conversation("remote-a", 1),
      kind: "remote_im_contact" as const,
      remoteContactId: "contact-a",
      remoteContactDisplayName: "甲联系人",
      channelId: "a",
      channelName: "渠道甲",
    };
    const remoteB = {
      ...conversation("remote-b", 1),
      kind: "remote_im_contact" as const,
      remoteContactId: "contact-b",
      remoteContactDisplayName: "乙联系人",
      channelId: "b",
      channelName: "渠道乙",
    };
    const view = await mountPanel([alpha, beta, remoteA, remoteB], "", {
      grouping: "project",
      sectionOrders: {
        local: ["workspace:e:/work/beta", "workspace:e:/work/alpha"],
        contact: ["channel:b", "channel:a"],
      },
    });
    const titles = Array.from(view.container.querySelectorAll<HTMLElement>("section"))
      .map((section) => section.textContent || "");
    expect(titles[0]).toContain("项目乙");
    expect(titles[1]).toContain("项目甲");
    expect(titles[2]).toContain("渠道乙");
    expect(titles[3]).toContain("渠道甲");
  });

  it("会话按本地会话的项目分类分组，无任务的项目不出段", async () => {
    applyTimerActivePush([timer("t1", "alpha"), timer("t2", "beta")]);
    const defaultWorkspace = i18n.global.t("chat.defaultWorkspace");
    const view = await mountPanel([
      { ...conversation("alpha"), title: "甲会话", workspaceRootPath: "E:/work/alpha", workspaceLabel: "项目甲" },
      { ...conversation("beta", 2), title: "乙会话", workspaceRootPath: "E:/work/beta", workspaceLabel: "项目乙" },
      { ...conversation("gamma"), title: "丙会话", workspaceRootPath: "E:/work/gamma", workspaceLabel: "项目丙" },
      { ...conversation("loose", 1), title: "散会话" },
    ]);
    const sections = Array.from(view.container.querySelectorAll<HTMLElement>("section"));
    expect(sections).toHaveLength(3);
    const sectionOf = (title: string) => sections.find((section) => section.textContent?.includes(title));
    expect(sectionOf("项目甲")?.querySelectorAll(".timer-conversation-row")).toHaveLength(1);
    expect(sectionOf("项目甲")?.textContent).toContain("甲会话");
    expect(sectionOf("项目乙")?.textContent).toContain("乙会话");
    expect(sectionOf(defaultWorkspace)?.textContent).toContain("散会话");
    expect(view.container.textContent).not.toContain("丙会话");
  });

  it("综合分组下会话行显示人格头像，同组连续同智能体只首条可见", async () => {
    const avatarA = "data:image/png;base64,AAA";
    const avatarB = "data:image/png;base64,BBB";
    const project = { workspaceRootPath: "E:/work/alpha", workspaceLabel: "项目甲" };
    const view = await mountPanel([
      { ...conversation("a", 1), ...project, agentId: "agent-a" },
      { ...conversation("b", 1), ...project, agentId: "agent-a" },
      { ...conversation("c", 1), ...project, agentId: "agent-b" },
    ], "", {
      grouping: "mixed",
      personaNameMap: { "agent-a": "阿尔法", "agent-b": "贝塔" },
      personaAvatarUrlMap: { "agent-a": avatarA, "agent-b": avatarB },
    });
    const rows = view.rows();
    expect(rows).toHaveLength(3);
    expect(rows[0].querySelector("img")?.getAttribute("src")).toBe(avatarA);
    expect(rows[1].querySelector(".avatar")?.classList.contains("invisible")).toBe(true);
    expect(rows[2].querySelector("img")?.getAttribute("src")).toBe(avatarB);
  });

  it("智能体分组按人格分段，组头显示人格头像", async () => {
    const avatarA = "data:image/png;base64,AAA";
    const view = await mountPanel([
      { ...conversation("a", 1), agentId: "agent-a" },
      { ...conversation("b", 1), agentId: "agent-b" },
    ], "", {
      grouping: "agent",
      personaNameMap: { "agent-a": "阿尔法", "agent-b": "贝塔" },
      personaAvatarUrlMap: { "agent-a": avatarA },
    });
    const sections = Array.from(view.container.querySelectorAll<HTMLElement>("section"));
    expect(sections).toHaveLength(2);
    const alpha = sections.find((section) => section.textContent?.includes("阿尔法"));
    expect(alpha?.querySelector("img")?.getAttribute("src")).toBe(avatarA);
    expect(alpha?.textContent).toContain("会话 a");
    expect(sections.find((section) => section.textContent?.includes("贝塔"))?.textContent).toContain("会话 b");
  });

  it("全局定时器合入系统通知会话，不重复创建系统行", async () => {
    applyTimerActivePush([timer("global", null), timer("system", "system")]);
    const view = await mountPanel([{ ...conversation("system", 1), isSystemNotificationConversation: true }]);
    expect(view.rows()).toHaveLength(1);
    expect(view.rows()[0].textContent).toContain("系统通知");
    expect(view.rows()[0].textContent).toContain("有 2 个定时器 · 1 个自动化");
    view.rows()[0].click();
    expect(view.selected.mock.calls[0][0].conversationId).toBe("system");
  });

  it("系统概览未到达及未知会话的定时器不会丢失，也不会误打开其它会话", async () => {
    applyTimerActivePush([timer("global", null), timer("missing", "missing")]);
    const view = await mountPanel([]);
    expect(view.rows()).toHaveLength(2);
    expect(view.container.textContent).toContain("系统通知");
    expect(view.container.textContent).toContain("未知会话");
    expect(view.rows().every((row) => row.disabled)).toBe(true);
    for (const row of view.rows()) row.click();
    expect(view.selected).not.toHaveBeenCalled();
  });

  it("概览计数与定时器推送变化后立即加入、更新或移除，并通知滚动布局", async () => {
    const view = await mountPanel([conversation("a")]);
    expect(view.rows()).toHaveLength(0);
    view.props.conversationItems = [conversation("a", 2)];
    await nextTick();
    expect(view.rows()[0].textContent).toContain("2 个自动化");
    applyTimerActivePush([timer("one", "a")]);
    await nextTick();
    expect(view.rows()[0].textContent).toContain("有 1 个定时器 · 2 个自动化");
    view.props.conversationItems = [conversation("a")];
    await nextTick();
    expect(view.rows()).toHaveLength(1);
    applyTimerActivePush([]);
    await nextTick();
    expect(view.rows()).toHaveLength(0);
    expect(view.layoutChange).toHaveBeenCalled();
  });

  it("搜索定时器内容时展示整条会话的总数，不只统计命中的定时器", async () => {
    applyTimerActivePush([timer("one", "a", "吃饭"), timer("two", "a", "喝水")]);
    const view = await mountPanel([conversation("a", 1), conversation("b", 3)], "吃饭");
    expect(view.rows()).toHaveLength(1);
    expect(view.rows()[0].textContent).toContain("有 2 个定时器 · 1 个自动化");
    view.props.searchQuery = "会话 b";
    await nextTick();
    expect(view.rows()).toHaveLength(1);
    expect(view.rows()[0].textContent).toContain("3 个自动化");
    view.props.searchQuery = "没有匹配";
    await nextTick();
    expect(view.rows()).toHaveLength(0);
    expect(view.container.textContent).toContain(i18n.global.t("chat.timerSidebar.searchEmpty"));
  });

  it("没有任务时显示新的会话空态", async () => {
    const view = await mountPanel([conversation("none")]);
    expect(view.container.textContent).toContain(i18n.global.t("chat.timerSidebar.empty"));
  });

  it("真实侧栏的定时器页点击会话会向外发送 select", async () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const selected = vi.fn();
    const app = createApp({ render: () => h(ChatConversationSidebar, {
      items: [conversation("a", 1)], activeConversationId: "a", activeTab: "timer",
      userAlias: "用户", userAvatarUrl: "", personaNameMap: {}, personaAvatarUrlMap: {},
      chatModelOptions: [], apiProviders: [], onSelect: selected,
    }) });
    app.use(i18n);
    app.mount(container);
    cleanups.push(() => { app.unmount(); container.remove(); });
    await nextTick();
    container.querySelector<HTMLButtonElement>(".timer-conversation-row")!.click();
    expect(selected).toHaveBeenCalledWith({ conversationId: "a", kind: "local_unarchived", remoteContactId: undefined });
  });
});
