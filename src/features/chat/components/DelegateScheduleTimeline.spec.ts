import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import DelegateScheduleTimeline from "./DelegateScheduleTimeline.vue";
import {
  applyDelegateCursorUpdate,
  buildDelegateCursorPollQuery,
  createDelegateTimelineCursor,
} from "./delegate-timeline-cursor";
import { i18n } from "../../../i18n";
import type { ArchiveBlockPage, ConversationDelegateStatusSummary, ScheduleRun } from "../../../types/app";

describe("DelegateScheduleTimeline", () => {
  it("renders thought, semantic tool calls, and final text cleanly", async () => {
    const initialRuns: ScheduleRun[] = [
      {
        runId: "run-1",
        conversationId: "conv-1",
        status: "completed",
        startedAt: "2026-11-02T10:00:00Z",
        updatedAt: "2026-11-02T10:01:14Z",
        elapsedMs: 74000,
        requestCount: 14,
        toolCallCount: 1,
        model: "workbuddy/deepseek-v4.1-flash",
        events: [],
      },
    ];

    const initialBlockPage: ArchiveBlockPage = {
      messages: [
        {
          id: "msg-1",
          role: "assistant",
          parts: [{ type: "text", text: "已为您完成看板要求与规范检索。" }],
          activityItems: [
            {
              kind: "reasoning",
              id: "act-1",
              text: "先检索关于「人格只显示这个人格负责的议题的状态」的要求与规则...",
            },
            {
              kind: "tool",
              id: "act-2",
              name: "deeprecall_search",
              argsText: JSON.stringify({ query: "人格 议题状态" }),
              resultText: "检索结果：包含3条相关规则",
              status: "done",
            },
          ],
        },
      ],
      blocks: [],
      selectedBlockId: 0,
      hasPrevBlock: false,
      hasNextBlock: false,
    };

    const statusSnapshot: ConversationDelegateStatusSummary = {
      delegateId: "conv-1",
      kind: "delegate",
      conversationId: "conv-1",
      rootConversationId: "root-1",
      title: "委托",
      status: "completed",
      active: false,
      startedAt: "2026-11-02T10:00:00Z",
      updatedAt: "2026-11-02T10:01:14Z",
      elapsedMs: 74000,
      requestCount: 14,
      toolCallCount: 1,
      lastToolName: "deeprecall_search",
      tokenCount: 0,
      processMessageIds: [],
    };

    const app = createSSRApp({
      render: () =>
        h(DelegateScheduleTimeline, {
          conversationId: "conv-1",
          initialRuns,
          initialBlockPage,
          statusSnapshot,
        }),
    });
    app.use(i18n);

    const html = await renderToString(app);

    // 1. 顶部信息
    expect(html).toContain("已完成");
    expect(html).toContain(i18n.global.t("chat.delegateStatus.steps", { count: 14 }));
    expect(html).toContain("workbuddy/deepseek-v4.1-flash");

    // 2. 思考与工具
    expect(html).toContain("执行过程");
    expect(html).toContain("追忆");
    expect(html).toContain("思考");

    // 3. 最终答复
    expect(html).toContain("最终答复");
    expect(html).toContain("已为您完成看板要求与规范检索。");
  });

  it("reads this round's run events while it is still running", async () => {
    const initialRuns: ScheduleRun[] = [
      {
        runId: "run-2",
        conversationId: "conv-2",
        status: "running",
        startedAt: "2026-11-02T10:00:00Z",
        updatedAt: "2026-11-02T10:00:10Z",
        elapsedMs: 10000,
        requestCount: 2,
        toolCallCount: 1,
        model: "deepseek-chat",
        events: [
          {
            id: "ev-1",
            runId: "run-2",
            conversationId: "conv-2",
            createdAt: "2026-11-02T10:00:00Z",
            phase: "model_round_end",
            detail: { reasoningPreview: "分析文件结构中" },
            elapsedMs: 100,
            success: true,
          },
          {
            id: "ev-2",
            runId: "run-2",
            conversationId: "conv-2",
            createdAt: "2026-11-02T10:00:01Z",
            phase: "tool_call",
            detail: { toolName: "read_file", argPreview: '{"path":"src/test.ts"}' },
            elapsedMs: 200,
            success: true,
          },
          {
            id: "ev-3",
            runId: "run-2",
            conversationId: "conv-2",
            createdAt: "2026-11-02T10:00:02Z",
            phase: "tool_result",
            detail: { toolName: "read_file", textPreview: "content" },
            elapsedMs: 300,
            success: true,
          },
        ],
      },
    ];

    const initialBlockPage: ArchiveBlockPage = {
      messages: [],
      blocks: [],
      selectedBlockId: 0,
      hasPrevBlock: false,
      hasNextBlock: false,
    };

    const app = createSSRApp({
      render: () =>
        h(DelegateScheduleTimeline, {
          conversationId: "conv-2",
          initialRuns,
          initialBlockPage,
        }),
    });
    app.use(i18n);

    const html = await renderToString(app);

    expect(html).toContain("进行中");
    expect(html).toContain("deepseek-chat");
    expect(html).toContain("执行过程");
    expect(html).toContain("阅读");
    expect(html).toContain("test.ts");
  });

  it("reads the write-back messages once the run is done, not the leftover run events", async () => {
    const initialRuns: ScheduleRun[] = [
      {
        runId: "run-3",
        conversationId: "conv-3",
        delegateId: "delegate-3",
        status: "completed",
        startedAt: "2026-11-02T10:00:00Z",
        updatedAt: "2026-11-02T10:00:30Z",
        elapsedMs: 30000,
        requestCount: 1,
        toolCallCount: 0,
        model: "deepseek-chat",
        events: [
          {
            id: "ev-leftover",
            runId: "run-3",
            conversationId: "conv-3",
            createdAt: "2026-11-02T10:00:00Z",
            phase: "model_round_end",
            detail: { reasoningPreview: "上一个轮次残留的调度事件" },
            elapsedMs: 100,
            success: true,
          },
        ],
      },
    ];

    const initialBlockPage: ArchiveBlockPage = {
      messages: [
        {
          id: "msg-3",
          role: "assistant",
          parts: [{ type: "text", text: "本轮写回的答复。" }],
        },
      ],
      blocks: [],
      selectedBlockId: 0,
      hasPrevBlock: false,
      hasNextBlock: false,
    };

    const app = createSSRApp({
      render: () =>
        h(DelegateScheduleTimeline, {
          conversationId: "conv-3",
          initialRuns,
          initialBlockPage,
        }),
    });
    app.use(i18n);

    const html = await renderToString(app);

    expect(html).toContain("本轮写回的答复。");
    expect(html).not.toContain("上一个轮次残留的调度事件");
  });

  it("跑 200 条事件时只按游标增量投影，不再全量重算", () => {
    const cursor = createDelegateTimelineCursor();
    let totalProcessedEvents = 0;

    // 1. 首次无基线建立基线（含 0 条事件）
    const initQuery = buildDelegateCursorPollQuery(cursor);
    expect(initQuery).toEqual({ afterEventIndex: null, afterMessageId: "" });

    const baseRun: ScheduleRun = {
      runId: "run-200",
      conversationId: "delegate-200",
      status: "running",
      startedAt: "2026-12-04T07:00:00Z",
      updatedAt: "2026-12-04T07:00:00Z",
      elapsedMs: 0,
      requestCount: 1,
      toolCallCount: 0,
      events: [],
    };
    const initRes = applyDelegateCursorUpdate(cursor, {
      runsResult: [baseRun],
      freshMessages: [],
      useProcessMessages: false,
      isRemoteReply: false,
      requestedAfterEventIndex: initQuery.afterEventIndex,
      requestedAfterMessageId: initQuery.afterMessageId,
    });
    expect(cursor.phase).toBe("running_incremental");
    expect(initRes.processedEventCount).toBe(0);

    // 2. 连续推入 200 条增量事件（100 次 tool_call + 100 次 tool_result）
    let latestResult = initRes;
    for (let i = 0; i < 200; i++) {
      const q = buildDelegateCursorPollQuery(cursor);
      expect(q.afterEventIndex).toBe(i);

      const pairIdx = Math.floor(i / 2);
      const isCall = i % 2 === 0;
      const ev = {
        id: `ev-${i}`,
        runId: "run-200",
        conversationId: "delegate-200",
        phase: isCall ? "tool_call" : "tool_result",
        createdAt: "2026-12-04T07:00:01Z",
        elapsedMs: i * 10,
        detail: isCall
          ? { toolName: "read_file", callId: `call-${pairIdx}`, argPreview: `file-${pairIdx}.ts` }
          : { toolName: "read_file", callId: `call-${pairIdx}`, textPreview: `ok-${pairIdx}`, isError: false },
      };

      latestResult = applyDelegateCursorUpdate(cursor, {
        runsResult: [{ ...baseRun, events: [ev] }],
        freshMessages: [],
        useProcessMessages: false,
        isRemoteReply: false,
        requestedAfterEventIndex: q.afterEventIndex,
        requestedAfterMessageId: q.afterMessageId,
      });
      totalProcessedEvents += latestResult.processedEventCount;
    }

    // 累计只处理了 200 条事件（O(1) 单次增量），而非 O(N^2) 的 20100 条
    expect(totalProcessedEvents).toBe(200);
    expect(cursor.lastEventCount).toBe(200);
    expect(latestResult.activityItems.length).toBe(100);
    expect(latestResult.activityItems[0]).toMatchObject({
      kind: "tool",
      name: "read_file",
      status: "done",
      resultText: "ok-0",
    });
    expect(latestResult.activityItems[99]).toMatchObject({
      kind: "tool",
      name: "read_file",
      status: "done",
      resultText: "ok-99",
    });
  });

  it("空委托启动时先建基线，不卡在空面板，且完成态自动换源对齐", async () => {
    const emptyRunningRun: ScheduleRun = {
      runId: "run-empty",
      conversationId: "delegate-empty",
      status: "running",
      startedAt: "2026-12-04T07:00:00Z",
      updatedAt: "2026-12-04T07:00:00Z",
      elapsedMs: 0,
      requestCount: 1,
      toolCallCount: 0,
      model: "gpt-test",
      events: [],
    };

    // 1. SSR 渲染空事件 running run：应显示「进行中」与概要，而非「暂无调度记录与内容」
    const app = createSSRApp({
      render: () =>
        h(DelegateScheduleTimeline, {
          conversationId: "delegate-empty",
          initialRuns: [emptyRunningRun],
        }),
    });
    app.use(i18n);
    const html = await renderToString(app);
    expect(html).toContain("进行中");
    expect(html).not.toContain("暂无调度记录与内容");

    // 2. 状态机：无基线收到 0 条事件也必须建立基线，随后运行转完成时触发换源对齐
    const cursor = createDelegateTimelineCursor();
    const res1 = applyDelegateCursorUpdate(cursor, {
      runsResult: [emptyRunningRun],
      freshMessages: [],
      useProcessMessages: false,
      isRemoteReply: false,
      requestedAfterEventIndex: null,
      requestedAfterMessageId: "",
    });
    expect(res1.runs.length).toBe(1);
    expect(cursor.phase).toBe("running_incremental");

    // 模拟运行期间推进了一条消息游标
    cursor.lastMessageId = "msg-temp-1";

    // 状态转为 completed，触发主动换源对齐
    const completedRun: ScheduleRun = { ...emptyRunningRun, status: "completed", events: [] };
    const res2 = applyDelegateCursorUpdate(cursor, {
      runsResult: [completedRun],
      freshMessages: [],
      useProcessMessages: false,
      isRemoteReply: false,
      requestedAfterEventIndex: 0,
      requestedAfterMessageId: "msg-temp-1",
    });
    expect(res2.needFullMessageRealign).toBe(true);
    expect(cursor.lastMessageId).toBe("");

    // 对齐请求拉回完整完成态消息
    const res3 = applyDelegateCursorUpdate(cursor, {
      runsResult: [completedRun],
      freshMessages: [
        {
          id: "msg-final",
          role: "assistant",
          parts: [{ type: "text", text: "全部完成。" }],
        },
      ],
      useProcessMessages: false,
      isRemoteReply: false,
      requestedAfterEventIndex: null,
      requestedAfterMessageId: "",
    });
    expect(res3.needFullMessageRealign).toBe(false);
    expect(res3.lastAssistantText).toBe("全部完成。");
    expect(cursor.phase).toBe("completed_aligned");
  });
});
