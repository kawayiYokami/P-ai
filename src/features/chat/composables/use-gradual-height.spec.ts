// @vitest-environment happy-dom
import { describe, expect, it, vi } from "vitest";
import { createGradualHeight, observeGradualContent } from "./use-gradual-height";
import CHAT_MESSAGE_ITEM_SOURCE from "../components/ChatMessageItem.vue?raw";
import ACTIVITY_TIMELINE_SOURCE from "../components/ActivityTimeline.vue?raw";

function mockElementBox(el: HTMLElement, rectHeight: number, scrollHeight: number): void {
  Object.defineProperty(el, "scrollHeight", {
    configurable: true,
    get: () => scrollHeight,
  });
  el.getBoundingClientRect = () =>
    ({
      top: 100,
      bottom: 100 + rectHeight,
      height: rectHeight,
    }) as DOMRect;
}

describe("use-gradual-height", () => {
  it("流式高度追平后 step 返回 false 停止续帧，有差额时才返回 true", () => {
    const el = document.createElement("div");
    let currentScroll = 100;
    Object.defineProperty(el, "scrollHeight", {
      configurable: true,
      get: () => currentScroll,
    });
    el.getBoundingClientRect = () =>
      ({
        top: 50,
        bottom: 150,
        height: 100,
      }) as DOMRect;

    const follow = createGradualHeight();
    // 初始高度已一致，不应继续空转下一帧
    expect(follow.step(el, true)).toBe(false);
    expect(follow.pinned).toBe(true);

    // 新内容撑高后，开始渐进追赶并返回 true
    currentScroll = 180;
    expect(follow.step(el, true)).toBe(true);

    // 追平后再次返回 false，停止 rAF
    let guard = 0;
    while (follow.step(el, true) && guard < 100) guard += 1;
    expect(guard).toBeGreaterThan(0);
    expect(guard).toBeLessThan(100);
    expect(follow.step(el, true)).toBe(false);

    // 流式结束时释放内联 maxHeight
    expect(follow.step(el, false)).toBe(false);
    expect(follow.pinned).toBe(false);
    expect(el.style.maxHeight).toBe("");
  });

  it("observeGradualContent 仅在子节点/文本变化时唤醒，不因 pin 修改 style 而自我触发", async () => {
    const el = document.createElement("div");
    mockElementBox(el, 100, 100);
    document.body.appendChild(el);

    const onChange = vi.fn();
    const stop = observeGradualContent(el, onChange);

    // pin() 写 style.maxHeight / style.contain 不应触发回调
    const follow = createGradualHeight();
    follow.step(el, true);
    await Promise.resolve();
    expect(onChange).toHaveBeenCalledTimes(0);

    // 真实文本/节点写入时应唤醒
    const span = document.createElement("span");
    span.textContent = "新内容";
    el.appendChild(span);
    await Promise.resolve();
    expect(onChange).toHaveBeenCalledTimes(1);

    stop();
    el.remove();
  });

  it("守卫：ChatMessageItem 与 ActivityTimeline 禁止在静止流式等待期无条件续帧 rAF", () => {
    expect(CHAT_MESSAGE_ITEM_SOURCE).not.toContain("if (live || chasing)");
    expect(CHAT_MESSAGE_ITEM_SOURCE).toContain("if (chasing) scheduleBubbleFollow()");
    expect(ACTIVITY_TIMELINE_SOURCE).not.toContain("if (again || props.followHeight === true)");
    expect(ACTIVITY_TIMELINE_SOURCE).toContain("if (again) scheduleSyncFade()");
  });
});
