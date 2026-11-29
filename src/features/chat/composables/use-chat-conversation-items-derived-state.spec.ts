import { describe, expect, it } from "vitest";
import { ref } from "vue";
import { useChatConversationItemsDerivedState } from "./use-chat-conversation-items-derived-state";

function bindingsWith(remoteImContactConversations: unknown[]) {
  return {
    trimmingConversationId: ref(""),
    compactingConversationId: ref(""),
    unarchivedConversations: ref([]),
    remoteImContactConversations: ref(remoteImContactConversations),
    backgroundConversationBadgeMap: ref({}),
  };
}

describe("远程会话概述项的时间口径", () => {
  it("保留后端给的 updatedAt，不被最后一次外发时间顶掉", () => {
    // 后端当前 lastMessageAt = 最后一次 assistant 外发；updatedAt = 会话最后一次写入
    const state = useChatConversationItemsDerivedState(bindingsWith([
      {
        contactId: "c-1",
        conversationId: "remote-1",
        title: "红豆",
        lastMessageAt: "2026-08-01T00:00:00Z",
        updatedAt: "2026-08-21T00:00:00Z",
      },
    ]));
    const mapped = state.chatRemoteImConversationItems.value[0];
    expect(mapped.lastMessageAt).toBe("2026-08-01T00:00:00Z");
    expect(mapped.updatedAt).toBe("2026-08-21T00:00:00Z");
  });

  it("缺少 updatedAt 时仍回落到 lastMessageAt", () => {
    const state = useChatConversationItemsDerivedState(bindingsWith([
      { contactId: "c-2", conversationId: "remote-2", lastMessageAt: "2026-08-02T00:00:00Z" },
    ]));
    const mapped = state.chatRemoteImConversationItems.value[0];
    expect(mapped.updatedAt).toBe("2026-08-02T00:00:00Z");
    expect(mapped.lastMessageAt).toBe("2026-08-02T00:00:00Z");
  });
});
