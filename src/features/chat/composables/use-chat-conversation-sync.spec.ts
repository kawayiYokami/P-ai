import { describe, expect, it, vi } from "vitest";
import { useChatConversationSync } from "./use-chat-conversation-sync";

function createBindings() {
  return {
    ensureConversationMessageIds: vi.fn(),
    unarchivedConversations: { value: [] as any[] },
    lastOverviewSyncAt: { value: "" },
    setConversationChatErrorText: vi.fn(),
  };
}

function overviewItem(conversationId: string, lastMessageAt: string, unreadCount = 0) {
  return {
    conversationId,
    lastMessageAt,
    updatedAt: lastMessageAt,
    unreadCount,
    title: `title-${conversationId}`,
  };
}

describe("applyConversationOverviewItemUpdated", () => {
  it("自动化数量变化时原位更新，即使会话时间与消息均未改变", () => {
    const bindings = createBindings();
    const original = { ...overviewItem("a", "2026-08-09T12:00:00"), automationCount: 1 };
    bindings.unarchivedConversations.value = [original];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    applyConversationOverviewItemUpdated({ conversation: { ...original, automationCount: 3 } });
    expect(bindings.unarchivedConversations.value[0].automationCount).toBe(3);
    applyConversationOverviewItemUpdated({ conversation: { ...original, automationCount: 0 } });
    expect(bindings.unarchivedConversations.value[0].automationCount).toBe(0);
  });

  it("远程会话收到概览更新时保留联系人信息并同步自动化数量", () => {
    const bindings = {
      ...createBindings(),
      remoteImContactConversations: { value: [{ conversationId: "remote", contactId: "contact", automationCount: 1, title: "联系人" }] },
    };
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    applyConversationOverviewItemUpdated({ conversation: { ...overviewItem("remote", "2026-08-09T12:00:00"), conversationKind: "remote_im_contact", automationCount: 2 } });
    for (const runningDelegateCount of [0, 2, 1, 0]) {
      applyConversationOverviewItemUpdated({ conversation: {
        ...overviewItem("remote", "2026-08-09T12:00:00"), conversationKind: "remote_im_contact",
        automationCount: 2, runningDelegateCount,
      } });
      expect(bindings.remoteImContactConversations.value[0]).toEqual({
        conversationId: "remote", contactId: "contact", automationCount: 2, title: "联系人", runningDelegateCount,
      });
    }
    expect(bindings.unarchivedConversations.value).toEqual([]);
  });
  it("排序键未变化时原位替换目标项，不重排整个列表", () => {
    const bindings = createBindings();
    // 故意乱序：B 比 A 新，但数组里 B 在前（若发生重排，A 会被排到前面）
    bindings.unarchivedConversations.value = [
      overviewItem("b", "2026-08-09T12:00:00"),
      overviewItem("a", "2026-08-09T11:00:00"),
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);

    applyConversationOverviewItemUpdated({
      conversation: overviewItem("b", "2026-08-09T12:00:00", 5),
    });

    // 顺序保持原样（未重排），目标项已被替换为新对象（unreadCount=5）
    expect(bindings.unarchivedConversations.value.map((item: any) => item.conversationId)).toEqual(["b", "a"]);
    expect(bindings.unarchivedConversations.value[0].unreadCount).toBe(5);
  });

  it("排序键变化（最近活动时间更新）时仍按活动时间重排", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      overviewItem("b", "2026-08-09T12:00:00"),
      overviewItem("a", "2026-08-09T11:00:00"),
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);

    // a 收到新消息，lastMessageAt 更新为最新
    applyConversationOverviewItemUpdated({
      conversation: overviewItem("a", "2026-08-09T13:00:00"),
    });

    expect(bindings.unarchivedConversations.value.map((item: any) => item.conversationId)).toEqual(["a", "b"]);
  });

  it("列表不存在目标项时追加并按活动时间排到正确位置", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      overviewItem("b", "2026-08-09T12:00:00"),
      overviewItem("a", "2026-08-09T11:00:00"),
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);

    applyConversationOverviewItemUpdated({
      conversation: overviewItem("c", "2026-08-09T12:30:00"),
    });

    expect(bindings.unarchivedConversations.value.map((item: any) => item.conversationId)).toEqual(["c", "b", "a"]);
  });

  it("签名完全一致时不替换数组", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      overviewItem("b", "2026-08-09T12:00:00"),
      overviewItem("a", "2026-08-09T11:00:00"),
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    const before = bindings.unarchivedConversations.value;

    applyConversationOverviewItemUpdated({
      conversation: overviewItem("a", "2026-08-09T11:00:00"),
    });

    expect(bindings.unarchivedConversations.value).toBe(before);
  });

  it("仅工作区变化（改项目）时必须替换列表项，侧边栏才会换到新项目分组", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      {
        ...overviewItem("a", "2026-08-09T11:00:00"),
        workspaceLabel: "proj-a",
        workspaceRootPath: "E:/github/proj-a",
      },
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    const before = bindings.unarchivedConversations.value;

    applyConversationOverviewItemUpdated({
      conversation: {
        ...overviewItem("a", "2026-08-09T11:00:00"),
        workspaceLabel: "proj-b",
        workspaceRootPath: "E:/github/proj-b",
      },
    });

    expect(bindings.unarchivedConversations.value).not.toBe(before);
    expect(bindings.unarchivedConversations.value[0]).toMatchObject({
      workspaceLabel: "proj-b",
      workspaceRootPath: "E:/github/proj-b",
    });
  });

  it("仅 agentId 变化（草稿切换人格）时必须替换列表项", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      { ...overviewItem("a", "2026-08-09T11:00:00"), agentId: "persona-old" },
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    const before = bindings.unarchivedConversations.value;

    applyConversationOverviewItemUpdated({
      conversation: {
        ...overviewItem("a", "2026-08-09T11:00:00"),
        agentId: "persona-new",
      },
    });

    expect(bindings.unarchivedConversations.value).not.toBe(before);
    expect(bindings.unarchivedConversations.value[0].agentId).toBe("persona-new");
  });

  it("仅 childConversations 变化（招募/请离队员）时必须替换列表项", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      { ...overviewItem("a", "2026-08-09T11:00:00"), childConversations: [] },
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    const before = bindings.unarchivedConversations.value;

    applyConversationOverviewItemUpdated({
      conversation: {
        ...overviewItem("a", "2026-08-09T11:00:00"),
        childConversations: [
          { conversationId: "m1", title: "测试队员甲", teamName: "测试队员甲" },
        ],
      },
    });

    expect(bindings.unarchivedConversations.value).not.toBe(before);
    expect(bindings.unarchivedConversations.value[0].childConversations).toHaveLength(1);
  });

  it("仅 externalModel 变化（会话里换模型）时必须替换列表项", () => {
    const bindings = createBindings();
    // 后端换模型只写 external_agent、不动 updatedAt：除外部字段外其余签名全一致
    bindings.unarchivedConversations.value = [
      {
        ...overviewItem("a", "2026-08-09T11:00:00"),
        externalModel: "claude-synth-sonnet",
        externalThinkingLevel: "high",
        externalBindingPresent: true,
      },
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    const before = bindings.unarchivedConversations.value;

    applyConversationOverviewItemUpdated({
      conversation: {
        ...overviewItem("a", "2026-08-09T11:00:00"),
        externalModel: "claude-synth-opus",
        externalThinkingLevel: "high",
        externalBindingPresent: true,
      },
    });

    // 被丢掉的话，切走再切回会显示切换前的模型
    expect(bindings.unarchivedConversations.value).not.toBe(before);
    expect(bindings.unarchivedConversations.value[0].externalModel).toBe("claude-synth-opus");
  });

  it("仅 externalBindingPresent 变化（会话不再绑外部智能体）时必须替换列表项", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      {
        ...overviewItem("a", "2026-08-09T11:00:00"),
        externalModel: "claude-synth-sonnet",
        externalThinkingLevel: null,
        externalBindingPresent: true,
      },
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    const before = bindings.unarchivedConversations.value;

    applyConversationOverviewItemUpdated({
      conversation: {
        ...overviewItem("a", "2026-08-09T11:00:00"),
        externalModel: null,
        externalThinkingLevel: null,
        externalBindingPresent: false,
      },
    });

    expect(bindings.unarchivedConversations.value).not.toBe(before);
    expect(bindings.unarchivedConversations.value[0].externalBindingPresent).toBe(false);
  });

  it("lastError 变化时同步到会话错误文本，为空时清除", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      overviewItem("b", "2026-08-09T12:00:00"),
      overviewItem("a", "2026-08-09T11:00:00"),
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);

    // 带 lastError 的更新：写入错误文本
    applyConversationOverviewItemUpdated({
      conversation: { ...overviewItem("a", "2026-08-09T11:00:00"), lastError: "上游调用失败" },
    });
    expect(bindings.setConversationChatErrorText).toHaveBeenCalledWith("a", "上游调用失败");

    // lastError 清空：清除错误文本
    applyConversationOverviewItemUpdated({
      conversation: { ...overviewItem("a", "2026-08-09T11:00:00"), lastError: "" },
    });
    expect(bindings.setConversationChatErrorText).toHaveBeenCalledWith("a", "");
  });

  it("lastError 变化足以让签名不同，强制替换列表项", () => {
    const bindings = createBindings();
    bindings.unarchivedConversations.value = [
      overviewItem("a", "2026-08-09T11:00:00"),
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);
    const before = bindings.unarchivedConversations.value;

    applyConversationOverviewItemUpdated({
      conversation: { ...overviewItem("a", "2026-08-09T11:00:00"), lastError: "失败" },
    });

    expect(bindings.unarchivedConversations.value).not.toBe(before);
    expect(bindings.unarchivedConversations.value[0].lastError).toBe("失败");
  });

  it("旧 serverTime 载荷直接丢弃且不回退水位线", () => {
    const bindings = createBindings();
    bindings.lastOverviewSyncAt.value = "2026-08-09T12:00:00+08:00";
    bindings.unarchivedConversations.value = [
      overviewItem("a", "2026-08-09T11:00:00", 2),
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);

    applyConversationOverviewItemUpdated({
      conversation: overviewItem("a", "2026-08-09T11:00:00", 0),
      serverTime: "2026-08-09T11:59:59+08:00",
    });

    expect(bindings.unarchivedConversations.value[0].unreadCount).toBe(2);
    expect(bindings.lastOverviewSyncAt.value).toBe("2026-08-09T12:00:00+08:00");
  });

  it("更新的 serverTime 正常应用并推进水位线", () => {
    const bindings = createBindings();
    bindings.lastOverviewSyncAt.value = "2026-08-09T12:00:00+08:00";
    bindings.unarchivedConversations.value = [
      overviewItem("a", "2026-08-09T11:00:00", 2),
    ];
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);

    applyConversationOverviewItemUpdated({
      conversation: overviewItem("a", "2026-08-09T11:00:00", 0),
      serverTime: "2026-08-09T12:00:01+08:00",
    });

    expect(bindings.unarchivedConversations.value[0].unreadCount).toBe(0);
    expect(bindings.lastOverviewSyncAt.value).toBe("2026-08-09T12:00:01+08:00");
  });

  it("签名一致早退时仍推进 serverTime 水位线，避免后续旧载荷通过", () => {
    const bindings = createBindings();
    bindings.lastOverviewSyncAt.value = "2026-08-09T12:00:00+08:00";
    bindings.unarchivedConversations.value = [
      overviewItem("a", "2026-08-09T11:00:00", 0),
    ];
    const before = bindings.unarchivedConversations.value;
    const { applyConversationOverviewItemUpdated } = useChatConversationSync(bindings);

    applyConversationOverviewItemUpdated({
      conversation: overviewItem("a", "2026-08-09T11:00:00", 0),
      serverTime: "2026-08-09T12:00:02+08:00",
    });

    expect(bindings.unarchivedConversations.value).toBe(before);
    expect(bindings.lastOverviewSyncAt.value).toBe("2026-08-09T12:00:02+08:00");
  });
});
