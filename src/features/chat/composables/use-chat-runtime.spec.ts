import { beforeEach, describe, expect, it, vi } from "vitest";
import { ref, shallowRef } from "vue";
import { useChatRuntime } from "./use-chat-runtime";

const invokeTauriMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: invokeTauriMock,
}));

function createRuntime(options: { currentConversationId?: string } = {}) {
  const currentConversationId = ref(options.currentConversationId ?? "conversation-a");
  const syncUnarchivedConversations = vi.fn(async () => {});
  const switchUnarchivedConversation = vi.fn(async () => {});
  const setStatusError = vi.fn();
  const runtime = useChatRuntime({
    t: (key) => key,
    setStatus: vi.fn(),
    setStatusError,
    setChatError: vi.fn(),
    activeChatApiConfigId: ref("api-1"),
    assistantAgentId: ref("assistant-1"),
    currentConversationId,
    trimmingConversationId: ref(""),
    compactingConversationId: ref(""),
    chatting: ref(false),
    trimming: ref(false),
    compactingConversation: ref(false),
    allMessages: shallowRef([]),
    syncUnarchivedConversations,
    switchUnarchivedConversation,
    perfNow: () => 0,
    perfLog: vi.fn(),
    perfDebug: false,
  });
  return {
    runtime,
    currentConversationId,
    syncUnarchivedConversations,
    switchUnarchivedConversation,
    setStatusError,
  };
}

describe("useChatRuntime 归档当前会话", () => {
  beforeEach(() => {
    invokeTauriMock.mockReset();
  });

  it("归档成功后切到后端返回的替代会话，不再加载已归档会话的消息", async () => {
    invokeTauriMock.mockResolvedValue({ success: true, activeConversationId: "conversation-b" });
    const { runtime, syncUnarchivedConversations, switchUnarchivedConversation, setStatusError } = createRuntime();

    await runtime.trimNow("conversation-a");

    expect(invokeTauriMock).toHaveBeenCalledWith("conversation.archive", {
      input: { conversationId: "conversation-a" },
    });
    expect(invokeTauriMock).not.toHaveBeenCalledWith(
      "conversation.foregroundLightSnapshot",
      expect.anything(),
    );
    expect(syncUnarchivedConversations).toHaveBeenCalledWith("conversation_archived");
    expect(switchUnarchivedConversation).toHaveBeenCalledWith("conversation-b");
    expect(setStatusError).not.toHaveBeenCalled();
  });

  it("归档期间当前会话已切走时，不覆盖用户的新选择", async () => {
    invokeTauriMock.mockImplementation(async (command: string) => {
      if (command === "conversation.archive") {
        return { success: true, activeConversationId: "conversation-b" };
      }
      return { messages: [] };
    });
    const { runtime, currentConversationId, switchUnarchivedConversation } = createRuntime();

    const archiveTask = runtime.trimNow("conversation-a");
    currentConversationId.value = "conversation-c";
    await archiveTask;

    expect(switchUnarchivedConversation).not.toHaveBeenCalled();
    expect(invokeTauriMock).toHaveBeenCalledWith(
      "conversation.foregroundLightSnapshot",
      expect.objectContaining({
        input: expect.objectContaining({ conversationId: "conversation-c" }),
      }),
    );
  });

  it("归档非当前会话时保持当前会话不变", async () => {
    invokeTauriMock.mockResolvedValue({ success: true, activeConversationId: "conversation-c" });
    const { runtime, switchUnarchivedConversation } = createRuntime();

    await runtime.trimNow("conversation-b");

    expect(switchUnarchivedConversation).not.toHaveBeenCalled();
    expect(invokeTauriMock).toHaveBeenCalledTimes(1);
  });
});
