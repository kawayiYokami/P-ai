import { describe, expect, it } from "vitest";
import {
  appendReasoningDeltaToStreamBlocks,
  appendTextDeltaToStreamBlocks,
  applyAssistantToolEventToStreamBlocks,
  applyAssistantToolResultToStreamBlocks,
  assistantTextFromStreamBlocks,
  projectAssistantBubbleSegments,
  projectMessageForDisplay,
  streamBlocksToActivityItems,
  streamBlocksToActivitySummaryItems,
} from "./chat-message-semantics";
import type { ChatMessage, ToolCallMessage } from "../types/app";

const CALL_A = "call_a";
const CALL_B = "call_b";

function makeToolCallEvent(
  role: "assistant" | "tool",
  content: string,
  toolCallIds: string[] = [],
  toolCallId?: string,
  reasoningContent?: string,
): ToolCallMessage {
  return {
    role,
    content,
    reasoning_content: reasoningContent,
    tool_calls: toolCallIds.map((id) => ({
      id,
      type: "function",
      function: { name: "toolA", arguments: "{}" },
    })),
    tool_call_id: toolCallId,
  };
}

function makeAssistantMessage(
  partsText: string,
  toolCall: ToolCallMessage[],
): ChatMessage {
  return {
    id: "test-message",
    role: "assistant",
    parts: [{ type: "text", text: partsText }],
    toolCall,
  };
}

