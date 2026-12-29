import { effectScope, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invokeTauriMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: invokeTauriMock,
  onTransportNotification: () => () => {},
}));

import {
  buildRecalledAttachmentNotices,
  buildRecalledClipboardImages,
  CHAT_QUEUE_OUT_OF_SYNC_EVENT,
  isUserVisibleQueueEvent,
  normalizeChatQueueRecallResult,
  splitRecalledImageAttachments,
  useChatQueue,
} from "./use-chat-queue";

const QUEUED_EVENT = {
  id: "event-1",
  source: "user",
  queueMode: "normal",
  createdAt: "2026-09-08T00:00:00+08:00",
  messagePreview: "hello",
  messageText: "hello",
  conversationId: "conversation-a",
} as const;

function stubWindow() {
  const dispatched: Event[] = [];
  vi.stubGlobal("window", {
    dispatchEvent: (event: Event) => {
      dispatched.push(event);
      return true;
    },
  });
  return dispatched;
}

function snapshotCalls() {
  return invokeTauriMock.mock.calls.filter(([method]) => method === "chat.queueSnapshot");
}

function outOfSyncEvents(dispatched: Event[]) {
  return dispatched.filter((event) => event.type === CHAT_QUEUE_OUT_OF_SYNC_EVENT);
}

describe("useChatQueue 失配准确反馈", () => {
  beforeEach(() => {
    invokeTauriMock.mockReset();
    stubWindow();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("撤回命中只刷队列不广播失配", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueRecall") return { removed: true, messageText: "hello", notInQueue: false };
      if (method === "chat.queueSnapshot") return [];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.recallQueueEvent("event-1");
    await nextTick();

    expect(result.removed).toBe(true);
    expect(result.notInQueue).toBe(false);
    expect(snapshotCalls().length).toBeGreaterThan(snapshotBefore);
    expect(outOfSyncEvents(dispatched)).toHaveLength(0);
    queue.stopPolling();
    scope.stop();
  });

  it("撤回拿到准确不在队列时刷队列并广播失配", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueRecall") return { removed: false, messageText: "", notInQueue: true };
      if (method === "chat.queueSnapshot") return [QUEUED_EVENT];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    await nextTick();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.recallQueueEvent("event-1");
    await nextTick();

    expect(result.removed).toBe(false);
    expect(result.notInQueue).toBe(true);
    expect(snapshotCalls().length).toBeGreaterThan(snapshotBefore);
    const syncs = outOfSyncEvents(dispatched);
    expect(syncs).toHaveLength(1);
    expect((syncs[0] as CustomEvent).detail).toEqual({
      eventId: "event-1",
      conversationId: "conversation-a",
      reason: "not_in_queue",
    });
    queue.stopPolling();
    scope.stop();
  });

  it("撤回失败无准确码时不刷队列不广播", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueRecall") return { removed: false, messageText: "" };
      if (method === "chat.queueSnapshot") return [QUEUED_EVENT];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    await nextTick();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.recallQueueEvent("event-1");
    await nextTick();

    expect(result.removed).toBe(false);
    expect(result.notInQueue).toBe(false);
    expect(snapshotCalls().length).toBe(snapshotBefore);
    expect(outOfSyncEvents(dispatched)).toHaveLength(0);
    queue.stopPolling();
    scope.stop();
  });

  it("切引导命中只刷队列不广播失配", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueMarkGuided") return { updated: true, notInQueue: false };
      if (method === "chat.queueSnapshot") return [];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.markGuided("event-1");
    await nextTick();

    expect(result.updated).toBe(true);
    expect(result.notInQueue).toBe(false);
    expect(snapshotCalls().length).toBeGreaterThan(snapshotBefore);
    expect(outOfSyncEvents(dispatched)).toHaveLength(0);
    queue.stopPolling();
    scope.stop();
  });

  it("切引导拿到准确不在队列时刷队列并广播失配", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueMarkGuided") return { updated: false, notInQueue: true };
      if (method === "chat.queueSnapshot") return [QUEUED_EVENT];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    await nextTick();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.markGuided("event-1");
    await nextTick();

    expect(result.updated).toBe(false);
    expect(result.notInQueue).toBe(true);
    expect(snapshotCalls().length).toBeGreaterThan(snapshotBefore);
    const syncs = outOfSyncEvents(dispatched);
    expect(syncs).toHaveLength(1);
    expect((syncs[0] as CustomEvent).detail).toEqual({
      eventId: "event-1",
      conversationId: "conversation-a",
      reason: "not_in_queue",
    });
    queue.stopPolling();
    scope.stop();
  });

  it("挂起命中只刷队列不广播失配，且把 held 带给后端", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueSetHeld") return { updated: true, notInQueue: false };
      if (method === "chat.queueSnapshot") return [];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.setHeld("event-1", true);
    await nextTick();

    expect(result.updated).toBe(true);
    expect(result.notInQueue).toBe(false);
    expect(snapshotCalls().length).toBeGreaterThan(snapshotBefore);
    expect(outOfSyncEvents(dispatched)).toHaveLength(0);
    const setHeldCalls = invokeTauriMock.mock.calls.filter(([method]) => method === "chat.queueSetHeld");
    expect(setHeldCalls).toHaveLength(1);
    expect(setHeldCalls[0][1]).toEqual({ eventId: "event-1", held: true });
    queue.stopPolling();
    scope.stop();
  });

  it("解除挂起拿到准确不在队列时刷队列并广播失配", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueSetHeld") return { updated: false, notInQueue: true };
      if (method === "chat.queueSnapshot") return [QUEUED_EVENT];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    await nextTick();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.setHeld("event-1", false);
    await nextTick();

    expect(result.updated).toBe(false);
    expect(result.notInQueue).toBe(true);
    expect(snapshotCalls().length).toBeGreaterThan(snapshotBefore);
    const syncs = outOfSyncEvents(dispatched);
    expect(syncs).toHaveLength(1);
    expect((syncs[0] as CustomEvent).detail).toEqual({
      eventId: "event-1",
      conversationId: "conversation-a",
      reason: "not_in_queue",
    });
    queue.stopPolling();
    scope.stop();
  });

  it("挂起失败无准确码时不刷队列不广播（后端未落地时前端保持静默）", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueSetHeld") return { updated: false, notInQueue: false };
      if (method === "chat.queueSnapshot") return [QUEUED_EVENT];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    await nextTick();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.setHeld("event-1", true);
    await nextTick();

    expect(result.updated).toBe(false);
    expect(result.notInQueue).toBe(false);
    expect(snapshotCalls().length).toBe(snapshotBefore);
    expect(outOfSyncEvents(dispatched)).toHaveLength(0);
    queue.stopPolling();
    scope.stop();
  });

  it("后端 Err 真拒绝不再静默：原文进结果与 heldActionError", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueSetHeld") throw new Error("只有用户消息可以挂起");
      if (method === "chat.queueSnapshot") return [QUEUED_EVENT];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    await nextTick();

    const result = await queue.setHeld("event-1", true);
    await nextTick();

    // 不再是静默的 {updated:false}：拒绝原文必须带出来，且存进给队列上方错误条读的状态
    expect(result).toEqual({ updated: false, notInQueue: false, error: "只有用户消息可以挂起" });
    expect(queue.heldActionError.value).toBe("只有用户消息可以挂起");
    expect(outOfSyncEvents(dispatched)).toHaveLength(0);
    queue.stopPolling();
    scope.stop();
  });

  it("命令未实现（旧后端）继续静默：不带 error、不亮错误条", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueSetHeld") throw new Error("Command set_chat_queue_event_held not found");
      if (method === "chat.queueSnapshot") return [QUEUED_EVENT];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    await nextTick();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.setHeld("event-1", true);
    await nextTick();

    expect(result).toEqual({ updated: false, notInQueue: false });
    expect(result.error).toBeUndefined();
    expect(queue.heldActionError.value).toBe("");
    expect(snapshotCalls().length).toBe(snapshotBefore);
    queue.stopPolling();
    scope.stop();
  });

  it("调序命中把 eventId/beforeEventId 带给后端并重拉快照", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueMove") return { updated: true, notInQueue: false };
      if (method === "chat.queueSnapshot") return [];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.moveQueueEvent("event-1", "event-2");
    await nextTick();

    expect(result).toEqual({ updated: true, notInQueue: false });
    expect(snapshotCalls().length).toBeGreaterThan(snapshotBefore);
    expect(outOfSyncEvents(dispatched)).toHaveLength(0);
    const moveCalls = invokeTauriMock.mock.calls.filter(([method]) => method === "chat.queueMove");
    expect(moveCalls).toHaveLength(1);
    expect(moveCalls[0][1]).toEqual({ eventId: "event-1", beforeEventId: "event-2" });
    queue.stopPolling();
    scope.stop();
  });

  it("调序移到段尾：beforeEventId 传 null 原样下发给后端", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueMove") return { updated: true, notInQueue: false };
      if (method === "chat.queueSnapshot") return [];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();

    await queue.moveQueueEvent("event-1", null);
    await nextTick();

    const moveCalls = invokeTauriMock.mock.calls.filter(([method]) => method === "chat.queueMove");
    expect(moveCalls[0][1]).toEqual({ eventId: "event-1", beforeEventId: null });
    queue.stopPolling();
    scope.stop();
  });

  it("调序拿到准确不在队列时刷队列并广播失配，不抛错", async () => {
    invokeTauriMock.mockImplementation(async (method: string) => {
      if (method === "chat.queueMove") return { updated: false, notInQueue: true };
      if (method === "chat.queueSnapshot") return [QUEUED_EVENT];
      if (method === "chat.sessionStateSnapshot") return "idle";
      return null;
    });
    const dispatched = stubWindow();
    const scope = effectScope();
    const queue = scope.run(() => useChatQueue({ enabled: true }))!;
    await queue.startPolling();
    await nextTick();
    const snapshotBefore = snapshotCalls().length;

    const result = await queue.moveQueueEvent("event-1", null);
    await nextTick();

    expect(result).toEqual({ updated: false, notInQueue: true });
    expect(snapshotCalls().length).toBeGreaterThan(snapshotBefore);
    const syncs = outOfSyncEvents(dispatched);
    expect(syncs).toHaveLength(1);
    expect((syncs[0] as CustomEvent).detail).toEqual({
      eventId: "event-1",
      conversationId: "conversation-a",
      reason: "not_in_queue",
    });
    queue.stopPolling();
    scope.stop();
  });
});

