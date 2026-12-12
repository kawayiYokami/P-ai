import { describe, expect, it } from "vitest";
import {
  BrowserHoverGate,
  HOVER_LABEL_HEIGHT,
  HOVER_THROTTLE_MS,
  estimateHoverLabelWidth,
  resolveHoverLabelPosition,
  roundHoverPoint,
} from "./browser-preview-hover";

/**
 * 只锁节奏与摆放的判断本身：真实 DOM 上的框长什么样、跟手不跟手，
 * 仍要真机在捕获模式下移动鼠标看——这类问题单测报不出来。
 */
describe("BrowserHoverGate 节流", () => {
  it("120ms 内多次移动只发第一条，其后只记最新位置", () => {
    const gate = new BrowserHoverGate();
    const first = gate.move({ x: 10, y: 10 }, 0);
    expect(first?.point).toEqual({ x: 10, y: 10 });
    expect(gate.move({ x: 20, y: 10 }, 40)).toBeNull();
    expect(gate.move({ x: 30, y: 10 }, 80)).toBeNull();
    // 第一条回来时节流窗口还没过：结果落地，待发的是最后停下的位置
    const completion = gate.complete(first!.seq, 90);
    expect(completion.accepted).toBe(true);
    expect(completion.next).toBeNull();
    expect(gate.delayUntilFlush(90)).toBe(HOVER_THROTTLE_MS - 90);
    expect(gate.flush(HOVER_THROTTLE_MS - 1)).toBeNull();
    const flushed = gate.flush(HOVER_THROTTLE_MS);
    expect(flushed?.point).toEqual({ x: 30, y: 10 });
  });

  it("指针停住后不再补发：无待发位置时 flush 与 delayUntilFlush 都是空", () => {
    const gate = new BrowserHoverGate();
    const sent = gate.move({ x: 5, y: 5 }, 0)!;
    gate.complete(sent.seq, 10);
    expect(gate.delayUntilFlush(10_000)).toBeNull();
    expect(gate.flush(10_000)).toBeNull();
  });
});

describe("BrowserHoverGate 在途互斥与竞态", () => {
  it("上一条在飞时移动只记最新位置，回来后只补发一发（中间位置不发）", () => {
    const gate = new BrowserHoverGate();
    const first = gate.move({ x: 10, y: 0 }, 0)!;
    expect(gate.move({ x: 20, y: 0 }, 10)).toBeNull();
    expect(gate.move({ x: 30, y: 0 }, 20)).toBeNull();
    const completion = gate.complete(first.seq, HOVER_THROTTLE_MS);
    expect(completion.next?.point).toEqual({ x: 30, y: 0 });
  });

  it("先发的请求后回来被丢弃：已被更新位置取代，结果不落地", () => {
    const gate = new BrowserHoverGate();
    const first = gate.move({ x: 10, y: 0 }, 0)!;
    gate.move({ x: 99, y: 0 }, 10);
    const completion = gate.complete(first.seq, 500);
    expect(completion.accepted).toBe(false);
    expect(completion.next?.point).toEqual({ x: 99, y: 0 });
  });

  it("对不上的序号直接丢：重复 complete 不产生副作用", () => {
    const gate = new BrowserHoverGate();
    const sent = gate.move({ x: 1, y: 1 }, 0)!;
    expect(gate.complete(sent.seq, 10).accepted).toBe(true);
    expect(gate.complete(sent.seq, 20)).toEqual({ accepted: false, next: null });
    expect(gate.complete(9999, 30)).toEqual({ accepted: false, next: null });
  });

  it("reset 后在途结果作废、待发清掉，重新进入同位置可以立刻再查", () => {
    const gate = new BrowserHoverGate();
    const sent = gate.move({ x: 10, y: 10 }, 0)!;
    gate.move({ x: 20, y: 10 }, 10);
    gate.reset();
    expect(gate.complete(sent.seq, 200)).toEqual({ accepted: false, next: null });
    expect(gate.flush(300)).toBeNull();
    const again = gate.move({ x: 10, y: 10 }, 400);
    expect(again?.point).toEqual({ x: 10, y: 10 });
  });
});

