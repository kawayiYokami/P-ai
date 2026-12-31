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

describe("未归档会话项的字段投影", () => {
  it("子会话实时状态覆盖快照，委托独立结束，父会话保持空闲", () => {
    const sideConversationRuntimeMap = ref<Record<string, string>>({});
    const unarchivedConversations = ref([{
      conversationId: "parent", runtimeState: "idle", runningDelegateCount: 1,
      childConversations: [{ conversationId: "child", runtimeState: "assistant_streaming" }],
    }]);
    const { chatUnarchivedConversationItems } = useChatConversationItemsDerivedState({
      ...bindingsWith([]), sideConversationRuntimeMap, unarchivedConversations,
    });
    const row = () => chatUnarchivedConversationItems.value[0];
    expect(row()).toMatchObject({ runningChildCount: 1, runningDelegateCount: 1, runtimeState: "idle" });
    sideConversationRuntimeMap.value = { child: "idle", unrelated: "assistant_streaming" };
    expect(row()).toMatchObject({ runningChildCount: 0, runningDelegateCount: 1 });
    unarchivedConversations.value[0]!.runningDelegateCount = 0;
    expect(row()).toMatchObject({ runningChildCount: 0, runningDelegateCount: 0 });
    sideConversationRuntimeMap.value.child = "organizing_context";
    expect(row().runningChildCount).toBe(1);
  });
  it("远程联系人初次加载即显示委托数，结束后归零", () => {
    const remote = ref([{ conversationId: "guild", runningDelegateCount: 2 }]);
    const state = useChatConversationItemsDerivedState({ ...bindingsWith([]), remoteImContactConversations: remote });
    expect(state.chatRemoteImConversationItems.value[0]?.runningDelegateCount).toBe(2);
    remote.value[0]!.runningDelegateCount = 0;
    expect(state.chatRemoteImConversationItems.value[0]?.runningDelegateCount).toBe(0);
  });
  it("QQ 三类会话保留真实平台和场景，同名的其他平台不改写", () => {
    const scenes = ["private", "group", "guild"];
    const items = scenes.map((remoteContactType) => ({
      conversationId: `qq-${remoteContactType}`, platform: "qq_official", remoteContactType,
    }));
    const state = useChatConversationItemsDerivedState(bindingsWith([
      ...items, { conversationId: "onebot", platform: "onebot_v11", remoteContactType: "group" },
    ]));
    expect(state.chatRemoteImConversationItems.value.map((item) => [item.remotePlatform, item.remoteContactType]))
      .toEqual([["qq_official", "private"], ["qq_official", "group"], ["qq_official", "guild"], ["onebot_v11", "group"]]);
  });

  it("本地和远程概览都保留自动化数量", () => {
    const state = useChatConversationItemsDerivedState({
      ...bindingsWith([{ conversationId: "remote", automationCount: 3 }]),
      unarchivedConversations: ref([{ conversationId: "local", automationCount: 2 }]),
    });
    expect(state.chatUnarchivedConversationItems.value[0].automationCount).toBe(2);
    expect(state.chatRemoteImConversationItems.value[0].automationCount).toBe(3);
  });
  it("会话记录的外部模型、档位与绑定标记必须被投影保留", () => {
    // 逐字段重建的投影漏列一个字段就等于丢掉；主聊天窗口的模型行读的正是这份投影，
    // 漏了会让「会话里换过的模型」在刷新后回弹成人物默认值。
    const state = useChatConversationItemsDerivedState({
      trimmingConversationId: ref(""),
      compactingConversationId: ref(""),
      unarchivedConversations: ref([
        {
          conversationId: "conv-ext",
          title: "外部会话",
          agentId: "synth-external-a",
          externalModel: "claude-synth-sonnet",
          externalThinkingLevel: "high",
          externalBindingPresent: true,
        },
      ]),
      remoteImContactConversations: ref([]),
      backgroundConversationBadgeMap: ref({}),
    });
    const mapped = state.chatUnarchivedConversationItems.value[0];
    expect(mapped.externalModel).toBe("claude-synth-sonnet");
    expect(mapped.externalThinkingLevel).toBe("high");
    expect(mapped.externalBindingPresent).toBe(true);
  });

  it("没有外部绑定记录的会话投影出来是未绑定，不会凭空带上模型", () => {
    const state = useChatConversationItemsDerivedState({
      trimmingConversationId: ref(""),
      compactingConversationId: ref(""),
      unarchivedConversations: ref([
        { conversationId: "conv-builtin", title: "内置会话", agentId: "agent-a" },
      ]),
      remoteImContactConversations: ref([]),
      backgroundConversationBadgeMap: ref({}),
    });
    const mapped = state.chatUnarchivedConversationItems.value[0];
    expect(mapped.externalModel).toBeUndefined();
    expect(mapped.externalBindingPresent).toBe(false);
  });
});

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
