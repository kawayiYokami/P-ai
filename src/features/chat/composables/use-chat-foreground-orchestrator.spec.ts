import { ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeTauriMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: invokeTauriMock,
  isTauriRuntimeAvailable: () => true,
  chatStreamNeedsFrontendBind: () => false,
}));

import { useChatForegroundOrchestrator } from "./use-chat-foreground-orchestrator";
import { useChatConversationSync } from "./use-chat-conversation-sync";

function createBindings(shouldBindStream: boolean, order: string[]) {
  let finishUnbind: (() => void) | null = null;
  const flow = {
    clearForegroundRuntimeState: vi.fn(),
    unbindActiveConversationStream: vi.fn(() => {
      order.push("unbind-start");
      return new Promise<void>((resolve) => {
        finishUnbind = () => {
          order.push("unbind-finish");
          resolve();
        };
      });
    }),
    bindActiveConversationStream: vi.fn(async () => {
      order.push("bind");
    }),
    resumeForegroundRuntimeRound: vi.fn(),
  };
  const currentChatConversationId = ref("conversation-a");
  const bindings: Record<string, any> = {
    currentChatConversationId,
    currentChatPreferredApiConfigId: ref(""),
    currentChatTodos: ref([]),
    currentForegroundAgentId: ref(""),
    conversationForegroundSyncing: ref(false),
    allMessages: ref([]),
    foregroundTailLatestReady: ref(true),
    unarchivedConversations: ref([]),
    trimming: ref(false),
    trimmingConversationId: ref(""),
    compactingConversation: ref(false),
    compactingConversationId: ref(""),
    hasMoreBackendHistory: ref(false),
    FOREGROUND_SNAPSHOT_RECENT_LIMIT: 80,
    perfNow: () => 1,
    cacheConversationMessages: vi.fn(),
    clearConversationBadge: vi.fn(),
    markConversationReadPersisted: vi.fn(),
    clearPendingManualScrollToBottom: vi.fn(),
    beginForegroundPaintTrace: vi.fn(() => ({})),
    applyConversationSnapshot: vi.fn((snapshot) => {
      order.push("snapshot-apply");
      currentChatConversationId.value = snapshot.conversationId;
    }),
    triggerConversationScrollToBottom: vi.fn(),
    logForegroundPaintTrace: vi.fn(),
    getChatFlow: () => flow,
  };
  invokeTauriMock.mockImplementation(async (command: string) => {
    if (command !== "conversation.foregroundLightSnapshot") {
      throw new Error(`unexpected command: ${command}`);
    }
    order.push("snapshot-request");
    return {
      conversationId: "conversation-b",
      messages: [],
      shouldBindStream,
      runtimeState: shouldBindStream ? "assistant_streaming" : "idle",
      streamCache: shouldBindStream ? { persistedAssistantMessageId: "assistant-1" } : null,
    };
  });
  return {
    bindings,
    flow,
    finishUnbind: () => finishUnbind?.(),
  };
}

