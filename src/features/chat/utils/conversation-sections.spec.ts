import { describe, expect, it } from "vitest";
import {
  applyConversationSectionOrder,
  buildCategoryConversationSections,
  buildConversationSections,
  buildRecentConversationSections,
  canonicalWorkspaceRootForComparison,
  conversationCountWithinHours,
  filterConversationsWithinHours,
  recentCandidateItemsForTab,
  recentLoadMoreCount,
  setRecentLoadMoreCount,
  type ConversationSection,
  type ConversationSectionTitles,
} from "./conversation-sections";
import type { ChatConversationOverviewItem } from "../../../types/app";

const titles: ConversationSectionTitles = {
  recent: "最近",
  pinned: "置顶",
  other: "其他",
  defaultWorkspace: "默认工作区",
  currentProject: "当前项目",
  unknownPersona: "未指定人格",
};

function item(overrides: Partial<ChatConversationOverviewItem> & { conversationId: string }): ChatConversationOverviewItem {
  return {
    kind: "local_unarchived",
    title: "",
    lastMessageAt: "",
    updatedAt: "",
    unreadCount: 0,
    isPinned: false,
    ...overrides,
  } as ChatConversationOverviewItem;
}

function ids(sections: ReturnType<typeof buildConversationSections>): string[] {
  return sections.flatMap((section) => section.items.map((entry) => entry.conversationId));
}

