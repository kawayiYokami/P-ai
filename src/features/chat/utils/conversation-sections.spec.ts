import { describe, expect, it } from "vitest";
import {
  applyConversationSectionOrder,
  activeBranchAncestorIds,
  buildCategoryConversationSections,
  buildConversationSections,
  buildRecentConversationSections,
  canonicalWorkspaceRootForComparison,
  conversationCountWithinHours,
  filterConversationsWithinHours,
  flattenConversationBranchItems,
  hiddenBranchRowIndexes,
  normalizeConversationGroupingPreference,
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

function branchRow(conversationId: string, depth: number, hasChildren = true) {
  return { item: item({ conversationId }), depth, hasChildren, isBranch: depth > 0 };
}

describe("activeBranchAncestorIds", () => {
  it("多级嵌套时返回整条祖先链", () => {
    const rows = [branchRow("a", 0), branchRow("b", 1), branchRow("c", 2)];
    expect([...activeBranchAncestorIds([rows], "c")].sort()).toEqual(["a", "b"]);
  });

  it("目标不在第一个分组时继续往后找", () => {
    const first = [branchRow("a", 0), branchRow("b", 1)];
    const second = [branchRow("x", 0), branchRow("y", 1)];
    expect([...activeBranchAncestorIds([first, second], "y")]).toEqual(["x"]);
  });

  it("目标是根行或不存在时返回空集合", () => {
    const rows = [branchRow("a", 0), branchRow("b", 1)];
    expect([...activeBranchAncestorIds([rows], "a")]).toEqual([]);
    expect([...activeBranchAncestorIds([rows], "")]).toEqual([]);
    expect([...activeBranchAncestorIds([rows], "missing")]).toEqual([]);
  });

  it("上一条根行不会被当成下一条根行的祖先", () => {
    const rows = [branchRow("a", 0), branchRow("b", 1), branchRow("c", 0), branchRow("d", 1)];
    expect([...activeBranchAncestorIds([rows], "d")]).toEqual(["c"]);
  });
});

describe("hiddenBranchRowIndexes", () => {
  it("收起中间层时，它下面所有后代都跟着隐藏（含同层兄弟）", () => {
    // A(0,收起) ← B(1,展开) ← C(2) / D(2)
    const rows = [branchRow("a", 0), branchRow("b", 1), branchRow("c", 2), branchRow("d", 2)];
    const hidden = hiddenBranchRowIndexes(rows, (id) => id === "a");
    expect([...hidden].sort()).toEqual([1, 2, 3]);
  });

  it("祖先收着、子层也收着时，后代仍被隐藏（重叠收起不互相抵消）", () => {
    const rows = [branchRow("a", 0), branchRow("b", 1), branchRow("c", 2)];
    const hidden = hiddenBranchRowIndexes(rows, (id) => id === "a" || id === "b");
    expect([...hidden].sort()).toEqual([1, 2]);
  });

  it("全部展开时一行都不隐藏", () => {
    const rows = [branchRow("a", 0), branchRow("b", 1), branchRow("c", 2)];
    expect([...hiddenBranchRowIndexes(rows, () => false)]).toEqual([]);
  });

  it("上一棵子树的收起状态不会传染给下一条根行", () => {
    const rows = [
      branchRow("a", 0),
      branchRow("b", 1),
      branchRow("c", 0),
      branchRow("d", 1),
    ];
    const hidden = hiddenBranchRowIndexes(rows, (id) => id === "a");
    expect([...hidden]).toEqual([1]);
  });
});

describe("buildConversationSections", () => {
  it("会话按最近活跃时间排序，工作区分组内同样不看旧置顶标记", () => {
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
    // 置顶会话不再单列，也不再因 isPinned 提前：留在所属工作区分组内按活跃时间排
    expect(sections.some((section) => section.key === "pinned")).toBe(false);
    expect(sections.find((section) => section.key === "workspace:__default__")?.items.map((entry) => entry.conversationId))
      .toEqual(["new", "old", "pinned-old"]);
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

  it("最近会话分组只收不属于当前项目的会话，旧置顶标记不再把它拉进来", () => {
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
    expect(recentIds).not.toContain("pinned-current");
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
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN", grouping: "agent", personaNameMap });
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
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN", grouping: "agent", personaNameMap });
    const unknown = sections.find((section) => section.key === "persona:__unknown__");
    expect(unknown?.title).toBe("未指定人格");
    expect(unknown?.items.map((entry) => entry.conversationId)).toEqual(["n1"]);
  });

  it("人格模式不单列置顶分组，会话留在所属人格分组内按活跃时间排", () => {
    const items = [
      item({ conversationId: "pinned", isPinned: true, agentId: "persona-x", lastMessageAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z" }),
      item({ conversationId: "cur", agentId: "persona-x", workspaceRootPath: "E:/work/proj", lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, {
      tab: "local",
      titles,
      locale: "zh-CN",
      grouping: "agent",
      personaNameMap,
      currentWorkspaceRootPath: "E:/work/proj",
    });
    expect(sections.some((section) => section.key === "pinned")).toBe(false);
    expect(sections.some((section) => section.key === "recent")).toBe(false);
    expect(sections.some((section) => section.key === "current-project")).toBe(false);
    const persona = sections.find((section) => section.key === "persona:persona-x");
    expect(persona?.items.map((entry) => entry.conversationId)).toEqual(["cur", "pinned"]);
  });

  it("人格模式的置顶分组只保留系统通知会话", () => {
    const items = [
      item({ conversationId: "sys", isSystemNotificationConversation: true, lastMessageAt: "2026-08-01T00:00:00Z", updatedAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "pinned", isPinned: true, agentId: "persona-x", lastMessageAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z" }),
    ];
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN", grouping: "agent", personaNameMap });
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
    const sections = buildConversationSections(items, { tab: "local", titles, locale: "zh-CN", grouping: "agent", personaNameMap });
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
      grouping: "agent",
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
    const sections = buildConversationSections(items, { tab: "contact", titles, locale: "zh-CN", grouping: "agent", personaNameMap, currentWorkspaceRootPath: "E:/work/proj" });
    expect(sections.map((section) => section.key)).toEqual(["channel:频道A", "channel:频道B"]);
    expect(sections.every((section) => section.key.startsWith("channel:"))).toBe(true);
    expect(sections.some((section) => section.key === "recent" || section.key === "current-project")).toBe(false);
    expect(sections.find((section) => section.key === "channel:频道A")?.items.map((entry) => entry.conversationId)).toEqual(["r2", "r1"]);
  });

  it("默认 project 模式不产生智能体分组", () => {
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
      grouping: "project",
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
      grouping: "agent",
      personaNameMap: { "agent-a": "助手A", "agent-b": "助手B" },
    });
    expect(sections.map((s) => s.key)).toEqual(["recent:persona:agent-b", "recent:persona:agent-a"]);
    expect(sections[0].title).toBe("助手B");
  });

  it("最近会话区产出 branchRows，父在前子紧随其后，父不在本组则独立成行", () => {
    const items = [
      item({ conversationId: "root", workspaceRootPath: "E:/work/a", lastMessageAt: "2026-08-05T00:00:00Z" }),
      item({ conversationId: "child", parentConversationId: "root", workspaceRootPath: "E:/work/a", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "mid", workspaceRootPath: "E:/work/a", lastMessageAt: "2026-08-04T00:00:00Z" }),
      item({ conversationId: "orphan", parentConversationId: "outside-group", workspaceRootPath: "E:/work/a", lastMessageAt: "2026-08-03T00:00:00Z" }),
    ];
    const sections = buildRecentConversationSections(items, {
      includeKinds: ["local_unarchived"],
      titles,
      grouping: "project",
    });
    expect(sections[0].branchRows?.map((r) => [r.item.conversationId, r.depth, r.hasChildren])).toEqual([
      ["root", 0, true],
      ["child", 1, false],
      ["mid", 0, false],
      ["orphan", 0, false],
    ]);
  });
});

describe("buildCategoryConversationSections", () => {
  it("项目模式生成项目分组，过滤草稿与系统通知，并聚合同智能体", () => {
    const items = [
      item({ conversationId: "w1", agentId: "a", workspaceRootPath: "E:/work/a", lastMessageAt: "2026-08-05T00:00:00Z" }),
      item({ conversationId: "w2", agentId: "b", workspaceRootPath: "E:/work/a", lastMessageAt: "2026-08-03T00:00:00Z" }),
      item({ conversationId: "w3", agentId: "a", workspaceRootPath: "E:/work/a", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "draft", isDraft: true, workspaceRootPath: "E:/work/a" }),
      item({ conversationId: "sys", isSystemNotificationConversation: true }),
    ];
    const sections = buildCategoryConversationSections(items, { titles, grouping: "project" });
    expect(sections.map((s) => s.key)).toEqual(["workspace:e:/work/a"]);
    expect(sections[0].items.map((i) => i.conversationId)).toEqual(["w1", "w3", "w2"]);
  });

  it("智能体模式生成智能体分组，并聚合同项目", () => {
    const items = [
      item({ conversationId: "p1", agentId: "a", workspaceRootPath: "E:/work/x", lastMessageAt: "2026-08-05T00:00:00Z" }),
      item({ conversationId: "p2", agentId: "a", workspaceRootPath: "E:/work/y", lastMessageAt: "2026-08-03T00:00:00Z" }),
      item({ conversationId: "p3", agentId: "a", workspaceRootPath: "E:/work/x", lastMessageAt: "2026-08-01T00:00:00Z" }),
    ];
    const sections = buildCategoryConversationSections(items, { titles, grouping: "agent", personaNameMap: { a: "大黑塔" } });
    expect(sections[0].items.map((i) => i.conversationId)).toEqual(["p1", "p3", "p2"]);
  });
});

describe("normalizeConversationGroupingPreference", () => {
  it("旧偏好值归一：mixed 原样保留，workspace 落 project，persona 落 agent", () => {
    expect(normalizeConversationGroupingPreference("mixed")).toBe("mixed");
    expect(normalizeConversationGroupingPreference("workspace")).toBe("project");
    expect(normalizeConversationGroupingPreference("persona")).toBe("agent");
    expect(normalizeConversationGroupingPreference("agent")).toBe("agent");
    expect(normalizeConversationGroupingPreference("project")).toBe("project");
    expect(normalizeConversationGroupingPreference("invalid_value")).toBe("project");
    expect(normalizeConversationGroupingPreference(null)).toBe("project");
    expect(normalizeConversationGroupingPreference(undefined, "1")).toBe("project");
  });
});

describe("flattenConversationBranchItems", () => {
  it("分支挂在父会话后并逐级递增深度，找不到父会话则独立为 0 级", () => {
    const items = [
      item({ conversationId: "root", lastMessageAt: "2026-08-05T00:00:00Z" }),
      item({ conversationId: "c1", parentConversationId: "root", lastMessageAt: "2026-08-04T00:00:00Z" }),
      item({ conversationId: "c2", parentConversationId: "c1", lastMessageAt: "2026-08-03T00:00:00Z" }),
      item({ conversationId: "c3", parentConversationId: "c2", lastMessageAt: "2026-08-02T00:00:00Z" }),
      item({ conversationId: "c4", parentConversationId: "c3", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "orphan", parentConversationId: "missing-parent", lastMessageAt: "2026-08-01T00:00:00Z" }),
    ];
    const rows = flattenConversationBranchItems(items);
    expect(rows.map((r) => [r.item.conversationId, r.depth, r.hasChildren])).toEqual([
      ["root", 0, true],
      ["c1", 1, true],
      ["c2", 2, true],
      ["c3", 3, true],
      ["c4", 4, false],
      ["orphan", 0, false],
    ]);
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

  it.each(["runningChildCount", "runningDelegateCount"] as const)("窗口外联系人仅在 %s 非零时保留", (key) => {
    const row = item({ conversationId: "old", kind: "remote_im_contact", lastMessageAt: "2026-11-28T06:00:00Z" });
    const recent = () => recentCandidateItemsForTab([row], "contact", {
      activeHours: 24, nowMs: Date.parse("2026-11-29T12:00:00Z"),
    });
    expect(recent()).toHaveLength(0);
    row[key] = 1;
    expect(recent()).toEqual([row]);
    row[key] = 0;
    expect(recent()).toHaveLength(0);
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

  it("被打开的会话无视时间窗口，始终保留在最近候选里", () => {
    const now = Date.parse("2026-11-29T12:00:00Z");
    const items = [
      item({ conversationId: "in-2h", kind: "remote_im_contact", lastMessageAt: "2026-11-29T10:00:00Z" }),
      item({ conversationId: "in-20h", kind: "remote_im_contact", lastMessageAt: "2026-11-28T16:00:00Z" }),
      item({ conversationId: "out-30h", kind: "remote_im_contact", lastMessageAt: "2026-11-28T06:00:00Z" }),
    ];
    expect(recentCandidateItemsForTab(items, "contact", {
      activeHours: 24,
      nowMs: now,
      activeConversationId: "out-30h",
    }).map((entry) => entry.conversationId)).toEqual(["in-2h", "in-20h", "out-30h"]);
  });

  it("时间窗口外的异常会话必须保留在最近候选里，正常旧会话照常被过滤", () => {
    const now = Date.parse("2026-11-29T12:00:00Z");
    const old = (time: string) => `2026-11-20T${time}:00Z`;
    const items = [
      item({ conversationId: "in-recent", lastMessageAt: "2026-11-29T10:00:00Z" }),
      item({ conversationId: "old-normal", lastMessageAt: old("09") }),
      item({ conversationId: "old-unread", unreadCount: 2, lastMessageAt: old("01") }),
      item({ conversationId: "old-question", questionCount: 1, lastMessageAt: old("02") }),
      item({ conversationId: "old-error", lastMessageAt: old("03") }),
      item({ conversationId: "old-approval", lastMessageAt: old("04") }),
      item({ conversationId: "old-pipeline-busy", lastMessageAt: old("05") }),
      item({ conversationId: "old-runtime-busy", runtimeState: "assistant_streaming", lastMessageAt: old("06") }),
      item({ conversationId: "old-bg-failed", backgroundStatus: "failed", lastMessageAt: old("07") }),
      item({ conversationId: "old-bg-completed", lastMessageAt: old("08") }),
      // 系统通知、非当前草稿、跨 tab 会话即使有异常也不得被放进来
      item({ conversationId: "old-system", isSystemNotificationConversation: true, unreadCount: 3, lastMessageAt: old("10") }),
      item({ conversationId: "old-draft", isDraft: true, unreadCount: 3, lastMessageAt: old("11") }),
      item({ conversationId: "old-remote", kind: "remote_im_contact", unreadCount: 3, lastMessageAt: old("12") }),
    ];
    const ids = recentCandidateItemsForTab(items, "local", {
      activeHours: 24,
      nowMs: now,
      pipelineStatusById: {
        "old-error": "error",
        "old-pipeline-busy": "busy",
        "old-bg-completed": "success",
      },
      pendingApprovalConversationIds: new Set(["old-approval"]),
    }).map((entry) => entry.conversationId);
    expect(ids).toEqual([
      "in-recent",
      "old-bg-completed",
      "old-bg-failed",
      "old-runtime-busy",
      "old-pipeline-busy",
      "old-approval",
      "old-error",
      "old-question",
      "old-unread",
    ]);
    expect(ids).not.toContain("old-normal");
    expect(ids).not.toContain("old-system");
    expect(ids).not.toContain("old-draft");
    expect(ids).not.toContain("old-remote");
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
      grouping: "project",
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
      grouping: "project",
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
      grouping: "project",
    });
    expect(remoteSections.flatMap((section) => section.items.map((entry) => entry.conversationId))).toEqual(["acp-1"]);

    // 缺 kind 归一为 local_unarchived，只进本地那份白名单
    const localSections = buildRecentConversationSections(items, {
      includeKinds: ["local_unarchived"],
      titles,
      grouping: "project",
    });
    expect(localSections.flatMap((section) => section.items.map((entry) => entry.conversationId))).toEqual(["no-kind"]);
  });

  it("重复 id 只保留一条；maxCount 截断；无候选时不产出分组", () => {
    expect(buildRecentConversationSections([
      item({ conversationId: "local-1", kind: "local_unarchived" }),
    ], {
      includeKinds: ["remote_im_contact", "acp_session"],
      titles,
      grouping: "project",
    })).toEqual([]);

    const sections = buildRecentConversationSections([
      item({ conversationId: "dup", kind: "remote_im_contact", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "dup", kind: "remote_im_contact", lastMessageAt: "2026-08-01T00:00:00Z" }),
      item({ conversationId: "b", kind: "remote_im_contact", lastMessageAt: "2026-08-02T00:00:00Z" }),
    ], {
      includeKinds: ["remote_im_contact", "acp_session"],
      titles,
      grouping: "project",
      maxCount: 1,
    });
    expect(sections[0].items.map((entry) => entry.conversationId)).toEqual(["b"]);
  });
});
