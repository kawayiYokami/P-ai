import { computed, shallowRef } from "vue";
import { describe, expect, it } from "vitest";
import type { ChatMessage } from "../../../types/app";
import { useChatMessageBlocks } from "./use-chat-turns";
import { blockRenderId, blockSelectionKey } from "./use-chat-virtual-list";
import {
  appendReasoningDeltaToStreamBlocks,
  appendTextDeltaToStreamBlocks,
  applyAssistantToolEventToStreamBlocks,
  applyAssistantToolResultToStreamBlocks,
} from "../../../utils/chat-message-semantics";

describe("useChatMessageBlocks 按正文拆分气泡", () => {
  it("流式多段正文逐步拆分为独立气泡，已出现气泡身份不变，仅末尾气泡保持流式", () => {
    let streamBlocks = appendReasoningDeltaToStreamBlocks([], "先思考1");
    streamBlocks = appendTextDeltaToStreamBlocks(streamBlocks, "第一段正文");

    const allMessages = shallowRef<ChatMessage[]>([
      {
        id: "msg-1",
        role: "assistant",
        parts: [{ type: "text", text: "" }],
        contentBlocks: streamBlocks,
        providerMeta: {
          _streaming: true,
          _stableRenderId: "stable-1",
        },
      },
    ]);

    const { visibleMessageBlocks } = useChatMessageBlocks({
      allMessages,
      activeChatApiConfig: computed(() => null),
      perfDebug: false,
      perfNow: () => 0,
    });

    expect(visibleMessageBlocks.value).toHaveLength(1);
    expect(visibleMessageBlocks.value[0]?.text).toBe("第一段正文");
    expect(visibleMessageBlocks.value[0]?.isStreaming).toBe(true);
    expect(blockRenderId(visibleMessageBlocks.value[0]!)).toBe("stable-1");

    // 工具调用开始：第一段气泡收口，新增第二段工具气泡承载流式态
    streamBlocks = applyAssistantToolEventToStreamBlocks(streamBlocks, JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{ id: "call-1", type: "function", function: { name: "read", arguments: "{\"path\":\"a.ts\"}" } }],
    }));
    allMessages.value = [{
      ...allMessages.value[0]!,
      contentBlocks: streamBlocks,
    }];

    expect(visibleMessageBlocks.value).toHaveLength(2);
    expect(blockRenderId(visibleMessageBlocks.value[0]!)).toBe("stable-1");
    expect(blockRenderId(visibleMessageBlocks.value[1]!)).toBe("stable-1::seg:1");
    expect(visibleMessageBlocks.value[0]?.isStreaming).toBe(false);
    expect(visibleMessageBlocks.value[0]?.text).toBe("第一段正文");
    expect(visibleMessageBlocks.value[0]?.activityItems.map((i) => i.kind)).toEqual(["reasoning"]);
    expect(visibleMessageBlocks.value[1]?.isStreaming).toBe(true);
    expect(visibleMessageBlocks.value[1]?.text).toBe("");
    expect(visibleMessageBlocks.value[1]?.activityItems.map((i) => i.kind)).toEqual(["tool"]);

    // 工具完成并产出第二段正文：仍在第二段气泡内生长，不重建第一段气泡
    streamBlocks = applyAssistantToolResultToStreamBlocks(streamBlocks, JSON.stringify({
      role: "tool",
      tool_call_id: "call-1",
      content: "ok",
    }));
    streamBlocks = appendTextDeltaToStreamBlocks(streamBlocks, "第二段正文");
    allMessages.value = [{
      ...allMessages.value[0]!,
      contentBlocks: streamBlocks,
    }];

    expect(visibleMessageBlocks.value).toHaveLength(2);
    expect(blockRenderId(visibleMessageBlocks.value[0]!)).toBe("stable-1");
    expect(blockRenderId(visibleMessageBlocks.value[1]!)).toBe("stable-1::seg:1");
    expect(visibleMessageBlocks.value[1]?.text).toBe("第二段正文");
    expect(visibleMessageBlocks.value[1]?.isStreaming).toBe(true);

    // 同一聚合消息的所有气泡共享聚合消息选择键
    expect(blockSelectionKey(visibleMessageBlocks.value[0]!)).toBe("stable-1");
    expect(blockSelectionKey(visibleMessageBlocks.value[1]!)).toBe("stable-1");

    // 落盘后刷新重载（无 contentBlocks，仅 toolCall + parts）：气泡数、正文、活动归属与 renderId 完全一致
    allMessages.value = [{
      id: "msg-1",
      role: "assistant",
      parts: [{ type: "text", text: "第二段正文" }],
      toolCall: [
        {
          role: "assistant",
          reasoning_content: "先思考1",
          content: "第一段正文",
          tool_calls: [{ id: "call-1", type: "function", function: { name: "read", arguments: "{\"path\":\"a.ts\"}" } }],
        },
        {
          role: "tool",
          tool_call_id: "call-1",
          content: "ok",
        },
      ],
      providerMeta: {
        _stableRenderId: "stable-1",
      },
    }];

    expect(visibleMessageBlocks.value).toHaveLength(2);
    expect(blockRenderId(visibleMessageBlocks.value[0]!)).toBe("stable-1");
    expect(blockRenderId(visibleMessageBlocks.value[1]!)).toBe("stable-1::seg:1");
    expect(visibleMessageBlocks.value.map((b) => b.text)).toEqual(["第一段正文", "第二段正文"]);
    expect(visibleMessageBlocks.value.map((b) => b.isStreaming)).toEqual([false, false]);
    expect(visibleMessageBlocks.value[0]?.activityItems.map((i) => i.kind)).toEqual(["reasoning"]);
    expect(visibleMessageBlocks.value[1]?.activityItems.map((i) => i.kind)).toEqual(["tool"]);
  });

  it("多段气泡各自计算并展示本气泡 token 统计，而非只挂在最后一条并汇总整条消息", () => {
    const u1 = [1000, 100, 1100, 800, 0, 0, 0, 0];
    const u2 = [2000, 200, 2200, 1000, 0, 0, 0, 0];
    const allMessages = shallowRef<ChatMessage[]>([
      {
        id: "msg-usage-1",
        role: "assistant",
        parts: [{ type: "text", text: "第二段正文" }],
        toolCall: [
          {
            role: "assistant",
            content: "第一段正文",
            tool_calls: [{ id: "call-1", type: "function", function: { name: "read", arguments: "{\"path\":\"a.ts\"}" } }],
            u: u1,
          },
          {
            role: "tool",
            tool_call_id: "call-1",
            content: "ok",
          },
        ],
        providerMeta: {
          u: u2,
        },
      },
    ]);

    const { visibleMessageBlocks } = useChatMessageBlocks({
      allMessages,
      activeChatApiConfig: computed(() => null),
      perfDebug: false,
      perfNow: () => 0,
    });

    expect(visibleMessageBlocks.value).toHaveLength(2);
    expect(visibleMessageBlocks.value[0]?.turnUsage).toEqual({
      input: 1000,
      output: 100,
      cacheRead: 800,
      cacheHitRate: 0.8,
    });
    expect(visibleMessageBlocks.value[1]?.turnUsage).toEqual({
      input: 2000,
      output: 200,
      cacheRead: 1000,
      cacheHitRate: 0.5,
    });
  });
});
