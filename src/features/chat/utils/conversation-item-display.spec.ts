import { describe, expect, it } from "vitest";
import type { ChatConversationOverviewItem, ConversationPreviewMessage } from "../../../types/app";
import {
  conversationNeedsRecentAttention,
  conversationPendingQuestionBadge,
  conversationRowHasAbnormalState,
  conversationRuntimeBusy,
  conversationUnreadBadge,
  hasUnreadOrRecentActivity,
  resolveConversationSignalLamp,
  shouldShowConversationSummaryLine,
  simpleConversationItemLevel,
} from "./conversation-item-display";

const NOW = Date.parse("2026-08-12T15:00:00+08:00");

function item(partial: Partial<ChatConversationOverviewItem>): ChatConversationOverviewItem {
  return {
    conversationId: "c1",
    title: "会话",
    messageCount: 0,
    ...partial,
  } as ChatConversationOverviewItem;
}

function preview(partial: Partial<ConversationPreviewMessage>): ConversationPreviewMessage {
  return { role: "assistant", textPreview: "hello", ...partial } as ConversationPreviewMessage;
}

describe("simpleConversationItemLevel / hasUnreadOrRecentActivity", () => {
  it("未读 → sim（摘要常显）", () => {
    expect(simpleConversationItemLevel(item({ unreadCount: 3 }), NOW)).toBe("sim");
    expect(hasUnreadOrRecentActivity(item({ unreadCount: 3 }), NOW)).toBe(true);
  });

  it("无未读但今天（凌晨 4 点起）有更新 → sim", () => {
    const recent = item({ updatedAt: "2026-08-12T10:00:00+08:00", lastMessageAt: "2026-08-12T10:00:00+08:00" });
    expect(simpleConversationItemLevel(recent, NOW)).toBe("sim");
  });

  it("天起点边界：当天 4 点整 → sim；4 点前一毫秒 → mini", () => {
    const atBoundary = item({ updatedAt: "2026-08-12T04:00:00+08:00" });
    expect(simpleConversationItemLevel(atBoundary, NOW)).toBe("sim");
    const beforeBoundary = item({ updatedAt: "2026-08-12T03:59:59.999+08:00" });
    expect(simpleConversationItemLevel(beforeBoundary, NOW)).toBe("mini");
  });

  it("当前时刻未到凌晨 4 点时，天起点回退到前一天 4 点", () => {
    const beforeDawn = Date.parse("2026-08-12T02:00:00+08:00");
    const yesterdayEvening = item({ updatedAt: "2026-08-11T22:00:00+08:00" });
    expect(simpleConversationItemLevel(yesterdayEvening, beforeDawn)).toBe("sim");
    const yesterdayMorning = item({ updatedAt: "2026-08-11T03:00:00+08:00" });
    expect(simpleConversationItemLevel(yesterdayMorning, beforeDawn)).toBe("mini");
  });

  it("无未读且今天之前无更新 → mini（折叠一行）", () => {
    const old = item({ updatedAt: "2026-07-01T10:00:00+08:00", lastMessageAt: "2026-07-01T10:00:00+08:00" });
    expect(simpleConversationItemLevel(old, NOW)).toBe("mini");
    expect(hasUnreadOrRecentActivity(old, NOW)).toBe(false);
  });

  it("无任何时间信息 → 非近期（mini）", () => {
    const empty = item({ updatedAt: "", lastMessageAt: "" });
    expect(simpleConversationItemLevel(empty, NOW)).toBe("mini");
  });
});

describe("conversationUnreadBadge", () => {
  it("当前激活会话也显示未读角标", () => {
    expect(conversationUnreadBadge(item({ conversationId: "c1", unreadCount: 5 }), "c1")).toBe("5");
  });

  it("0 或负数不显示", () => {
    expect(conversationUnreadBadge(item({ unreadCount: 0 }), "c2")).toBe("");
    expect(conversationUnreadBadge(item({ unreadCount: -1 }), "c2")).toBe("");
  });

  it("1~99 显示数字", () => {
    expect(conversationUnreadBadge(item({ unreadCount: 1 }), "c2")).toBe("1");
    expect(conversationUnreadBadge(item({ unreadCount: 99 }), "c2")).toBe("99");
  });

  it("超过 99 显示 99+", () => {
    expect(conversationUnreadBadge(item({ unreadCount: 100 }), "c2")).toBe("99+");
    expect(conversationUnreadBadge(item({ unreadCount: 1000 }), "c2")).toBe("99+");
  });
});