describe("useChatForegroundOrchestrator", () => {
  beforeEach(() => {
    invokeTauriMock.mockReset();
  });

  it("立即发起解绑和 snapshot，并在旧解绑完成后才绑定目标会话", async () => {
    const order: string[] = [];
    const { bindings, finishUnbind } = createBindings(true, order);
    const orchestrator = useChatForegroundOrchestrator(bindings);

    const switching = orchestrator.switchUnarchivedConversation("conversation-b");
    await vi.waitFor(() => {
      expect(order).toContain("snapshot-apply");
    });

    expect(order).toContain("unbind-start");
    expect(order).toContain("snapshot-request");
    expect(order).not.toContain("bind");

    finishUnbind();
    await switching;

    expect(order.indexOf("snapshot-request")).toBeLessThan(order.indexOf("unbind-finish"));
    expect(order.indexOf("unbind-finish")).toBeLessThan(order.indexOf("bind"));
  });

  it("snapshot 不需要流式绑定时保持解绑且不补绑", async () => {
    const order: string[] = [];
    const { bindings, flow, finishUnbind } = createBindings(false, order);
    const orchestrator = useChatForegroundOrchestrator(bindings);

    const switching = orchestrator.switchUnarchivedConversation("conversation-b");
    await Promise.resolve();
    finishUnbind();
    await switching;

    expect(flow.bindActiveConversationStream).not.toHaveBeenCalled();
  });

  it("快照应用后立即释放切换任务，角标/已读/滚动在后台收尾", async () => {
    const order: string[] = [];
    const { bindings, finishUnbind } = createBindings(false, order);
    const orchestrator = useChatForegroundOrchestrator(bindings);

    const switching = orchestrator.switchUnarchivedConversation("conversation-b");
    await vi.waitFor(() => {
      expect(order).toContain("snapshot-apply");
    });
    finishUnbind();
    // 切换任务完成，不等待渲染/滚动收尾
    await switching;
    // 收尾操作仍会执行（后台异步补跑，滚动按会话 id 校验）
    await vi.waitFor(() => {
      expect(bindings.clearConversationBadge).toHaveBeenCalledWith("conversation-b");
      expect(bindings.markConversationReadPersisted).toHaveBeenCalledWith("conversation-b");
      expect(bindings.triggerConversationScrollToBottom).toHaveBeenCalledWith(
        "conversation-b",
        "switch_snapshot_ready",
        "auto",
      );
    });
  });

  it("切到正在流式的会话时立即贴底并解锁跟随，不等落库", async () => {
    const order: string[] = [];
    const { bindings, finishUnbind } = createBindings(true, order);
    const orchestrator = useChatForegroundOrchestrator(bindings);

    const switching = orchestrator.switchUnarchivedConversation("conversation-b");
    await vi.waitFor(() => {
      expect(order).toContain("snapshot-apply");
    });
    finishUnbind();
    await switching;

    await vi.waitFor(() => {
      expect(bindings.triggerConversationScrollToBottom).toHaveBeenCalledWith(
        "conversation-b",
        "switch_streaming_ready",
        "follow",
      );
    });
  });

  it("切换当前会话工作区时同步更新 workspaceRootPath 与 workspaceLabel，不误改同文件夹其他会话标题", () => {
    const order: string[] = [];
    const { bindings } = createBindings(false, order);
    bindings.currentChatConversationId.value = "conv-1";
    bindings.chatWorkspaceStateConversationId = ref("conv-1");
    bindings.chatWorkspaceName = ref("proj-b");
    bindings.chatWorkspaceRootPath = ref("E:/github/proj-b");
    bindings.unarchivedConversations.value = [
      { conversationId: "conv-1", workspaceLabel: "proj-a", workspaceRootPath: "E:/github/proj-a" },
      { conversationId: "conv-2", workspaceLabel: "proj-a", workspaceRootPath: "E:/github/proj-a" },
      { conversationId: "conv-3", workspaceLabel: "proj-a", workspaceRootPath: "E:/github/proj-a" },
    ];
    const orchestrator = useChatForegroundOrchestrator(bindings);

    orchestrator.syncCurrentConversationWorkspaceLabel();

    expect(bindings.unarchivedConversations.value).toEqual([
      { conversationId: "conv-1", workspaceLabel: "proj-b", workspaceRootPath: "E:/github/proj-b" },
      { conversationId: "conv-2", workspaceLabel: "proj-a", workspaceRootPath: "E:/github/proj-a" },
      { conversationId: "conv-3", workspaceLabel: "proj-a", workspaceRootPath: "E:/github/proj-a" },
    ]);
  });
});

