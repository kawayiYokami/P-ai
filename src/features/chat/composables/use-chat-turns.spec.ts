import { computed, shallowRef } from "vue";
import { describe, expect, it } from "vitest";
import { useChatMessageBlocks } from "./use-chat-turns";
import type { ChatMessage, ToolCallMessage } from "../../../types/app";

function assistantToolEvent(text: string, ids: string[] = []): ToolCallMessage {
  return {
    role: "assistant",
    content: text,
    reasoning_content: "",
    tool_calls: ids.map((id) => ({
      id,
      type: "function",
      function: { name: "read_file", arguments: "{}" },
    })),
  };
}

function toolResultEvent(id: string, content: string): ToolCallMessage {
  return {
    role: "tool",
    content,
    tool_call_id: id,
    tool_calls: [],
  };
}

function assistantMessage(id: string, toolCall: ToolCallMessage[]): ChatMessage {
  return {
    id,
    role: "assistant",
    createdAt: "2026-01-01T00:00:00Z",
    parts: [],
    toolCall,
  } as ChatMessage;
}

function visibleToolItems(messages: ChatMessage[]) {
  const allMessages = shallowRef<ChatMessage[]>(messages);
  const api = useChatMessageBlocks({
    allMessages,
    activeChatApiConfig: computed(() => null),
    perfDebug: false,
    perfNow: () => 0,
  });
  return api.visibleMessageBlocks.value.flatMap((block) =>
    block.activityItems
      .filter((item) => item.kind === "tool")
      .map((item) => ({
        blockId: block.id,
        toolCallId: String(item.toolCallId || ""),
        resultText: String(item.resultText || ""),
      })),
  );
}

function summaryBlocks(messages: ChatMessage[]) {
  const allMessages = shallowRef<ChatMessage[]>(messages);
  const api = useChatMessageBlocks({
    allMessages,
    activeChatApiConfig: computed(() => null),
    perfDebug: false,
    perfNow: () => 0,
  });
  return api.visibleMessageBlocks.value;
}

describe("消息组末尾用量汇总", () => {
  it("逐条相加工具事件与正文的 u，命中率 = 缓存读 / 输入", () => {
    const message = assistantMessage("m1", [
      { ...assistantToolEvent("", ["call_1"]), u: [1000, 100, 1100, 400, 0, 0, 0, 0] },
      toolResultEvent("call_1", "ok"),
      { ...assistantToolEvent("", ["call_2"]), u: [2000, 200, 2200, 1000, 50, 0, 0, 0] },
      toolResultEvent("call_2", "ok"),
    ]);
    message.providerMeta = { u: [500, 50, 550, 250, 0, 0, 0, 0] };

    const [block] = summaryBlocks([message]);

    expect(block.turnUsage).toEqual({
      input: 3500,
      output: 350,
      cacheRead: 1650,
      cacheHitRate: 1650 / 3500,
    });
  });

  it("输入为 0 时不给命中率", () => {
    const message = assistantMessage("m1", [
      { ...assistantToolEvent("", ["call_1"]), u: [0, 10, 10, 0, 0, 0, 0, 0] },
      toolResultEvent("call_1", "ok"),
    ]);

    const [block] = summaryBlocks([message]);

    expect(block.turnUsage).toEqual({ input: 0, output: 10, cacheRead: 0 });
    expect(block.turnUsage?.cacheHitRate).toBeUndefined();
  });

  it("旧消息没有 u 时不出现用量", () => {
    const message = assistantMessage("m1", [
      assistantToolEvent("", ["call_1"]),
      toolResultEvent("call_1", "ok"),
    ]);

    const [block] = summaryBlocks([message]);

    expect(block.turnUsage).toBeUndefined();
  });
});