describe("projectAssistantBubbleSegments 一气泡一正文", () => {
  it("单段正文（思考 + 若干工具 + 正文）合并为一个气泡且不出现 toolcall 标记", () => {
    const msg = makeAssistantMessage("最终回答", [
      makeToolCallEvent("assistant", "", [CALL_A], undefined, "思考1"),
      makeToolCallEvent("tool", "结果A", [], CALL_A),
      makeToolCallEvent("assistant", "", [CALL_B], undefined, "思考2"),
      makeToolCallEvent("tool", "结果B", [], CALL_B),
    ]);
    const segments = projectAssistantBubbleSegments(msg);
    expect(segments).toHaveLength(1);
    expect(segments[0]?.text).toBe("最终回答");
    expect(segments[0]?.text).not.toContain("[toolcall:");
    expect(segments[0]?.activityItems.map((item) => item.kind)).toEqual([
      "reasoning",
      "tool",
      "reasoning",
      "tool",
    ]);
    expect(segments[0]?.toolCalls.map((call) => call.toolCallId)).toEqual([CALL_A, CALL_B]);
  });

  it("多段正文拆为对应数量气泡，每段正文上方仅包含本段之前的思考与工具", () => {
    const msg = makeAssistantMessage("正文2", [
      makeToolCallEvent("assistant", "正文1", [CALL_A], undefined, "思考1"),
      makeToolCallEvent("tool", "结果A", [], CALL_A),
      makeToolCallEvent("assistant", "", [CALL_B], undefined, "思考2"),
      makeToolCallEvent("tool", "结果B", [], CALL_B),
    ]);
    const segments = projectAssistantBubbleSegments(msg);
    expect(segments).toHaveLength(2);
    expect(segments[0]?.text).toBe("正文1");
    expect(segments[0]?.activityItems.map((item) => item.kind)).toEqual(["reasoning"]);
    expect(segments[1]?.text).toBe("正文2");
    expect(segments[1]?.activityItems.map((item) => item.kind)).toEqual(["tool", "reasoning", "tool"]);
    expect(segments[1]?.toolCalls.map((call) => call.toolCallId)).toEqual([CALL_A, CALL_B]);
  });

  it("历史消息残留 [toolcall:...] 标记一律剥离", () => {
    const msg = makeAssistantMessage(
      `正文1 [toolcall:${CALL_A}][toolcall:${CALL_B}]正文2`,
      [
        makeToolCallEvent("assistant", `正文1 [toolcall:${CALL_A}]`, [CALL_A]),
        makeToolCallEvent("tool", "结果", [], CALL_A),
        makeToolCallEvent("assistant", "", [CALL_B]),
        makeToolCallEvent("tool", "结果2", [], CALL_B),
        makeToolCallEvent("assistant", "正文2"),
      ],
    );
    const segments = projectAssistantBubbleSegments(msg);
    expect(segments.map((item) => item.text)).toEqual(["正文1", "正文2"]);
    expect(projectMessageForDisplay(msg).text).toBe("正文1\n\n正文2");
  });

  it("调度停在工具执行中、末尾无新正文时，残余思考与工具保留为可见气泡", () => {
    const msg = makeAssistantMessage("", [
      makeToolCallEvent("assistant", "正文1", [CALL_A]),
      makeToolCallEvent("tool", "结果A", [], CALL_A),
    ]);
    const segments = projectAssistantBubbleSegments(msg);
    expect(segments).toHaveLength(2);
    expect(segments[0]?.text).toBe("正文1");
    expect(segments[0]?.activityItems).toEqual([]);
    expect(segments[1]?.text).toBe("");
    expect(segments[1]?.activityItems.map((item) => item.kind)).toEqual(["tool"]);
  });

  it("流式路径与落盘路径产出一致的气泡结构", () => {
    let blocks = appendReasoningDeltaToStreamBlocks([], "思考1");
    blocks = appendTextDeltaToStreamBlocks(blocks, "正文1");
    blocks = applyAssistantToolEventToStreamBlocks(blocks, JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{ id: CALL_A, type: "function", function: { name: "toolA", arguments: "{}" } }],
    }));
    blocks = applyAssistantToolResultToStreamBlocks(blocks, JSON.stringify({
      role: "tool",
      tool_call_id: CALL_A,
      content: "结果A",
    }));
    blocks = appendReasoningDeltaToStreamBlocks(blocks, "思考2");
    blocks = appendTextDeltaToStreamBlocks(blocks, "正文2");

    const streamingMsg: ChatMessage = {
      id: "m-stream",
      role: "assistant",
      parts: [{ type: "text", text: "" }],
      contentBlocks: blocks,
    };
    const persistedMsg = makeAssistantMessage("正文2", [
      makeToolCallEvent("assistant", "正文1", [CALL_A], undefined, "思考1"),
      makeToolCallEvent("tool", "结果A", [], CALL_A),
    ]);
    persistedMsg.parts = [{ type: "text", text: "正文2", reasoningContent: "思考2" }];

    const streamSegments = projectAssistantBubbleSegments(streamingMsg, { isStreaming: false });
    const persistedSegments = projectAssistantBubbleSegments(persistedMsg, { isStreaming: false });

    expect(streamSegments.map((s) => s.text)).toEqual(persistedSegments.map((s) => s.text));
    expect(streamSegments.map((s) => s.activityItems.map((i) => i.kind))).toEqual(
      persistedSegments.map((s) => s.activityItems.map((i) => i.kind)),
    );
  });

  it("外部工具轮次的流式块与落盘事件投影出相同气泡", () => {
    let blocks = appendReasoningDeltaToStreamBlocks([], "先看 a.txt");
    blocks = appendTextDeltaToStreamBlocks(blocks, "我先读取 a.txt。");
    blocks = applyAssistantToolEventToStreamBlocks(blocks, JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{ id: CALL_A, type: "function", function: { name: "read", arguments: "{\"path\":\"a.txt\"}" } }],
    }));
    blocks = applyAssistantToolResultToStreamBlocks(blocks, JSON.stringify({
      role: "tool",
      tool_call_id: CALL_A,
      content: "17",
    }));
    blocks = appendReasoningDeltaToStreamBlocks(blocks, "再看 b.txt");
    blocks = appendTextDeltaToStreamBlocks(blocks, "a.txt 的内容是 17。接下来读取 b.txt。");
    blocks = applyAssistantToolEventToStreamBlocks(blocks, JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{ id: CALL_B, type: "function", function: { name: "read", arguments: "{\"path\":\"b.txt\"}" } }],
    }));
    blocks = applyAssistantToolResultToStreamBlocks(blocks, JSON.stringify({
      role: "tool",
      tool_call_id: CALL_B,
      content: "25",
    }));
    blocks = appendReasoningDeltaToStreamBlocks(blocks, "汇总结果");
    blocks = appendTextDeltaToStreamBlocks(blocks, "三个数字之和是 42。");

    const persistedMsg = makeAssistantMessage("三个数字之和是 42。", [
      makeToolCallEvent("assistant", "我先读取 a.txt。", [CALL_A], undefined, "先看 a.txt"),
      makeToolCallEvent("tool", "17", [], CALL_A),
      makeToolCallEvent(
        "assistant",
        "a.txt 的内容是 17。接下来读取 b.txt。",
        [CALL_B],
        undefined,
        "再看 b.txt",
      ),
      makeToolCallEvent("tool", "25", [], CALL_B),
    ]);
    persistedMsg.parts = [{
      type: "text",
      text: "三个数字之和是 42。",
      reasoningContent: "汇总结果",
    }];

    const streamSegments = projectAssistantBubbleSegments({
      id: "m-external-stream",
      role: "assistant",
      parts: [{ type: "text", text: "" }],
      contentBlocks: blocks,
    }, { isStreaming: false });
    const persistedSegments = projectAssistantBubbleSegments(persistedMsg, { isStreaming: false });

    expect(streamSegments.map((segment) => segment.text)).toEqual([
      "我先读取 a.txt。",
      "a.txt 的内容是 17。接下来读取 b.txt。",
      "三个数字之和是 42。",
    ]);
    expect(persistedSegments.map((segment) => segment.text)).toEqual(
      streamSegments.map((segment) => segment.text),
    );
    expect(persistedSegments.map((segment) => segment.activityItems.map((item) => item.kind))).toEqual(
      streamSegments.map((segment) => segment.activityItems.map((item) => item.kind)),
    );
  });

  it("无工具调用消息仅产出一个气泡且保持纯正文", () => {
    const msg = makeAssistantMessage("纯正文文本", []);
    const segments = projectAssistantBubbleSegments(msg);
    expect(segments).toHaveLength(1);
    expect(segments[0]?.text).toBe("纯正文文本");
    expect(projectMessageForDisplay(msg).text).toBe("纯正文文本");
  });

  it("同一轮内思考与正文交错小块发送仍合并为一个气泡", () => {
    let blocks = appendReasoningDeltaToStreamBlocks([], "先思考");
    blocks = appendTextDeltaToStreamBlocks(blocks, "src/");
    blocks = appendReasoningDeltaToStreamBlocks(blocks, "再看路径");
    blocks = appendTextDeltaToStreamBlocks(blocks, "one_dragon_qt/");
    blocks = appendTextDeltaToStreamBlocks(blocks, "WorldPatrolRouteRecorderPage.qml");

    expect(blocks).toHaveLength(1);
    expect(blocks[0]?.reasoning).toBe("先思考再看路径");
    expect(blocks[0]?.text).toBe(
      "src/one_dragon_qt/WorldPatrolRouteRecorderPage.qml",
    );

    const segments = projectAssistantBubbleSegments({
      id: "m-interleaved",
      role: "assistant",
      parts: [{ type: "text", text: "" }],
      contentBlocks: blocks,
    }, { isStreaming: false });
    expect(segments).toHaveLength(1);
    expect(segments[0]?.text).toBe(
      "src/one_dragon_qt/WorldPatrolRouteRecorderPage.qml",
    );
    expect(segments[0]?.activityItems.map((item) => item.kind)).toEqual(["reasoning"]);
  });

  it("工具轮次按 tool_call 边界拆块，不再按思考与正文交错拆块", () => {
    let blocks = appendReasoningDeltaToStreamBlocks([], "先看 a.txt");
    blocks = appendTextDeltaToStreamBlocks(blocks, "我先读取 a.txt。");
    blocks = applyAssistantToolEventToStreamBlocks(blocks, JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{ id: CALL_A, type: "function", function: { name: "read", arguments: "{\"path\":\"a.txt\"}" } }],
    }));
    blocks = applyAssistantToolResultToStreamBlocks(blocks, JSON.stringify({
      role: "tool",
      tool_call_id: CALL_A,
      content: "17",
    }));
    blocks = appendReasoningDeltaToStreamBlocks(blocks, "再看 b.txt");
    blocks = appendTextDeltaToStreamBlocks(blocks, "a.txt 的内容是 17。接下来读取 b.txt。");

    expect(blocks).toHaveLength(2);
    expect(blocks[0]?.reasoning).toBe("先看 a.txt");
    expect(blocks[0]?.text).toBe("我先读取 a.txt。");
    expect((blocks[0]?.tools || []).map((tool) => tool.toolCallId)).toEqual([CALL_A]);
    expect(blocks[1]?.reasoning).toBe("再看 b.txt");
    expect(blocks[1]?.text).toBe("a.txt 的内容是 17。接下来读取 b.txt。");
    expect(blocks[1]?.tools).toEqual([]);
  });

  it("流式期间调用 wrap_up 不拆开当前正文气泡，后续收尾正文合并在同一气泡内", () => {
    let blocks = appendReasoningDeltaToStreamBlocks([], "思考1");
    blocks = appendTextDeltaToStreamBlocks(blocks, "先给出结论");
    blocks = applyAssistantToolEventToStreamBlocks(blocks, JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{
        id: CALL_A,
        type: "function",
        function: { name: "wrap_up", arguments: JSON.stringify({ recap: "已完成", ask: "下一步？", actions: ["继续"] }) },
      }],
    }));
    blocks = applyAssistantToolResultToStreamBlocks(blocks, JSON.stringify({
      role: "tool",
      tool_call_id: CALL_A,
      content: "收尾卡片已展示",
    }));

    const midStreamMsg: ChatMessage = {
      id: "m-wrap-stream",
      role: "assistant",
      parts: [{ type: "text", text: "" }],
      contentBlocks: blocks,
    };
    const midSegments = projectAssistantBubbleSegments(midStreamMsg, { isStreaming: true });
    expect(midSegments).toHaveLength(1);
    expect(midSegments[0]?.text).toBe("先给出结论");
    expect(midSegments[0]?.toolCalls.map((c) => c.name)).toEqual(["wrap_up"]);

    blocks = appendTextDeltaToStreamBlocks(blocks, "补充一句收尾");
    const afterStreamMsg: ChatMessage = { ...midStreamMsg, contentBlocks: blocks };
    const afterSegments = projectAssistantBubbleSegments(afterStreamMsg, { isStreaming: false });
    expect(afterSegments).toHaveLength(1);
    expect(afterSegments[0]?.text).toBe("先给出结论\n\n补充一句收尾");
    expect(afterSegments[0]?.toolCalls.map((c) => c.name)).toEqual(["wrap_up"]);
  });

  it("拆分为多气泡时按气泡归属各自轮次的用量 u（流式收口与重载一致）", () => {
    const uRound1 = [1000, 50, 1050, 800, 0, 0, 0, 0];
    const uRound2 = [1200, 80, 1280, 900, 0, 0, 0, 0];
    const uRound3 = [1500, 120, 1620, 1200, 0, 0, 0, 0];

    const toolCall: ToolCallMessage[] = [
      {
        ...makeToolCallEvent("assistant", "", [CALL_A], undefined, "思考1"),
        u: uRound1,
      },
      makeToolCallEvent("tool", "结果A", [], CALL_A),
      {
        ...makeToolCallEvent("assistant", "正文1", [CALL_B], undefined, "思考2"),
        u: uRound2,
      },
      makeToolCallEvent("tool", "结果B", [], CALL_B),
    ];

    const persistedMsg: ChatMessage = {
      id: "m-usage-persisted",
      role: "assistant",
      parts: [{ type: "text", text: "正文2" }],
      toolCall,
      providerMeta: { u: uRound3 },
    };
    const persistedSegments = projectAssistantBubbleSegments(persistedMsg, { isStreaming: false });
    expect(persistedSegments).toHaveLength(2);
    expect(persistedSegments[0]?.text).toBe("正文1");
    expect(persistedSegments[0]?.usageTuples).toEqual([uRound1, uRound2]);
    expect(persistedSegments[1]?.text).toBe("正文2");
    expect(persistedSegments[1]?.usageTuples).toEqual([uRound3]);

    let blocks = appendReasoningDeltaToStreamBlocks([], "思考1");
    blocks = applyAssistantToolEventToStreamBlocks(blocks, JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{ id: CALL_A, type: "function", function: { name: "toolA", arguments: "{}" } }],
    }));
    blocks = applyAssistantToolResultToStreamBlocks(blocks, JSON.stringify({
      role: "tool",
      tool_call_id: CALL_A,
      content: "结果A",
    }));
    blocks = appendReasoningDeltaToStreamBlocks(blocks, "思考2");
    blocks = appendTextDeltaToStreamBlocks(blocks, "正文1");
    blocks = applyAssistantToolEventToStreamBlocks(blocks, JSON.stringify({
      role: "assistant",
      content: "正文1",
      tool_calls: [{ id: CALL_B, type: "function", function: { name: "toolA", arguments: "{}" } }],
    }));
    blocks = applyAssistantToolResultToStreamBlocks(blocks, JSON.stringify({
      role: "tool",
      tool_call_id: CALL_B,
      content: "结果B",
    }));
    blocks = appendTextDeltaToStreamBlocks(blocks, "正文2");

    const completedStreamMsg: ChatMessage = {
      id: "m-usage-stream",
      role: "assistant",
      parts: [{ type: "text", text: "正文2" }],
      contentBlocks: blocks,
      toolCall,
      providerMeta: { u: uRound3 },
    };
    const streamSegments = projectAssistantBubbleSegments(completedStreamMsg, { isStreaming: false });
    expect(streamSegments).toHaveLength(2);
    expect(streamSegments[0]?.usageTuples).toEqual([uRound1, uRound2]);
    expect(streamSegments[1]?.usageTuples).toEqual([uRound3]);
  });
});

