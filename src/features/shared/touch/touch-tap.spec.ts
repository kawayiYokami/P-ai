// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, withDirectives } from "vue";
import {
  TOUCH_TAP_CLICK_SUPPRESS_MS,
  TOUCH_TAP_MAX_DURATION_MS,
  TOUCH_TAP_MAX_MOVE_PX,
  beginTouchTapGesture,
  isTouchTapGesture,
  updateTouchTapGesture,
  vTouchTap,
} from "./touch-tap";

type Point = { identifier?: number; clientX: number; clientY: number };

function dispatchTouch(
  target: EventTarget,
  type: "touchstart" | "touchmove" | "touchend" | "touchcancel",
  touches: Point[],
  changedTouches: Point[] = touches,
) {
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperty(event, "touches", { value: touches });
  Object.defineProperty(event, "changedTouches", { value: changedTouches });
  target.dispatchEvent(event);
  return event;
}

function touchTap(target: Element, point: Point = { identifier: 1, clientX: 100, clientY: 100 }) {
  dispatchTouch(target, "touchstart", [point], [point]);
  return dispatchTouch(target, "touchend", [], [point]);
}

function mountDirectiveTree(render: () => ReturnType<typeof h>) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp({ render });
  app.mount(container);
  return {
    container,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = "";
});

describe("touch-tap 手势判定", () => {
  it("移动超过容差取消点按", () => {
    const target = document.createElement("button");
    const gesture = beginTouchTapGesture({ clientX: 10, clientY: 10 }, target, 0);
    expect(updateTouchTapGesture(gesture, { clientX: 10 + TOUCH_TAP_MAX_MOVE_PX, clientY: 10 })).toBe(true);
    expect(updateTouchTapGesture(gesture, { clientX: 10 + TOUCH_TAP_MAX_MOVE_PX + 1, clientY: 10 })).toBe(false);
    expect(isTouchTapGesture(gesture, { clientX: 10, clientY: 10 }, 100)).toBe(false);
  });

  it("按住超时取消点按，落点漂移也按终点复核", () => {
    const target = document.createElement("button");
    const gesture = beginTouchTapGesture({ clientX: 0, clientY: 0 }, target, 0);
    expect(isTouchTapGesture(gesture, { clientX: 0, clientY: 0 }, TOUCH_TAP_MAX_DURATION_MS)).toBe(true);
    expect(isTouchTapGesture(gesture, { clientX: 0, clientY: 0 }, TOUCH_TAP_MAX_DURATION_MS + 1)).toBe(false);
    expect(isTouchTapGesture(gesture, { clientX: TOUCH_TAP_MAX_MOVE_PX + 5, clientY: 0 }, 10)).toBe(false);
  });
});

describe("v-touch-tap", () => {
  it("触摸按钮在 touchend 直接触发一次动作，不依赖浏览器 click，且会吞掉补发的 click", async () => {
    const clicked = vi.fn();
    const mounted = mountDirectiveTree(() =>
      withDirectives(h("div", [
        h("button", { type: "button", onClick: clicked }, "发送"),
      ]), [[vTouchTap]]),
    );
    await nextTick();
    const button = mounted.container.querySelector<HTMLButtonElement>("button")!;

    const endEvent = touchTap(button);

    expect(endEvent.defaultPrevented, "有效点按的 touchend 必须阻止默认行为，避免抢焦点").toBe(true);
    expect(clicked).toHaveBeenCalledTimes(1);

    // 模拟浏览器在 touchend 之后仍补发一次 click：不能再触发第二次
    button.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    expect(clicked).toHaveBeenCalledTimes(1);

    mounted.unmount();
  });

  it("拖动超过容差与长按都不触发动作", async () => {
    const clicked = vi.fn();
    const mounted = mountDirectiveTree(() =>
      withDirectives(h("div", [
        h("button", { type: "button", onClick: clicked }, "发送"),
      ]), [[vTouchTap]]),
    );
    await nextTick();
    const button = mounted.container.querySelector<HTMLButtonElement>("button")!;

    const start = { identifier: 7, clientX: 20, clientY: 20 };
    dispatchTouch(button, "touchstart", [start], [start]);
    const moved = { identifier: 7, clientX: 20, clientY: 80 };
    dispatchTouch(button, "touchmove", [moved], [moved]);
    const endEvent = dispatchTouch(button, "touchend", [], [moved]);
    expect(clicked).not.toHaveBeenCalled();
    expect(endEvent.defaultPrevented).toBe(false);

    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00Z"));
    const press = { identifier: 8, clientX: 30, clientY: 30 };
    dispatchTouch(button, "touchstart", [press], [press]);
    vi.advanceTimersByTime(TOUCH_TAP_MAX_DURATION_MS + 50);
    dispatchTouch(button, "touchend", [], [press]);
    expect(clicked).not.toHaveBeenCalled();

    mounted.unmount();
  });

  it("桌面鼠标 click 行为保持不变", async () => {
    const clicked = vi.fn();
    const mounted = mountDirectiveTree(() =>
      withDirectives(h("div", [
        h("button", { type: "button", onClick: clicked }, "发送"),
      ]), [[vTouchTap]]),
    );
    await nextTick();
    const button = mounted.container.querySelector<HTMLButtonElement>("button")!;

    button.click();
    expect(clicked).toHaveBeenCalledTimes(1);

    mounted.unmount();
  });

  it("嵌套容器只触发一次，避免外层与面板层重复激活", async () => {
    const clicked = vi.fn();
    const mounted = mountDirectiveTree(() =>
      withDirectives(h("div", [
        withDirectives(h("div", { class: "panel" }, [
          h("button", { type: "button", onClick: clicked }, "菜单项"),
        ]), [[vTouchTap]]),
      ]), [[vTouchTap]]),
    );
    await nextTick();
    const button = mounted.container.querySelector<HTMLButtonElement>("button")!;

    touchTap(button);
    expect(clicked).toHaveBeenCalledTimes(1);

    mounted.unmount();
  });

  it("禁用的按钮不会因为触摸而被激活", async () => {
    const clicked = vi.fn();
    const mounted = mountDirectiveTree(() =>
      withDirectives(h("div", [
        h("button", { type: "button", disabled: true, onClick: clicked }, "停止"),
      ]), [[vTouchTap]]),
    );
    await nextTick();
    const button = mounted.container.querySelector<HTMLButtonElement>("button")!;

    touchTap(button);
    expect(clicked).not.toHaveBeenCalled();

    mounted.unmount();
  });

  it("抑制窗口只覆盖刚被触摸激活的那个按钮", async () => {
    const clicked = vi.fn();
    const mounted = mountDirectiveTree(() =>
      withDirectives(h("div", [
        h("button", { id: "a", type: "button", onClick: clicked }, "A"),
        h("button", { id: "b", type: "button", onClick: clicked }, "B"),
      ]), [[vTouchTap]]),
    );
    await nextTick();
    const a = mounted.container.querySelector<HTMLButtonElement>("#a")!;
    const b = mounted.container.querySelector<HTMLButtonElement>("#b")!;

    touchTap(a);
    expect(clicked).toHaveBeenCalledTimes(1);
    b.click();
    expect(clicked).toHaveBeenCalledTimes(2);

    expect(TOUCH_TAP_CLICK_SUPPRESS_MS).toBeGreaterThan(0);
    mounted.unmount();
  });
});