describe("工具调用展示层消解重复", () => {
  it("同一消息内先有预写占位、后有真实结果时只展示一次，且展示真实结果", () => {
    const items = visibleToolItems([
      assistantMessage("m1", [
        assistantToolEvent("", ["call_1"]),
        toolResultEvent("call_1", "工具执行尚未返回结果"),
        toolResultEvent("call_1", "真实结果"),
      ]),
    ]);

    expect(items.length).toBe(1);
    expect(items[0].resultText).toContain("真实结果");
  });

  it("压缩后新消息继承同一轮工具事件时，时间线上只展示一次", () => {
    const items = visibleToolItems([
      assistantMessage("m1", [
        assistantToolEvent("", ["call_1"]),
        toolResultEvent("call_1", "真实结果"),
      ]),
      assistantMessage("m2", [
        assistantToolEvent("压缩前的总结", ["call_1"]),
        toolResultEvent("call_1", "真实结果"),
      ]),
    ]);

    expect(items.length).toBe(1);
    expect(items[0].blockId).toBe("m1");
  });
});

describe("上下文占用边界", () => {
  it("种子边界之后从 0 起算，不回退到边界前的旧用量", () => {
    const previous = assistantMessage("m1", []);
    previous.providerMeta = { contextUsageRatio: 0.82 };
    const seed = {
      id: "seed",
      role: "user",
      createdAt: "2026-01-02T00:00:00Z",
      parts: [],
      speakerAgentId: "system",
      providerMeta: { message_meta: { kind: "summary_context_seed" } },
    } as ChatMessage;
    const allMessages = shallowRef<ChatMessage[]>([previous, seed]);
    const api = useChatMessageBlocks({
      allMessages,
      activeChatApiConfig: computed(() => null),
      perfDebug: false,
      perfNow: () => 0,
    });

    // 外部会话没有内置模型配置（窗口取不到）时，旧的 20k 兜底会折成满格。
    expect(api.chatUsagePercent.value).toBe(0);
  });

  it("外部会话清空上下文边界（context_compaction + externalContextCleared）按时间线落在末尾且水位线归零", () => {
    const previous = assistantMessage("m1", []);
    previous.createdAt = "2026-12-06T12:00:00Z";
    previous.providerMeta = { contextUsageRatio: 0.42 };
    const cleared = {
      id: "cleared-1",
      role: "user",
      createdAt: "2026-12-06T12:05:00Z",
      parts: [{ type: "text", text: "## 上下文已清空" }],
      speakerAgentId: "system",
      providerMeta: {
        message_meta: {
          kind: "context_compaction",
          externalContextCleared: true,
        },
      },
    } as ChatMessage;
    const allMessages = shallowRef<ChatMessage[]>([previous, cleared]);
    const api = useChatMessageBlocks({
      allMessages,
      activeChatApiConfig: computed(() => null),
      perfDebug: false,
      perfNow: () => 0,
    });

    expect(api.chatUsagePercent.value).toBe(0);
  });

  it("用量 8 元组支持内部与外部口径，且外部不再把 cachedReadTokens 合成进 input", () => {
    const internalMsg = assistantMessage("m-internal", []);
    internalMsg.parts = [{ type: "text", text: "ok" }];
    internalMsg.providerMeta = {
      u: [4200, 150, 4350, 2100, 500, 0, 0, 40],
    };
    const externalMsg = assistantMessage("m-external", []);
    externalMsg.parts = [{ type: "text", text: "ok" }];
    externalMsg.providerMeta = {
      effectivePromptSource: "external_usage_update",
      u: [2160, 493, 15070, 12417, 0, 0, 0, 451],
    };
    const allMessages = shallowRef<ChatMessage[]>([internalMsg, externalMsg]);
    const api = useChatMessageBlocks({
      allMessages,
      activeChatApiConfig: computed(() => null),
      perfDebug: false,
      perfNow: () => 0,
    });

    const blocks = api.visibleMessageBlocks.value;
    expect(blocks[0]?.turnUsage).toEqual({
      input: 4200,
      output: 150,
      cacheRead: 2100,
      cacheHitRate: 0.5,
    });
    expect(blocks[1]?.turnUsage).toEqual({
      input: 2160,
      output: 493,
      cacheRead: 12417,
      cacheHitRate: 12417 / (2160 + 12417),
    });
  });
});