describe("前台回焦的概览差量补齐当前会话待办", () => {
  function createWakeBindings() {
    const { bindings } = createBindings(false, []);
    bindings.currentChatConversationId.value = "conversation-a";
    bindings.currentChatTodos.value = [{ content: "旧步骤", status: "in_progress" }];
    bindings.lastOverviewSyncAt = ref("2026-12-19T01:00:00Z");
    bindings.setConversationChatErrorText = vi.fn();
    bindings.unarchivedConversations.value = [
      {
        conversationId: "conversation-a",
        lastMessageAt: "2026-12-19T01:00:00Z",
        currentTodo: "旧步骤",
        currentTodos: [{ content: "旧步骤", status: "in_progress" }],
      },
    ];
    const { applyConversationTodosUpdated } = useChatConversationSync({
      ...bindings,
      ensureConversationMessageIds: vi.fn(),
    });
    bindings.applyConversationTodosUpdated = applyConversationTodosUpdated;
    return bindings;
  }

  it("切后台期间漏掉了 todosUpdated 推送，回前台同步概览差量时把视图待办刷到最新", async () => {
    const bindings = createWakeBindings();
    invokeTauriMock.mockImplementation(async (command: string) => {
      if (command === "conversation.changedSince") {
        return {
          serverTime: "2026-12-19T02:00:00Z",
          deletedIds: [],
          changed: [{
            conversationId: "conversation-a",
            lastMessageAt: "2026-12-19T01:30:00Z",
            currentTodo: "新步骤",
            currentTodos: [{ content: "新步骤", status: "in_progress" }],
          }],
        };
      }
      throw new Error(`unexpected command: ${command}`);
    });
    const orchestrator = useChatForegroundOrchestrator(bindings);

    await orchestrator.syncUnarchivedConversationOverviewChangedSinceWatermark("foreground_wake");

    expect(bindings.currentChatTodos.value).toEqual([{ content: "新步骤", status: "in_progress" }]);
    expect(bindings.unarchivedConversations.value[0]).toMatchObject({
      conversationId: "conversation-a",
      currentTodo: "新步骤",
      currentTodos: [{ content: "新步骤", status: "in_progress" }],
    });
  });

  it("回前台拿到全量概览（无水位基线）时同样刷新当前会话待办", async () => {
    const bindings = createWakeBindings();
    bindings.lastOverviewSyncAt.value = "";
    invokeTauriMock.mockImplementation(async (command: string) => {
      if (command === "conversation.changedSince") {
        return {
          serverTime: "2026-12-19T02:00:00Z",
          deletedIds: [],
          changed: [{
            conversationId: "conversation-a",
            lastMessageAt: "2026-12-19T01:30:00Z",
            currentTodo: "",
            currentTodos: [],
          }],
        };
      }
      throw new Error(`unexpected command: ${command}`);
    });
    const orchestrator = useChatForegroundOrchestrator(bindings);

    await orchestrator.syncUnarchivedConversationOverviewChangedSinceWatermark("foreground_wake");

    // 待办全部完成后后端下发空清单，卡片要跟着收起，不能停在旧步骤上。
    expect(bindings.currentChatTodos.value).toEqual([]);
  });

  it("概览项没带 currentTodos 字段时不误清当前会话待办", async () => {
    const bindings = createWakeBindings();
    invokeTauriMock.mockImplementation(async (command: string) => {
      if (command === "conversation.changedSince") {
        return {
          serverTime: "2026-12-19T02:00:00Z",
          deletedIds: [],
          changed: [{
            conversationId: "conversation-a",
            lastMessageAt: "2026-12-19T01:30:00Z",
            currentTodo: "旧步骤",
          }],
        };
      }
      throw new Error(`unexpected command: ${command}`);
    });
    const orchestrator = useChatForegroundOrchestrator(bindings);

    await orchestrator.syncUnarchivedConversationOverviewChangedSinceWatermark("foreground_wake");

    expect(bindings.currentChatTodos.value).toEqual([{ content: "旧步骤", status: "in_progress" }]);
  });

  it("差量里只有别的会话时不碰当前会话待办", async () => {
    const bindings = createWakeBindings();
    invokeTauriMock.mockImplementation(async (command: string) => {
      if (command === "conversation.changedSince") {
        return {
          serverTime: "2026-12-19T02:00:00Z",
          deletedIds: [],
          changed: [{
            conversationId: "conversation-b",
            lastMessageAt: "2026-12-19T01:30:00Z",
            currentTodo: "别的会话",
            currentTodos: [{ content: "别的会话", status: "in_progress" }],
          }],
        };
      }
      throw new Error(`unexpected command: ${command}`);
    });
    const orchestrator = useChatForegroundOrchestrator(bindings);

    await orchestrator.syncUnarchivedConversationOverviewChangedSinceWatermark("foreground_wake");

    expect(bindings.currentChatTodos.value).toEqual([{ content: "旧步骤", status: "in_progress" }]);
  });
});
