import { beforeEach, describe, expect, it } from "vitest";
import { applyTimerActivePush, timerActiveEntries } from "./use-timer-active-cache";

function timerRecord(id: string, overrides: Record<string, unknown> = {}) {
  return {
    id,
    message: `消息-${id}`,
    conversationId: "conv-1",
    dispatchMode: "direct",
    enabled: true,
    runAt: "2026-12-04T10:00:00+08:00",
    cron: null,
    endAt: null,
    lastTriggeredAt: null,
    nextRunAt: "2026-12-04T10:00:00+08:00",
    createdAt: "2026-12-01T10:00:00+08:00",
    ...overrides,
  };
}

describe("applyTimerActivePush", () => {
  beforeEach(() => {
    applyTimerActivePush([]);
  });

  it("没有数组时保留旧缓存", () => {
    applyTimerActivePush([timerRecord("1")]);
    applyTimerActivePush(undefined);
    applyTimerActivePush(null);
    applyTimerActivePush({ activeTimers: [timerRecord("2")] });
    expect(timerActiveEntries.value.map((timer) => timer.id)).toEqual(["1"]);
  });

  it("空数组清空缓存", () => {
    applyTimerActivePush([timerRecord("1")]);
    applyTimerActivePush([]);
    expect(timerActiveEntries.value).toHaveLength(0);
  });

  it("停用项一律不进缓存", () => {
    applyTimerActivePush([timerRecord("1"), timerRecord("2", { enabled: false })]);
    expect(timerActiveEntries.value.map((timer) => timer.id)).toEqual(["1"]);
  });

  it("缺 id 或不是对象的条目丢弃，其余照常写入", () => {
    applyTimerActivePush([{ message: "没有 id" }, 7, null, timerRecord("3")]);
    expect(timerActiveEntries.value.map((timer) => timer.id)).toEqual(["3"]);
  });

  it("保留预览原样，不做截断", () => {
    const message = "很长的定时器文案".repeat(20);
    applyTimerActivePush([timerRecord("4", { message, messagePreview: message })]);
    expect(timerActiveEntries.value[0]?.messagePreview).toBe(message);
  });

  it("全局定时器保留空会话", () => {
    applyTimerActivePush([timerRecord("5", { conversationId: null })]);
    expect(timerActiveEntries.value[0]?.conversationId).toBeNull();
  });
});