describe("队列撤回附带图片与附件", () => {
  it("归一化原样带出 images/attachments，缺省字段回退为空数组", () => {
    const images = [{ mime: "image/png", bytesBase64: "AQID", name: "queued.png" }];
    const attachments = [{
      path: "C:/tmp/report.pdf",
      mime: "application/pdf",
      name: "report.pdf",
    }];
    const normalized = normalizeChatQueueRecallResult({
      removed: true,
      messageText: "hello",
      images,
      attachments,
    });

    expect(normalized).toEqual({
      removed: true,
      messageText: "hello",
      notInQueue: false,
      images,
      attachments,
    });
    expect(normalized.images).toBe(images);
    expect(normalized.attachments).toBe(attachments);
    expect(normalizeChatQueueRecallResult({ removed: false, messageText: "" })).toEqual({
      removed: false,
      messageText: "",
      notInQueue: false,
      images: [],
      attachments: [],
    });
  });

  it("图片回填为预览数据地址并保留可选 name，不携带 browserSourceKey", () => {
    const result = buildRecalledClipboardImages([
      { mime: "image/png", bytesBase64: "AQID", name: "queued.png" },
      { mime: "image/webp", bytesBase64: "BAUG" },
    ]);

    expect(result).toEqual([
      {
        mime: "image/png",
        bytesBase64: "AQID",
        previewDataUrl: "data:image/png;base64,AQID",
        name: "queued.png",
      },
      {
        mime: "image/webp",
        bytesBase64: "BAUG",
        previewDataUrl: "data:image/webp;base64,BAUG",
      },
    ]);
    expect("browserSourceKey" in result[0]).toBe(false);
  });

  it("图片附件按图片回填成可预览图片并保留原路径", async () => {
    const result = await splitRecalledImageAttachments(
      [
        { path: "C:/tmp/shot.png", mime: "image/png", name: "shot.png" },
        { path: "C:/tmp/report.pdf", mime: "application/pdf", name: "report.pdf" },
      ],
      async () => "data:image/png;base64,AQID",
    );

    expect(result.images).toEqual([
      {
        mime: "image/png",
        bytesBase64: "AQID",
        previewDataUrl: "data:image/png;base64,AQID",
        name: "shot.png",
        savedPath: "C:/tmp/shot.png",
      },
    ]);
    expect(result.attachments).toEqual([
      { path: "C:/tmp/report.pdf", mime: "application/pdf", name: "report.pdf" },
    ]);
  });

  it("图片读不回来时退回附件磁贴，不丢附件", async () => {
    const result = await splitRecalledImageAttachments(
      [{ path: "C:/tmp/missing.png", mime: "image/png", name: "missing.png" }],
      async () => "",
    );

    expect(result.images).toEqual([]);
    expect(result.attachments).toHaveLength(1);
    expect(result.attachments[0]?.path).toBe("C:/tmp/missing.png");
  });

  it("读取抛错同样退回附件磁贴", async () => {
    const result = await splitRecalledImageAttachments(
      [{ path: "C:/tmp/broken.jpg", mime: "", name: "" }],
      async () => {
        throw new Error("read failed");
      },
    );

    expect(result.images).toEqual([]);
    expect(result.attachments).toHaveLength(1);
  });

  it("附件回填为队列磁贴，名称空时回退 path", () => {
    const result = buildRecalledAttachmentNotices([
      { path: "C:/tmp/report.pdf", mime: "application/pdf", name: "report.pdf" },
      { path: "C:/tmp/raw.bin", mime: "application/octet-stream", name: "" },
    ], 1700000000000);

    expect(result).toEqual([
      {
        id: "recall-1700000000000-0",
        fileName: "report.pdf",
        path: "C:/tmp/report.pdf",
        mime: "application/pdf",
      },
      {
        id: "recall-1700000000000-1",
        fileName: "C:/tmp/raw.bin",
        path: "C:/tmp/raw.bin",
        mime: "application/octet-stream",
      },
    ]);
  });
});

describe("队列面板只列用户自己的消息", () => {
  const base = {
    id: "evt-1",
    queueMode: "guided",
    createdAt: "2026-12-19T07:00:00+08:00",
    messagePreview: "计划文件已读完",
    conversationId: "conv-a",
  } as const;

  it("用户的排队消息照常显示", () => {
    expect(isUserVisibleQueueEvent({ ...base, source: "user" }, "conv-a")).toBe(true);
  });

  it("系统消息与队伍内部传信不进队列", () => {
    expect(isUserVisibleQueueEvent({ ...base, source: "system" }, "conv-a")).toBe(false);
    expect(isUserVisibleQueueEvent({ ...base, source: "team" }, "conv-a")).toBe(false);
  });

  it("只留当前会话的事件", () => {
    expect(
      isUserVisibleQueueEvent({ ...base, source: "user", conversationId: "conv-b" }, "conv-a"),
    ).toBe(false);
    expect(isUserVisibleQueueEvent({ ...base, source: "user" }, "")).toBe(false);
  });
});