describe("streamBlocksToActivityItems 按事件切块后的块粒度出条目", () => {
  const blocks = [
    {
      reasoning: "思考1",
      text: `正文1 [toolcall:${CALL_A}]`,
      tools: [
        { toolCallId: CALL_A, name: "toolA", argsText: "{}", status: "done" },
      ],
    },
    {
      reasoning: "",
      text: `正文2 [toolcall:${CALL_B}]`,
      tools: [
        { toolCallId: CALL_B, name: "toolB", argsText: "{}", status: "done" },
      ],
    },
  ];

  it("展开明细：每块一个 content item，自动剥离残留 toolcall 标记", () => {
    const items = streamBlocksToActivityItems(blocks);
    const kinds = items.map((item) => item.kind);
    expect(kinds).toEqual(["reasoning", "content", "tool", "content", "tool"]);
    const contents = items.filter((item) => item.kind === "content");
    expect(contents.map((item) => item.text)).toEqual(["正文1", "正文2"]);
    const tools = items.filter((item) => item.kind === "tool");
    expect(tools.map((item) => item.name)).toEqual(["toolA", "toolB"]);
  });

  it("折叠 summary：与展开明细相同的交错顺序", () => {
    const items = streamBlocksToActivitySummaryItems(blocks);
    const kinds = items.map((item) => item.kind);
    expect(kinds).toEqual(["reasoning", "content", "tool", "content", "tool"]);
    const tools = items.filter((item) => item.kind === "tool");
    expect(tools.map((item) => item.name)).toEqual(["toolA", "toolB"]);
  });

  it("单正文块（无工具）仍只生成一个 content item（现状回归）", () => {
    const items = streamBlocksToActivityItems([{ reasoning: "", text: "纯正文", tools: [] }]);
    expect(items.filter((item) => item.kind === "content")).toHaveLength(1);
  });

  it("纯工具块（无正文）工具保留在块尾", () => {
    const items = streamBlocksToActivityItems([
      { reasoning: "", text: "", tools: [{ toolCallId: CALL_A, name: "toolA", argsText: "{}", status: "done" }] },
    ]);
    expect(items.map((item) => item.kind)).toEqual(["tool"]);
    const tools = items.filter((item) => item.kind === "tool");
    expect(tools[0].name).toBe("toolA");
  });
});