describe("buildConversationSections", () => {
  it("置顶会话排在最前，其次最近会话，最后按工作区分组", () => {
    const items = [
      item({ conversationId: "old", lastMessageAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z" }),
      item({ conversationId: "new", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "pinned-old", lastMessageAt: "2025-01-01T00:00:00Z", updatedAt: "2025-01-01T00:00:00Z", isPinned: true }),
      item({ conversationId: "ws", lastMessageAt: "2026-07-01T00:00:00Z", updatedAt: "2026-07-01T00:00:00Z", workspaceRootPath: "E:/work/proj" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN" });
    const order = ids(sections);
    expect(order).toContain("new");
    expect(order).toContain("old");
    expect(order).toContain("ws");
    // 置顶会话不再单列，留在所属工作区分组内并按置顶优先排序
    expect(sections.some((section) => section.key === "pinned")).toBe(false);
    expect(sections.find((section) => section.key === "workspace:__default__")?.items.map((entry) => entry.conversationId))
      .toEqual(["pinned-old", "new", "old"]);
    expect(sections.find((section) => section.key.startsWith("workspace:e:"))?.items.map((entry) => entry.conversationId)).toEqual(["ws"]);
  });

  it("contact 标签下只显示远程联系人会话", () => {
    const items = [
      item({ conversationId: "local", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "remote", kind: "remote_im_contact", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z", channelName: "频道A" }),
    ];
    const sections = buildConversationSections(items, { tab: "contact", titles, locale: "zh-CN" });
    expect(ids(sections)).not.toContain("local");
    expect(ids(sections)).toContain("remote");
  });

  it("会话草稿非 active 时从所有分组消失", () => {
    const items = [
      item({ conversationId: "normal", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "draft-hidden", isDraft: true, lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z" }),
      item({ conversationId: "draft-pinned", isDraft: true, isPinned: true, lastMessageAt: "2026-08-03T00:00:00Z", updatedAt: "2026-08-03T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN" });
    expect(ids(sections)).not.toContain("draft-hidden");
    expect(ids(sections)).not.toContain("draft-pinned");
  });

  it("会话草稿 active 时只进入最近分组，不进置顶/当前项目/工作区分组", () => {
    const items = [
      item({ conversationId: "normal", lastMessageAt: "2026-07-01T00:00:00Z", updatedAt: "2026-07-01T00:00:00Z" }),
      item({ conversationId: "draft-active", isDraft: true, lastMessageAt: "2026-08-05T00:00:00Z", updatedAt: "2026-08-05T00:00:00Z", workspaceRootPath: "E:/work/proj" }),
      item({ conversationId: "ws", lastMessageAt: "2026-08-04T00:00:00Z", updatedAt: "2026-08-04T00:00:00Z", workspaceRootPath: "E:/work/proj" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "E:/work/proj",
      activeConversationId: "draft-active",
    });
    const recentIds = sections.find((section) => section.key === "recent")?.items.map((entry) => entry.conversationId) || [];
    expect(recentIds).toContain("draft-active");
    expect(sections.find((section) => section.key === "current-project")?.items.map((entry) => entry.conversationId)).toEqual(["ws"]);
    expect(ids(sections).filter((id) => id === "draft-active")).toHaveLength(1);
  });

  it("非 contact 标签下排除远程联系人会话", () => {
    const items = [
      item({ conversationId: "local", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "remote", kind: "remote_im_contact", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN" });
    expect(ids(sections)).not.toContain("remote");
    expect(ids(sections)).toContain("local");
  });

  it("空列表不产生任何分区", () => {
    const sections = buildConversationSections([], { tab: "local", titles, locale: "zh-CN" });
    expect(sections).toEqual([]);
  });

  it("传入当前工作区时生成「当前项目」分组并剔除重复项", () => {
    const items = [
      item({ conversationId: "project-a", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z", workspaceRootPath: "E:/work/proj" }),
      item({ conversationId: "project-b", lastMessageAt: "2026-08-03T00:00:00Z", updatedAt: "2026-08-03T00:00:00Z", workspaceRootPath: "e:\\work\\proj\\" }),
      item({ conversationId: "other-ws", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z", workspaceRootPath: "E:/work/other" }),
      item({ conversationId: "no-ws", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "E:/work/proj",
    });

    const currentProject = sections.find((section) => section.key === "current-project");
    expect(currentProject?.title).toBe("当前项目");
    expect(currentProject?.items.map((entry) => entry.conversationId)).toEqual(["project-b", "project-a"]);

    const allOtherIds = new Set(
      sections
        .filter((section) => section.key !== "current-project")
        .flatMap((section) => section.items.map((entry) => entry.conversationId)),
    );
    expect(allOtherIds).not.toContain("project-a");
    expect(allOtherIds).not.toContain("project-b");
    expect(allOtherIds).toContain("other-ws");
    expect(allOtherIds).toContain("no-ws");
  });

  it("当前工作区带 Windows 扩展长度前缀时仍能匹配普通路径的会话", () => {
    const items = [
      item({ conversationId: "project-a", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z", workspaceRootPath: "E:/work/proj" }),
      item({ conversationId: "other-ws", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z", workspaceRootPath: "E:/work/other" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "\\\\?\\E:\\work\\proj",
    });
    const currentProject = sections.find((section) => section.key === "current-project");
    expect(currentProject?.items.map((entry) => entry.conversationId)).toEqual(["project-a"]);
  });

  it("当前工作区无匹配会话时仍生成空的「当前项目」分组", () => {
    const items = [
      item({ conversationId: "other-ws", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z", workspaceRootPath: "E:/work/other" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "E:/work/proj",
    });
    const currentProject = sections.find((section) => section.key === "current-project");
    expect(currentProject).toBeDefined();
    expect(currentProject?.items).toEqual([]);
    expect(ids(sections)).toContain("other-ws");
  });

  it("不传当前工作区时保持原有分组行为", () => {
    const items = [
      item({ conversationId: "ws", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z", workspaceRootPath: "E:/work/proj" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN" });
    expect(sections.some((section) => section.key === "current-project")).toBe(false);
    expect(sections.some((section) => section.key.startsWith("workspace:"))).toBe(true);
  });

  it("最近会话分组包含全部候选条目，可持续加载更多直到展开完毕", () => {
    const items = Array.from({ length: 12 }, (_, index) =>
      item({
        conversationId: `recent-${index}`,
        lastMessageAt: `2026-08-0${(index % 9) + 1}T0${(index % 9) + 1}:00:00Z`,
        updatedAt: `2026-08-0${(index % 9) + 1}T0${(index % 9) + 1}:00:00Z`,
      }),
    );
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN" });
    const recentSection = sections.find((section) => section.key === "recent");
    expect(recentSection?.items.length).toBe(12);
  });

  it("最近会话分组始终包含置顶会话（含落在当前项目里的置顶会话）", () => {
    const items = [
      item({ conversationId: "pinned", isPinned: true, lastMessageAt: "2026-08-05T00:00:00Z", updatedAt: "2026-08-05T00:00:00Z" }),
      item({ conversationId: "pinned-current", isPinned: true, workspaceRootPath: "E:/work/proj", lastMessageAt: "2026-08-04T00:00:00Z", updatedAt: "2026-08-04T00:00:00Z" }),
      item({ conversationId: "normal", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "E:/work/proj",
    });
    const recentIds = sections.find((section) => section.key === "recent")?.items.map((entry) => entry.conversationId) || [];
    expect(recentIds).toContain("pinned");
    expect(recentIds).toContain("pinned-current");
    expect(recentIds).toContain("normal");
  });

  it("置顶区只放系统通知会话，普通置顶会话留在所属分组", () => {
    const items = [
      item({ conversationId: "sys", isSystemNotificationConversation: true, lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "pinned", isPinned: true, lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z", workspaceRootPath: "E:/work/proj" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN" });
    expect(sections.find((section) => section.key === "pinned")?.items.map((entry) => entry.conversationId)).toEqual(["sys"]);
    expect(sections.find((section) => section.key.startsWith("workspace:e:"))?.items.map((entry) => entry.conversationId)).toEqual(["pinned"]);
  });

  it("host 为工作树路径时，仓库根与同仓库工作树会话均归入当前项目", () => {
    const items = [
      item({ conversationId: "repo-root", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z", workspaceRootPath: "E:/work/proj" }),
      item({ conversationId: "worktree-sibling", lastMessageAt: "2026-08-03T00:00:00Z", updatedAt: "2026-08-03T00:00:00Z", workspaceRootPath: "E:/work/proj/.pai/.worktree/def456" }),
      item({ conversationId: "other", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z", workspaceRootPath: "E:/work/other" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "E:/work/proj/.pai/.worktree/abc123",
    });
    const currentProject = sections.find((section) => section.key === "current-project");
    expect(currentProject?.items.map((entry) => entry.conversationId).sort()).toEqual(["repo-root", "worktree-sibling"].sort());
  });

  it("host 为仓库根时，工作树会话亦归入当前项目（双向归一）", () => {
    const items = [
      item({ conversationId: "worktree-a", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z", workspaceRootPath: "E:/work/proj/.pai/.worktree/abc123" }),
      item({ conversationId: "other", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z", workspaceRootPath: "E:/work/other" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "E:/work/proj",
    });
    const currentProject = sections.find((section) => section.key === "current-project");
    expect(currentProject?.items.map((entry) => entry.conversationId)).toEqual(["worktree-a"]);
  });

  it("host 工作树带扩展前缀与大小写差异仍能归一", () => {
    const items = [
      item({ conversationId: "repo-root", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z", workspaceRootPath: "e:/work/proj" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "\\\\?\\E:\\work\\proj\\.pai\\.worktree\\abc123",
    });
    const currentProject = sections.find((section) => section.key === "current-project");
    expect(currentProject?.items.map((entry) => entry.conversationId)).toEqual(["repo-root"]);
  });

  it("不同仓库的工作树不串台", () => {
    const items = [
      item({ conversationId: "other-worktree", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z", workspaceRootPath: "E:/work/other/.pai/.worktree/xyz" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      currentWorkspaceRootPath: "E:/work/proj/.pai/.worktree/abc123",
    });
    const currentProject = sections.find((section) => section.key === "current-project");
    expect(currentProject?.items).toEqual([]);
  });
});

describe("canonicalWorkspaceRootForComparison", () => {
  it("回溯 .pai/.worktree 段到仓库根，大小写与分隔符归一", () => {
    expect(canonicalWorkspaceRootForComparison("E:\\work\\proj\\.pai\\.worktree\\abc123")).toBe("e:/work/proj");
    expect(canonicalWorkspaceRootForComparison("E:/work/proj/.pai/.worktree/")).toBe("e:/work/proj");
    expect(canonicalWorkspaceRootForComparison("E:/work/proj/.pai/worktree/feature-x")).toBe("e:/work/proj");
    expect(canonicalWorkspaceRootForComparison("\\\\?\\E:\\work\\proj")).toBe("e:/work/proj");
    expect(canonicalWorkspaceRootForComparison("E:/work/proj")).toBe("e:/work/proj");
  });

  it("非工作树路径保持归一化但不截断", () => {
    expect(canonicalWorkspaceRootForComparison("E:/work/proj/sub/dir/")).toBe("e:/work/proj/sub/dir");
  });
});

describe("conversationCountWithinHours", () => {
  it("只统计时间窗口内活跃的会话，早于窗口的条目即停止计数", () => {
    const now = new Date(2026, 7, 17, 17, 0, 0);
    const items = [
      item({ conversationId: "a", lastMessageAt: new Date(2026, 7, 17, 15, 0, 0).toISOString() }),
      item({ conversationId: "b", lastMessageAt: new Date(2026, 7, 17, 5, 0, 0).toISOString() }),
      item({ conversationId: "c", lastMessageAt: new Date(2026, 7, 17, 3, 0, 0).toISOString() }),
    ];
    expect(conversationCountWithinHours(items, 12, now.getTime())).toBe(2);
  });

  it("窗口内没有活跃会话时返回 0，由调用方以至少 5 条兜底", () => {
    const now = new Date(2026, 7, 17, 17, 0, 0);
    const items = [
      item({ conversationId: "a", lastMessageAt: new Date(2026, 7, 16, 12, 0, 0).toISOString() }),
    ];
    expect(conversationCountWithinHours(items, 12, now.getTime())).toBe(0);
  });

  it("小时数非正时视为不限制，返回全部条数", () => {
    const items = [
      item({ conversationId: "a", lastMessageAt: new Date(2026, 7, 16, 12, 0, 0).toISOString() }),
      item({ conversationId: "b", lastMessageAt: new Date(2026, 7, 10, 12, 0, 0).toISOString() }),
    ];
    expect(conversationCountWithinHours(items, 0)).toBe(2);
  });
});

describe("applyConversationSectionOrder", () => {
  it("应按已保存顺序排列并追加新分区到末尾", () => {
    const sections = [
      { key: "workspace:b", title: "B", items: [] },
      { key: "workspace:c", title: "C", items: [] },
      { key: "workspace:a", title: "A", items: [] },
    ] satisfies ConversationSection[];

    const result = applyConversationSectionOrder(sections, ["workspace:a", "workspace:b"]);

    expect(result.sections.map((section) => section.key)).toEqual([
      "workspace:a",
      "workspace:b",
      "workspace:c",
    ]);
    expect(result.nextOrder).toEqual([
      "workspace:a",
      "workspace:b",
      "workspace:c",
    ]);
    expect(result.changed).toBe(true);
  });

  it("应忽略已保存顺序中不存在的 key 并保持剩余稳定顺序", () => {
    const sections = [
      { key: "workspace:b", title: "B", items: [] },
      { key: "workspace:a", title: "A", items: [] },
    ] satisfies ConversationSection[];

    const result = applyConversationSectionOrder(sections, ["workspace:gone", "workspace:a", "workspace:b"]);

    expect(result.sections.map((section) => section.key)).toEqual([
      "workspace:a",
      "workspace:b",
    ]);
    expect(result.nextOrder).toEqual([
      "workspace:a",
      "workspace:b",
    ]);
    expect(result.changed).toBe(true);
  });

  it("顺序未变化时 changed 为 false", () => {
    const sections = [
      { key: "pinned", title: "置顶", items: [] },
      { key: "workspace:a", title: "A", items: [] },
    ] satisfies ConversationSection[];

    const result = applyConversationSectionOrder(sections, ["pinned", "workspace:a"]);

    expect(result.changed).toBe(false);
  });

  it("当前项目分组固定在置顶与最近之间，不因旧排序被挤到末尾", () => {
    const sections = [
      { key: "workspace:b", title: "B", items: [] },
      { key: "recent", title: "最近", items: [] },
      { key: "current-project", title: "当前项目", items: [] },
      { key: "pinned", title: "置顶", items: [] },
      { key: "workspace:a", title: "A", items: [] },
    ] satisfies ConversationSection[];

    const result = applyConversationSectionOrder(sections, ["pinned", "recent", "workspace:b", "workspace:a"]);

    expect(result.sections.map((section) => section.key)).toEqual([
      "pinned",
      "current-project",
      "recent",
      "workspace:b",
      "workspace:a",
    ]);
    expect(result.nextOrder).toEqual([
      "pinned",
      "current-project",
      "recent",
      "workspace:b",
      "workspace:a",
    ]);
    expect(result.changed).toBe(true);
  });
});

describe("人格分组模式", () => {
  const personaNameMap = { "persona-nahida": "纳西妲", "persona-x": "空白" };

  it("按 agentId 归入人格分组，组标题取人格名", () => {
    const items = [
      item({ conversationId: "a1", agentId: "persona-nahida", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "a2", agentId: "persona-nahida", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z" }),
      item({ conversationId: "b1", agentId: "persona-x", lastMessageAt: "2026-08-03T00:00:00Z", updatedAt: "2026-08-03T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN", grouping: "persona", personaNameMap });
    const byTitle = new Map(
      sections
        .filter((section) => section.key.startsWith("persona:"))
        .map((section) => [section.title, section.items.map((entry) => entry.conversationId)]),
    );
    expect(byTitle.get("纳西妲")).toEqual(["a2", "a1"]);
    expect(byTitle.get("空白")).toEqual(["b1"]);
  });

  it("无 agentId 的会话归入未指定人格分组", () => {
    const items = [
      item({ conversationId: "n1", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN", grouping: "persona", personaNameMap });
    const unknown = sections.find((section) => section.key === "persona:__unknown__");
    expect(unknown?.title).toBe("未指定人格");
    expect(unknown?.items.map((entry) => entry.conversationId)).toEqual(["n1"]);
  });

  it("人格模式不单列置顶分组，置顶会话留在所属人格分组内并排最前", () => {
    const items = [
      item({ conversationId: "pinned", isPinned: true, agentId: "persona-x", lastMessageAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z" }),
      item({ conversationId: "cur", agentId: "persona-x", workspaceRootPath: "E:/work/proj", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      grouping: "persona",
      personaNameMap,
      currentWorkspaceRootPath: "E:/work/proj",
    });
    expect(sections.some((section) => section.key === "pinned")).toBe(false);
    expect(sections.some((section) => section.key === "recent")).toBe(false);
    expect(sections.some((section) => section.key === "current-project")).toBe(false);
    const persona = sections.find((section) => section.key === "persona:persona-x");
    expect(persona?.items.map((entry) => entry.conversationId)).toEqual(["pinned", "cur"]);
  });

  it("人格模式的置顶分组只保留系统通知会话", () => {
    const items = [
      item({ conversationId: "sys", isSystemNotificationConversation: true, lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "pinned", isPinned: true, agentId: "persona-x", lastMessageAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN", grouping: "persona", personaNameMap });
    const pinned = sections.find((section) => section.key === "pinned");
    expect(pinned?.items.map((entry) => entry.conversationId)).toEqual(["sys"]);
    expect(sections.find((section) => section.key === "persona:persona-x")?.items.map((entry) => entry.conversationId)).toEqual(["pinned"]);
  });

  it("人格分组内非置顶会话按最近活跃时间倒序", () => {
    const items = [
      item({ conversationId: "old", agentId: "persona-x", lastMessageAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z" }),
      item({ conversationId: "new", agentId: "persona-x", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "mid", agentId: "persona-x", lastMessageAt: "2026-05-01T00:00:00Z", updatedAt: "2026-05-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN", grouping: "persona", personaNameMap });
    expect(sections.find((section) => section.key === "persona:persona-x")?.items.map((entry) => entry.conversationId))
      .toEqual(["new", "mid", "old"]);
  });

  it("人格模式保留当前打开的草稿会话，并入人格分组而非消失", () => {
    const items = [
      item({ conversationId: "draft-active", isDraft: true, agentId: "persona-x", lastMessageAt: "2026-08-05T00:00:00Z", updatedAt: "2026-08-05T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      grouping: "persona",
      personaNameMap,
      activeConversationId: "draft-active",
    });
    expect(ids(sections)).toContain("draft-active");
    expect(sections.some((section) => section.key === "recent")).toBe(false);
  });

  it("联系人 tab 只按渠道分组，不生成项目、人格或最近会话", () => {
    const items = [
      item({ conversationId: "r1", kind: "remote_im_contact", channelName: "频道A", agentId: "persona-x", workspaceRootPath: "E:/work/proj", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z" }),
      item({ conversationId: "r2", kind: "remote_im_contact", channelName: "频道A", isSystemNotificationConversation: true, lastMessageAt: "2026-08-03T00:00:00Z", updatedAt: "2026-08-03T00:00:00Z" }),
      item({ conversationId: "r3", kind: "remote_im_contact", channelName: "频道B", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "contact", titles, locale: "zh-CN", grouping: "persona", personaNameMap, currentWorkspaceRootPath: "E:/work/proj" });
    expect(sections.map((section) => section.key)).toEqual(["channel:频道A", "channel:频道B"]);
    expect(sections.every((section) => section.key.startsWith("channel:"))).toBe(true);
    expect(sections.some((section) => section.key === "recent" || section.key === "current-project")).toBe(false);
    expect(sections.find((section) => section.key === "channel:频道A")?.items.map((entry) => entry.conversationId)).toEqual(["r2", "r1"]);
  });

  it("默认 mixed 模式不产生人格分组", () => {
    const items = [
      item({ conversationId: "a1", agentId: "persona-nahida", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN" });
    expect(sections.some((section) => section.key.startsWith("persona:"))).toBe(false);
  });
});

describe("buildRecentConversationSections", () => {
  it("非人格模式下，当前项目排在最前，其余来源按最近时间倒序成独立分组", () => {
    const items = [
      item({ conversationId: "c1", workspaceRootPath: "E:/work/current", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "other1", workspaceRootPath: "E:/work/other", lastMessageAt: "2026-08-05T00:00:00Z", updatedAt: "2026-08-05T00:00:00Z" }),
      item({ conversationId: "def1", lastMessageAt: "2026-08-02T00:00:00Z", updatedAt: "2026-08-02T00:00:00Z" }),
      item({ conversationId: "sys", isSystemNotificationConversation: true, lastMessageAt: "2026-08-09T00:00:00Z" }),
    ];
    const sections = buildRecentConversationSections(items, {
      includeKinds: ["local_unarchived"],
      titles,
      currentWorkspaceRootPath: "E:/work/current",
      grouping: "workspace",
    });
    expect(sections.map((s) => s.key)).toEqual([
      "recent:current-project",
      "recent:workspace:e:/work/other",
      "recent:workspace:__default__",
    ]);
    expect(sections[0].title).toBe("当前项目");
    expect(sections.some((s) => s.items.some((i) => i.conversationId === "sys"))).toBe(false);
  });

  it("人格模式下按 agentId 聚类为独立最近子分组", () => {
    const items = [
      item({ conversationId: "p1", agentId: "agent-a", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "p2", agentId: "agent-b", lastMessageAt: "2026-08-05T00:00:00Z", updatedAt: "2026-08-05T00:00:00Z" }),
    ];
    const sections = buildRecentConversationSections(items, {
      includeKinds: ["local_unarchived"],
      titles,
      grouping: "persona",
      personaNameMap: { "agent-a": "助手A", "agent-b": "助手B" },
    });
    expect(sections.map((s) => s.key)).toEqual(["recent:persona:agent-b", "recent:persona:agent-a"]);
    expect(sections[0].title).toBe("助手B");
  });
});

describe("buildCategoryConversationSections", () => {
  it("工作区模式生成工作区分组，过滤草稿与系统通知", () => {
    const items = [
      item({ conversationId: "w1", workspaceRootPath: "E:/work/a", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "draft", isDraft: true, workspaceRootPath: "E:/work/a" }),
      item({ conversationId: "sys", isSystemNotificationConversation: true }),
    ];
    const sections = buildCategoryConversationSections(items, { titles, grouping: "workspace" });
    expect(sections.map((s) => s.key)).toEqual(["workspace:e:/work/a"]);
    expect(sections[0].items.map((i) => i.conversationId)).toEqual(["w1"]);
  });
});


describe("「最近」超级区块按 tab 取候选与记账", () => {
  it("contact tab 的候选只含 remote_im_contact / acp_session，本地会话一条都不进", () => {
    const items = [
      item({ conversationId: "local-1", kind: "local_unarchived", lastMessageAt: "2026-08-09T00:00:00Z" }),
      item({ conversationId: "im-1", kind: "remote_im_contact", lastMessageAt: "2026-08-05T00:00:00Z" }),
      item({ conversationId: "acp-1", kind: "acp_session", lastMessageAt: "2026-08-07T00:00:00Z" }),
      item({ conversationId: "im-sys", kind: "remote_im_contact", isSystemNotificationConversation: true }),
      item({ conversationId: "im-draft", kind: "remote_im_contact", isDraft: true }),
    ];
    expect(recentCandidateItemsForTab(items, "contact", { activeConversationId: "im-1" }).map((entry) => entry.conversationId))
      .toEqual(["acp-1", "im-1"]);
    // 同一批数据喂给本地 tab：只剩本地会话
    expect(recentCandidateItemsForTab(items, "local", { activeConversationId: "im-1" }).map((entry) => entry.conversationId))
      .toEqual(["local-1"]);
  });

  it("时间窗口是真过滤：候选里只有窗口内的会话，切窗口改变集合", () => {
    const now = Date.parse("2026-11-29T12:00:00Z");
    const items = [
      item({ conversationId: "in-2h", kind: "remote_im_contact", lastMessageAt: "2026-11-29T10:00:00Z" }),
      item({ conversationId: "in-20h", kind: "remote_im_contact", lastMessageAt: "2026-11-28T16:00:00Z" }),
      item({ conversationId: "out-30h", kind: "remote_im_contact", lastMessageAt: "2026-11-28T06:00:00Z" }),
      item({ conversationId: "out-100h", kind: "remote_im_contact", lastMessageAt: "2026-11-25T08:00:00Z" }),
    ];
    // 24 小时窗口：窗口外的 30h / 100h 一条都不进
    expect(recentCandidateItemsForTab(items, "contact", { activeHours: 24, nowMs: now })
      .map((entry) => entry.conversationId)).toEqual(["in-2h", "in-20h"]);
    // 72 小时窗口：多出 30h 那条，100h 仍在窗口外
    expect(recentCandidateItemsForTab(items, "contact", { activeHours: 72, nowMs: now })
      .map((entry) => entry.conversationId)).toEqual(["in-2h", "in-20h", "out-30h"]);
    // 不传窗口 = 不过滤（供非「最近」场景复用）
    expect(recentCandidateItemsForTab(items, "contact", { nowMs: now })).toHaveLength(4);
  });

  it("filterConversationsWithinHours 与计数函数同一判据", () => {
    const now = Date.parse("2026-11-29T12:00:00Z");
    const items = [
      item({ conversationId: "a", lastMessageAt: "2026-11-29T11:00:00Z" }),
      item({ conversationId: "b", lastMessageAt: "2026-11-28T20:00:00Z" }),
      item({ conversationId: "c", lastMessageAt: "2026-11-27T12:00:00Z" }),
    ];
    for (const hours of [12, 24, 48, 72]) {
      expect(filterConversationsWithinHours(items, hours, now)).toHaveLength(
        conversationCountWithinHours(items, hours, now),
      );
    }
    expect(filterConversationsWithinHours(items, 12, now).map((entry) => entry.conversationId)).toEqual(["a"]);
    // 恰好落在窗口边界上的算「窗口内」（与计数函数同一个 >= 判据）
    expect(filterConversationsWithinHours([
      item({ conversationId: "edge", lastMessageAt: "2026-11-29T00:00:00Z" }),
    ], 12, now).map((entry) => entry.conversationId)).toEqual(["edge"]);
    // <=0 表示不限窗口
    expect(filterConversationsWithinHours(items, 0, now)).toHaveLength(3);
  });

  it("「加载更多」计数按 tab 分开记账，改一个不影响另一个", () => {
    const start = { "local:recent": 6, "contact:recent": 3 };
    expect(recentLoadMoreCount(start, "local")).toBe(6);
    expect(recentLoadMoreCount(start, "contact")).toBe(3);

    // 远程 tab 加载更多 / 收起，都只动 contact 的键
    const bumped = setRecentLoadMoreCount(start, "contact", recentLoadMoreCount(start, "contact") + 3);
    expect(recentLoadMoreCount(bumped, "contact")).toBe(6);
    expect(recentLoadMoreCount(bumped, "local")).toBe(6);

    const collapsed = setRecentLoadMoreCount(bumped, "contact", 0);
    expect(recentLoadMoreCount(collapsed, "contact")).toBe(0);
    expect(recentLoadMoreCount(collapsed, "local")).toBe(6);

    // 入参不被就地改写；空表读出来是 0
    expect(start).toEqual({ "local:recent": 6, "contact:recent": 3 });
    expect(recentLoadMoreCount({}, "contact")).toBe(0);
  });
});

describe("buildRecentConversationSections 的 kind 白名单", () => {
  it("远程 tab 的白名单下只产出远程联系人 / ACP 项，本地项一条都不进", () => {
    const items = [
      item({ conversationId: "im-old", kind: "remote_im_contact", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "im-new", kind: "remote_im_contact", lastMessageAt: "2026-08-09T00:00:00Z" }),
      item({ conversationId: "acp-mid", kind: "acp_session", lastMessageAt: "2026-08-05T00:00:00Z" }),
      item({ conversationId: "local-x", kind: "local_unarchived", lastMessageAt: "2026-08-20T00:00:00Z" }),
    ];
    const sections = buildRecentConversationSections(items, {
      includeKinds: ["remote_im_contact", "acp_session"],
      titles,
      grouping: "workspace",
    });
    // 远程会话没有 workspaceRootPath，集中落在默认会话目录桶，按消息时间倒序
    expect(sections.map((section) => section.key)).toEqual(["recent:workspace:__default__"]);
    expect(sections[0].items.map((entry) => entry.conversationId)).toEqual(["im-new", "acp-mid", "im-old"]);
    expect(sections[0].items.every((entry) => entry.kind !== "local_unarchived")).toBe(true);
  });

  it("本地 tab 的白名单下远程项一条都不进（同一函数的反向口径）", () => {
    const items = [
      item({ conversationId: "local-1", kind: "local_unarchived", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "im-1", kind: "remote_im_contact", lastMessageAt: "2026-08-09T00:00:00Z" }),
      item({ conversationId: "acp-1", kind: "acp_session", lastMessageAt: "2026-08-10T00:00:00Z" }),
    ];
    const sections = buildRecentConversationSections(items, {
      includeKinds: ["local_unarchived"],
      titles,
      grouping: "workspace",
    });
    expect(sections.flatMap((section) => section.items.map((entry) => entry.conversationId))).toEqual(["local-1"]);
  });

  it("白名单之外的 kind 与缺 kind 的概览项都不默认放行", () => {
    const unknownKind = item({ conversationId: "weird" });
    (unknownKind as { kind?: string }).kind = "some_future_kind";
    const noKind = item({ conversationId: "no-kind" });
    delete (noKind as { kind?: string }).kind;
    const items = [
      unknownKind,
      noKind,
      item({ conversationId: "acp-1", kind: "acp_session", lastMessageAt: "2026-08-10T00:00:00Z" }),
    ];
    const remoteSections = buildRecentConversationSections(items, {
      includeKinds: ["remote_im_contact", "acp_session"],
      titles,
      grouping: "workspace",
    });
    expect(remoteSections.flatMap((section) => section.items.map((entry) => entry.conversationId))).toEqual(["acp-1"]);

    // 缺 kind 归一为 local_unarchived，只进本地那份白名单
    const localSections = buildRecentConversationSections(items, {
      includeKinds: ["local_unarchived"],
      titles,
      grouping: "workspace",
    });
    expect(localSections.flatMap((section) => section.items.map((entry) => entry.conversationId))).toEqual(["no-kind"]);
  });

  it("重复 id 只保留一条；maxCount 截断；无候选时不产出分组", () => {
    expect(buildRecentConversationSections([
      item({ conversationId: "local-1", kind: "local_unarchived" }),
    ], {
      includeKinds: ["remote_im_contact", "acp_session"],
      titles,
      grouping: "workspace",
    })).toEqual([]);

    const sections = buildRecentConversationSections([
      item({ conversationId: "dup", kind: "remote_im_contact", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "dup", kind: "remote_im_contact", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "b", kind: "remote_im_contact", lastMessageAt: "2026-08-02T00:00:00Z" }),
    ], {
      includeKinds: ["remote_im_contact", "acp_session"],
      titles,
      grouping: "workspace",
      maxCount: 1,
    });
    expect(sections[0].items.map((entry) => entry.conversationId)).toEqual(["b"]);
  });
});
