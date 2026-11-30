import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  createStatusLabelQueue,
  statusLabelHoldMs,
  statusLabelQueueHoldMs,
  STATUS_LABEL_FINISH_MS,
  type StatusLabelEntry,
} from "./status-label-queue";

/** 建一个队列，把每次回调的显示值按顺序记下来，便于断言「播了哪些、各播一次」 */
function setup() {
  const changes: Array<StatusLabelEntry | null> = [];
  const queue = createStatusLabelQueue({
    onChange: (entry) => {
      changes.push(entry ? { ...entry } : null);
    },
  });
  return {
    queue,
    changes,
    /** 当前屏幕上那一句（状态条取文案，过程条取 "process"） */
    displayed: () => {
      const entry = queue.snapshot().displayed;
      return entry ? (entry.kind === "process" ? "process" : entry.text) : null;
    },
  };
}

describe("statusLabelHoldMs", () => {
  it("中文按 12 字/秒 ×1.3，英文按 5 词/秒 ×1.3，且不短于 300/1.3ms", () => {
    // 13 个汉字 / (12 * 1.3) = 0.833s
    expect(statusLabelHoldMs("一二三四五六七八九十一二三")).toBeCloseTo(1000 * 13 / 15.6, 0);
    // 13 个英文词 / (5 * 1.3) = 2s
    expect(statusLabelHoldMs("a b c d e f g h i j k l m")).toBeCloseTo(1000 * 13 / 6.5, 0);
    // 极短文案走最短停留
    expect(statusLabelHoldMs("嗯")).toBeCloseTo(300 / 1.3, 0);
  });
});

describe("更新条队列", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("连续入队两条：按顺序各播一次，不并发", () => {
    const { queue, changes, displayed } = setup();

    queue.pushStatus("思考中");
    queue.pushStatus("执行（看压缩摘要卡）");
    // 第一条立刻上屏，第二条排队等着
    expect(displayed()).toBe("思考中");
    expect(queue.snapshot().queued).toHaveLength(1);
    expect(changes.map((entry) => (entry?.kind === "status" ? entry.text : entry))).toEqual(["思考中"]);

    // 第一条播完才轮到第二条
    vi.advanceTimersByTime(statusLabelQueueHoldMs("思考中"));
    expect(displayed()).toBe("执行（看压缩摘要卡）");
    expect(changes.map((entry) => (entry?.kind === "status" ? entry.text : entry))).toEqual([
      "思考中",
      "执行（看压缩摘要卡）",
    ]);

    // 第二条播完，队列空，保持最后一条不动（不主动清空）
    vi.advanceTimersByTime(statusLabelQueueHoldMs("执行（看压缩摘要卡）"));
    expect(displayed()).toBe("执行（看压缩摘要卡）");
    expect(queue.snapshot().queued).toHaveLength(0);
  });

  it("一轮结束：清空队列，300ms 后定格过程条", () => {
    const { queue, displayed } = setup();

    queue.pushStatus("思考中");
    queue.pushStatus("执行（看压缩摘要卡）");
    queue.settle();
    expect(displayed()).toBe("思考中");
    expect(queue.snapshot().queued).toHaveLength(0);

    vi.advanceTimersByTime(STATUS_LABEL_FINISH_MS);
    expect(displayed()).toBe("process");
  });

  it("历史消息：立刻定格过程条，不留状态条", () => {
    const { queue, displayed } = setup();

    queue.settle(true);
    expect(displayed()).toBe("process");
  });

  it("同一句紧挨着重复入队不重复排；中间隔了别的仍会重播", () => {
    const { queue, changes } = setup();

    queue.pushStatus("思考中");
    queue.pushStatus("思考中");
    expect(changes).toHaveLength(1);

    queue.pushStatus("执行");
    queue.pushStatus("思考中");
    expect(queue.snapshot().queued.map((entry) => (entry.kind === "status" ? entry.text : "process"))).toEqual([
      "执行",
      "思考中",
    ]);
  });

  it("卸载后定时器不再往组件写状态", () => {
    const { queue, changes, displayed } = setup();

    queue.pushStatus("思考中");
    queue.dispose();
    vi.advanceTimersByTime(statusLabelQueueHoldMs("思考中"));
    expect(displayed()).toBe("思考中");
    expect(changes).toHaveLength(1);
  });
});
