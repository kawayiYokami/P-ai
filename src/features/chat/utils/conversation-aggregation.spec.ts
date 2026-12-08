import { describe, expect, it } from "vitest";
import type { ChatConversationOverviewItem } from "../../../types/app";
import { conversationLastUsedMs, groupRecentItemsBySource } from "./conversation-aggregation";

function item(id: string, agentId: string | undefined, updatedAt: string, workspaceRootPath?: string): ChatConversationOverviewItem {
  return {
    conversationId: id,
    title: `会话${id}`,
    messageCount: 0,
    agentId,
    updatedAt,
    lastMessageAt: updatedAt,
    workspaceRootPath,
  };
}

describe("conversationLastUsedMs", () => {
  it("优先取 lastMessageAt，缺失时回退 updatedAt", () => {
    expect(conversationLastUsedMs(item("c1", undefined, "2026-08-05T10:00:00+08:00")))
      .toBe(Date.parse("2026-08-05T10:00:00+08:00"));
    const fallback = {
      conversationId: "c2",
      title: "x",
      messageCount: 0,
      updatedAt: "2026-08-05T09:00:00+08:00",
    } satisfies ChatConversationOverviewItem;
    expect(conversationLastUsedMs(fallback)).toBe(Date.parse("2026-08-05T09:00:00+08:00"));
  });
});

describe("groupRecentItemsBySource", () => {
  it("按工作区聚块：块内按最近使用倒序，块按各自最新会话排序", () => {
    const items = [
      item("a1", undefined, "2026-08-05T10:00:00+08:00", "E:/repo-a"),
      item("b1", undefined, "2026-08-05T12:00:00+08:00", "E:/repo-b"),
      item("a2", undefined, "2026-08-05T11:00:00+08:00", "E:/repo-a"),
    ];

    const { orderedItems, dividers } = groupRecentItemsBySource(items, { defaultLabel: "默认会话目录" });

    expect(orderedItems.map((entry) => entry.conversationId)).toEqual(["b1", "a2", "a1"]);
    expect(dividers.map((divider) => divider.conversationId)).toEqual(["b1", "a2"]);
    expect(dividers.map((divider) => divider.label)).toEqual(["repo-b", "repo-a"]);
    expect(dividers[1].workspaceRootPath).toBe("E:/repo-a");
  });

  it("无工作区路径的会话归入同一块，标题用默认标签", () => {
    const items = [
      item("n1", undefined, "2026-08-05T10:00:00+08:00"),
      item("n2", undefined, "2026-08-05T11:00:00+08:00"),
    ];

    const { orderedItems, dividers } = groupRecentItemsBySource(items, { defaultLabel: "默认会话目录" });

    expect(orderedItems.map((entry) => entry.conversationId)).toEqual(["n2", "n1"]);
    expect(dividers).toHaveLength(1);
    expect(dividers[0].label).toBe("默认会话目录");
    expect(dividers[0].workspaceRootPath).toBe("");
  });

  it("远程联系人按频道名分块，且不携带工作区路径", () => {
    const remoteA = { ...item("r1", undefined, "2026-08-05T10:00:00+08:00"), kind: "remote_im_contact", channelName: "频道A" } as ChatConversationOverviewItem;
    const remoteB = { ...item("r2", undefined, "2026-08-05T11:00:00+08:00"), kind: "remote_im_contact", channelName: "频道B" } as ChatConversationOverviewItem;

    const { orderedItems, dividers } = groupRecentItemsBySource([remoteA, remoteB], { defaultLabel: "其他会话" });

    expect(orderedItems.map((entry) => entry.conversationId)).toEqual(["r2", "r1"]);
    expect(dividers.map((divider) => divider.label)).toEqual(["频道B", "频道A"]);
    expect(dividers.every((divider) => divider.workspaceRootPath === "")).toBe(true);
  });

  it("空输入返回空结果", () => {
    expect(groupRecentItemsBySource([], { defaultLabel: "默认会话目录" })).toEqual({ orderedItems: [], dividers: [] });
  });
});