describe("conversationPendingQuestionBadge", () => {
  it("字段缺失（后端查询尚未接上）不显示", () => {
    expect(conversationPendingQuestionBadge(item({}))).toBe("");
  });

  it("0 或负数不显示", () => {
    expect(conversationPendingQuestionBadge(item({ questionCount: 0 }))).toBe("");
    expect(conversationPendingQuestionBadge(item({ questionCount: -2 }))).toBe("");
  });

  it("非法值不显示，不渲染 NaN", () => {
    expect(conversationPendingQuestionBadge(item({ questionCount: Number.NaN }))).toBe("");
  });

  it("1~99 显示数字", () => {
    expect(conversationPendingQuestionBadge(item({ questionCount: 1 }))).toBe("1");
    expect(conversationPendingQuestionBadge(item({ questionCount: 99 }))).toBe("99");
  });

  it("超过 99 显示 99+", () => {
    expect(conversationPendingQuestionBadge(item({ questionCount: 100 }))).toBe("99+");
  });

  it("当前会话照样显示：正看着它不代表问题已经回答过", () => {
    expect(conversationPendingQuestionBadge(item({ questionCount: 2 }))).toBe("2");
  });
});

describe("conversationRuntimeBusy", () => {
  it("流式/整理上下文/归档/压缩均为忙碌", () => {
    expect(conversationRuntimeBusy("assistant_streaming")).toBe(true);
    expect(conversationRuntimeBusy("organizing_context")).toBe(true);
    expect(conversationRuntimeBusy("archiving")).toBe(true);
    expect(conversationRuntimeBusy("compacting")).toBe(true);
  });

  it("idle 与空值不忙碌", () => {
    expect(conversationRuntimeBusy("idle")).toBe(false);
    expect(conversationRuntimeBusy(undefined)).toBe(false);
  });
});

describe("resolveConversationSignalLamp", () => {
  it("按待审批 > 错误 > 待审查 > 未读 > 执行中的优先级返回五态", () => {
    expect(resolveConversationSignalLamp(item({ runtimeState: "assistant_streaming", questionCount: 2, unreadCount: 3 }), "", "busy", true)).toBe("approval");
    expect(resolveConversationSignalLamp(item({ runtimeState: "assistant_streaming", questionCount: 2, unreadCount: 3 }), "", "error")).toBe("error");
    expect(resolveConversationSignalLamp(item({ runtimeState: "assistant_streaming", questionCount: 1, unreadCount: 3 }), "", "")).toBe("review");
    expect(resolveConversationSignalLamp(item({ runtimeState: "assistant_streaming", unreadCount: 3 }), "", "")).toBe("unread");
    expect(resolveConversationSignalLamp(item({ runtimeState: "assistant_streaming", unreadCount: 0 }), "", "")).toBe("busy");
    expect(resolveConversationSignalLamp(item({ questionCount: 0, unreadCount: 3 }), "", "")).toBe("unread");
    expect(resolveConversationSignalLamp(item({ unreadCount: 0 }), "", "")).toBe("none");
  });

  it("当前激活会话不再掩盖未读；无待答问题不亮待审查灯", () => {
    expect(resolveConversationSignalLamp(item({ conversationId: "conv-1", unreadCount: 5 }), "conv-1", "")).toBe("unread");
    expect(resolveConversationSignalLamp(item({}), "", "")).toBe("none");
  });
});