describe("appendTextDeltaToStreamBlocks 工具后切新块且不写入 toolcall 标记", () => {
  it("工具事件后正文 delta 开新块，不写入 [toolcall:*] 标记", () => {
    const blocks = appendTextDeltaToStreamBlocks([], "正文1。");
    const withTool = applyAssistantToolEventToStreamBlocks(blocks, JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{
        id: CALL_A,
        type: "function",
        function: { name: "toolA", arguments: "{}" },
      }],
    }));
    const next = appendTextDeltaToStreamBlocks(withTool, "正文2。");

    expect(next).toEqual([
      {
        reasoning: "",
        reasoningCharCount: 0,
        text: "正文1。",
        tools: [{
          toolCallId: CALL_A,
          name: "toolA",
          argsText: "",
          resultText: undefined,
          status: "doing",
        }],
        pendingTextBreak: true,
      },
      {
        reasoning: "",
        reasoningCharCount: 0,
        text: "正文2。",
        tools: [],
        pendingTextBreak: false,
      },
    ]);
    expect(assistantTextFromStreamBlocks(next)).toBe("正文1。\n\n正文2。");
  });
});

describe("工具调用空参数不落成裸的 {}", () => {
  const emptyArgShapes: Array<[string, string | Record<string, unknown> | unknown[]]> = [
    ["字符串 \"{}\"", "{}"],
    ["空对象", {}],
    ["空数组", []],
  ];

  for (const [label, argsValue] of emptyArgShapes) {
    it(`arguments 为${label}时 argsText 归一为空串`, () => {
      const blocks = applyAssistantToolEventToStreamBlocks([], JSON.stringify({
        role: "assistant",
        content: null,
        tool_calls: [{
          id: CALL_A,
          type: "function",
          function: { name: "get_session", arguments: argsValue },
        }],
      }));
      expect(blocks[0]?.tools?.[0]?.argsText).toBe("");
    });
  }

  it("arguments 缺失时 argsText 归一为空串", () => {
    const blocks = applyAssistantToolEventToStreamBlocks([], JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{
        id: CALL_A,
        type: "function",
        function: { name: "get_session" },
      }],
    }));
    expect(blocks[0]?.tools?.[0]?.argsText).toBe("");
  });

  it("有参数的工具 argsText 原样保留", () => {
    const argsText = JSON.stringify({ path: "src/a.ts" });
    const blocks = applyAssistantToolEventToStreamBlocks([], JSON.stringify({
      role: "assistant",
      content: null,
      tool_calls: [{
        id: CALL_A,
        type: "function",
        function: { name: "read", arguments: argsText },
      }],
    }));
    expect(blocks[0]?.tools?.[0]?.argsText).toBe(argsText);
  });

  it("空参数工具活动项不带参数文本，仍保留工具名", () => {
    const items = streamBlocksToActivityItems([{
      reasoning: "",
      reasoningCharCount: 0,
      text: "",
      tools: [{
        toolCallId: CALL_A,
        name: "get_session",
        argsText: "",
        resultText: "会话列表",
        status: "done",
      }],
      pendingTextBreak: false,
    }]);
    const tool = items.find((item) => item.kind === "tool");
    expect(tool?.name).toBe("get_session");
    expect(tool?.argsText).toBe("");
  });
});