describe("BrowserHoverGate 位置去重", () => {
  it("取整后与已发位置相同不重复发（帧坐标小数抖动）", () => {
    const gate = new BrowserHoverGate();
    const sent = gate.move({ x: 100.2, y: 50.6 }, 0)!;
    expect(sent.point).toEqual({ x: 100, y: 51 });
    gate.complete(sent.seq, 10);
    expect(gate.move({ x: 100.4, y: 51.4 }, 500)).toBeNull();
    expect(gate.flush(600)).toBeNull();
  });

  it("待发位置与后续移动相同也不重复记", () => {
    const gate = new BrowserHoverGate();
    const sent = gate.move({ x: 0, y: 0 }, 0)!;
    expect(gate.move({ x: 40.2, y: 0 }, 10)).toBeNull();
    expect(gate.move({ x: 40.3, y: 0.2 }, 20)).toBeNull();
    const completion = gate.complete(sent.seq, HOVER_THROTTLE_MS);
    expect(completion.next?.point).toEqual({ x: 40, y: 0 });
  });
});

describe("BrowserHoverGate 模式门控", () => {
  it("非捕获模式（enabled=false）不发也不记待发", () => {
    const gate = new BrowserHoverGate();
    expect(gate.move({ x: 10, y: 10 }, 0, false)).toBeNull();
    expect(gate.flush(1_000)).toBeNull();
    expect(gate.delayUntilFlush(1_000)).toBeNull();
  });

  it("切走模式后已记的待发位置被清掉，不会串到下一次启用", () => {
    const gate = new BrowserHoverGate();
    const sent = gate.move({ x: 10, y: 10 }, 0)!;
    gate.move({ x: 20, y: 10 }, 10);
    expect(gate.move({ x: 30, y: 10 }, 20, false)).toBeNull();
    const completion = gate.complete(sent.seq, 500);
    expect(completion.accepted).toBe(true);
    expect(completion.next).toBeNull();
  });
});

describe("resolveHoverLabelPosition 标签摆放", () => {
  const label = { width: 60, height: HOVER_LABEL_HEIGHT };
  const container = { width: 400, height: 300 };

  it("默认贴在框顶上方左对齐", () => {
    const pos = resolveHoverLabelPosition({ left: 50, top: 80, width: 100, height: 40 }, label, container);
    expect(pos).toEqual({ left: 50, top: 80 - HOVER_LABEL_HEIGHT, placement: "above" });
  });

  it("靠右时翻进框内并与框右沿对齐，不溢出画布", () => {
    const pos = resolveHoverLabelPosition({ left: 360, top: 80, width: 36, height: 40 }, label, container);
    expect(pos.placement).toBe("inside");
    expect(pos.left + label.width).toBeLessThanOrEqual(container.width);
    // 标签右沿与框右沿对齐（396）
    expect(pos.left + label.width).toBe(396);
    expect(pos.top).toBe(80);
  });

  it("框顶挨着上沿时翻进框内，不溢出顶部", () => {
    const pos = resolveHoverLabelPosition({ left: 50, top: 4, width: 100, height: 40 }, label, container);
    expect(pos.placement).toBe("inside");
    expect(pos.top).toBe(4);
    expect(pos.left).toBe(50);
  });

  it("标签比画布还宽时左沿钳回 0", () => {
    const pos = resolveHoverLabelPosition(
      { left: 300, top: 80, width: 80, height: 40 },
      { width: 500, height: HOVER_LABEL_HEIGHT },
      container,
    );
    expect(pos.left).toBe(0);
  });

  it("估算宽度随文字变长而变大，全角字符比半角宽", () => {
    expect(estimateHoverLabelWidth("div.card")).toBeGreaterThan(12);
    expect(estimateHoverLabelWidth("按钮")).toBeGreaterThan(estimateHoverLabelWidth("ab"));
    expect(estimateHoverLabelWidth("")).toBe(12);
  });
});

describe("roundHoverPoint", () => {
  it("四舍五入到帧像素整数", () => {
    expect(roundHoverPoint({ x: 10.4, y: 10.6 })).toEqual({ x: 10, y: 11 });
  });
});