describe("conversationRowHasAbnormalState", () => {
  it("待审批、报错、待答问题、未读均视为非正常状态", () => {
    expect(conversationRowHasAbnormalState(item({}), "", "", true)).toBe(true);
    expect(conversationRowHasAbnormalState(item({}), "", "error")).toBe(true);
    expect(conversationRowHasAbnormalState(item({ questionCount: 1 }), "", "")).toBe(true);
    expect(conversationRowHasAbnormalState(item({ unreadCount: 2 }), "", "")).toBe(true);
  });

  it("正常会话不算异常；当前激活会话的未读数同样算异常", () => {
    expect(conversationRowHasAbnormalState(item({ unreadCount: 0 }), "", "")).toBe(false);
    expect(conversationRowHasAbnormalState(item({ conversationId: "conv-1", unreadCount: 5 }), "conv-1", "")).toBe(true);
  });

  it("信号灯被更高优先级状态压住时，底层异常仍算异常", () => {
    expect(conversationRowHasAbnormalState(item({ questionCount: 1, runtimeState: "assistant_streaming" }), "", "busy")).toBe(true);
    expect(conversationRowHasAbnormalState(item({ unreadCount: 2, questionCount: 1 }), "", "busy")).toBe(true);
  });
});

describe("conversationNeedsRecentAttention", () => {
  it("未读、报错、待答、待审批、执行中、后台失败与未查看完成都算需要留在最近", () => {
    expect(conversationNeedsRecentAttention(item({ unreadCount: 1 }), "", "")).toBe(true);
    expect(conversationNeedsRecentAttention(item({}), "", "error")).toBe(true);
    expect(conversationNeedsRecentAttention(item({ questionCount: 1 }), "", "")).toBe(true);
    expect(conversationNeedsRecentAttention(item({}), "", "", true)).toBe(true);
    expect(conversationNeedsRecentAttention(item({}), "", "busy")).toBe(true);
    expect(conversationNeedsRecentAttention(item({ runtimeState: "organizing_context" }), "", "")).toBe(true);
    expect(conversationNeedsRecentAttention(item({}), "", "success")).toBe(true);
    expect(conversationNeedsRecentAttention(item({ backgroundStatus: "failed" }), "", "")).toBe(true);
    expect(conversationNeedsRecentAttention(item({ backgroundStatus: "completed" }), "", "")).toBe(true);
  });

  it("空闲且无任何异常信号的会话不算", () => {
    expect(conversationNeedsRecentAttention(item({ unreadCount: 0, runtimeState: "idle" }), "", "")).toBe(false);
  });
});

describe("shouldShowConversationSummaryLine", () => {
  const base = {
    editing: false,
    branchDepth: 0,
    avatarVisible: true,
    showSummaryRow: true,
    streamingSummaryRow: true,
    running: false,
    abnormal: false,
  };

  it("非正常状态在任意分组、任意缩进下始终双行", () => {
    expect(shouldShowConversationSummaryLine({ ...base, abnormal: true, showSummaryRow: false, streamingSummaryRow: false, avatarVisible: false, branchDepth: 2 })).toBe(true);
  });

  it("综合 / 智能体分组下运行中的会话始终双行，不看头像和分支", () => {
    expect(shouldShowConversationSummaryLine({ ...base, running: true, avatarVisible: false, branchDepth: 1 })).toBe(true);
    expect(shouldShowConversationSummaryLine({ ...base, running: true, showSummaryRow: false })).toBe(true);
  });

  it("项目分组下普通运行中的会话不强行双行", () => {
    expect(shouldShowConversationSummaryLine({ ...base, running: true, showSummaryRow: false, streamingSummaryRow: false })).toBe(false);
  });

  it("正常行保持既有规则：综合聚集首行双行，其余单行", () => {
    expect(shouldShowConversationSummaryLine(base)).toBe(true);
    expect(shouldShowConversationSummaryLine({ ...base, avatarVisible: false })).toBe(false);
    expect(shouldShowConversationSummaryLine({ ...base, branchDepth: 1 })).toBe(false);
    expect(shouldShowConversationSummaryLine({ ...base, showSummaryRow: false, streamingSummaryRow: true })).toBe(false);
  });

  it("编辑标题时不展开摘要行", () => {
    expect(shouldShowConversationSummaryLine({ ...base, editing: true })).toBe(false);
    expect(shouldShowConversationSummaryLine({ ...base, editing: true, abnormal: true })).toBe(false);
  });
});
