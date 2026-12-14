// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { installImeEnterGuard } from "./ime-enter-guard";
import { IME_CONFIRM_ENTER_WINDOW_MS } from "./ime-enter";

let teardown: (() => void) | null = null;
let host: HTMLDivElement;
let textarea: HTMLTextAreaElement;
let bubbled: number;

function fireComposition(type: "compositionstart" | "compositionend") {
  textarea.dispatchEvent(new Event(type, { bubbles: true }));
}

function pressEnter(init: KeyboardEventInit = {}): boolean {
  return textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, ...init }));
}

beforeEach(() => {
  host = document.createElement("div");
  textarea = document.createElement("textarea");
  host.appendChild(textarea);
  document.body.appendChild(host);
  bubbled = 0;
  // Vue 的 @keydown 绑在目标元素上；这里用父容器冒泡代表应用层监听。
  host.addEventListener("keydown", () => {
    bubbled += 1;
  });
  teardown = installImeEnterGuard();
  textarea.focus();
});

afterEach(() => {
  teardown?.();
  teardown = null;
  host.remove();
  vi.restoreAllMocks();
});

describe("installImeEnterGuard", () => {
  it("组合期间的回车不冒泡到应用层，且不禁用默认行为", () => {
    fireComposition("compositionstart");
    const notPrevented = pressEnter();
    expect(bubbled).toBe(0);
    expect(notPrevented).toBe(true);
  });

  it("组合结束窗口内的裸回车不冒泡，窗口外正常冒泡", () => {
    const nowSpy = vi.spyOn(performance, "now").mockReturnValue(1000);
    fireComposition("compositionstart");
    fireComposition("compositionend");
    nowSpy.mockReturnValue(1000 + IME_CONFIRM_ENTER_WINDOW_MS - 1);
    pressEnter();
    expect(bubbled).toBe(0);

    nowSpy.mockReturnValue(1000 + IME_CONFIRM_ENTER_WINDOW_MS + 5);
    pressEnter();
    expect(bubbled).toBe(1);
  });

  it("带修饰键的回车不受组合窗口影响", () => {
    const nowSpy = vi.spyOn(performance, "now").mockReturnValue(1000);
    fireComposition("compositionstart");
    fireComposition("compositionend");
    nowSpy.mockReturnValue(1005);
    pressEnter({ ctrlKey: true });
    expect(bubbled).toBe(1);
  });

  it("非文本输入元素上的回车不受影响", () => {
    const button = document.createElement("button");
    host.appendChild(button);
    button.focus();
    fireComposition("compositionstart");
    const notPrevented = button.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }),
    );
    expect(bubbled).toBe(1);
    expect(notPrevented).toBe(true);
  });

  it("目标元素自身的 keydown 监听也收不到 IME 确认回车", () => {
    let onTarget = 0;
    const listener = () => {
      onTarget += 1;
    };
    textarea.addEventListener("keydown", listener);
    try {
      fireComposition("compositionstart");
      pressEnter();
      expect(onTarget).toBe(0);
    } finally {
      textarea.removeEventListener("keydown", listener);
    }
  });

  it("文本类 input 上同样压制（提问卡自定义答案框场景）", () => {
    const input = document.createElement("input");
    input.type = "text";
    host.appendChild(input);
    let onTarget = 0;
    input.addEventListener("keydown", (event) => {
      if ((event as KeyboardEvent).key === "Enter") onTarget += 1;
    });
    input.focus();
    fireComposition("compositionstart");
    const notPrevented = input.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }),
    );
    expect(onTarget).toBe(0);
    expect(bubbled).toBe(0);
    expect(notPrevented).toBe(true);
  });

  it("非回车键在组合期间也不冒泡（组合键一律交给输入法）", () => {
    fireComposition("compositionstart");
    textarea.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true, cancelable: true }));
    expect(bubbled).toBe(0);
  });

  it("卸载后回车恢复冒泡", () => {
    teardown?.();
    teardown = null;
    fireComposition("compositionstart");
    pressEnter();
    expect(bubbled).toBe(1);
  });

  it("重复安装幂等，返回同一个卸载函数", () => {
    const second = installImeEnterGuard();
    expect(second).toBe(teardown);
  });
});
