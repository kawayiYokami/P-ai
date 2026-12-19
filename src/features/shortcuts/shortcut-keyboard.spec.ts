// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  bindingFromKeyboardEvent,
  isAcceptableShortcutBinding,
  normalizeShortcutBinding,
} from "./shortcut-keyboard";
import {
  findShortcutConflict,
  getShortcutBinding,
  installShortcutKeydownListener,
  registerShortcutHandlers,
  resetAllShortcutBindings,
  resetShortcutBinding,
  setShortcutBinding,
} from "./shortcut-store";

function keydown(init: KeyboardEventInit) {
  return new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
}

afterEach(() => {
  resetAllShortcutBindings();
});

describe("shortcut keyboard binding", () => {
  it("normalizes modifiers and physical keys", () => {
    expect(bindingFromKeyboardEvent({
      code: "KeyN",
      key: "n",
      ctrlKey: true,
      altKey: false,
      shiftKey: false,
      metaKey: false,
    })).toBe("Ctrl+N");

    expect(bindingFromKeyboardEvent({
      code: "BracketRight",
      key: "}",
      ctrlKey: true,
      altKey: false,
      shiftKey: true,
      metaKey: false,
    })).toBe("Ctrl+Shift+]");

    expect(bindingFromKeyboardEvent({
      code: "ControlLeft",
      key: "Control",
      ctrlKey: true,
      altKey: false,
      shiftKey: false,
      metaKey: false,
    })).toBeNull();
  });

  it("normalizes hand written binding text", () => {
    expect(normalizeShortcutBinding("ctrl + shift + n")).toBe("Ctrl+Shift+N");
    expect(normalizeShortcutBinding("alt+/")).toBe("Alt+/");
    expect(normalizeShortcutBinding("")).toBe("");
  });

  it("rejects bindings without a usable modifier", () => {
    expect(isAcceptableShortcutBinding("Ctrl+N")).toBe(true);
    expect(isAcceptableShortcutBinding("Alt+U")).toBe(true);
    expect(isAcceptableShortcutBinding("F8")).toBe(true);
    expect(isAcceptableShortcutBinding("N")).toBe(false);
    expect(isAcceptableShortcutBinding("Shift+N")).toBe(false);
  });
});

describe("shortcut store", () => {
  it("allows overriding, resetting and clearing a binding", () => {
    expect(getShortcutBinding("focus-composer")).toBe("Alt+L");

    setShortcutBinding("focus-composer", "Ctrl+Shift+F");
    expect(getShortcutBinding("focus-composer")).toBe("Ctrl+Shift+F");

    resetShortcutBinding("focus-composer");
    expect(getShortcutBinding("focus-composer")).toBe("Alt+L");

    setShortcutBinding("focus-composer", "");
    expect(getShortcutBinding("focus-composer")).toBe("");
  });

  it("detects conflicts with another action or a builtin shortcut", () => {
    expect(findShortcutConflict("Ctrl+N", "focus-composer")?.kind).toBe("action");
    expect(findShortcutConflict("Ctrl+N", "new-conversation")).toBeNull();
    expect(findShortcutConflict("Alt+S", "focus-composer")?.kind).toBe("builtin");
    expect(findShortcutConflict("Ctrl+Alt+Shift+F10", "focus-composer", [
      { binding: "Ctrl+Alt+Shift+F10", label: "快捷键" },
    ])).toEqual({ kind: "reserved", label: "快捷键" });
    expect(findShortcutConflict("Ctrl+Alt+Shift+F12", "focus-composer")).toBeNull();
  });

  it("dispatches matching shortcuts to registered handlers", () => {
    const cleanupListener = installShortcutKeydownListener();
    const run = vi.fn();
    const cleanupHandler = registerShortcutHandlers({
      "new-conversation": { run },
    });

    const event = keydown({ code: "KeyN", key: "n", ctrlKey: true });
    window.dispatchEvent(event);
    expect(run).toHaveBeenCalledTimes(1);
    expect(event.defaultPrevented).toBe(true);

    cleanupHandler();
    cleanupListener();
    window.dispatchEvent(keydown({ code: "KeyN", key: "n", ctrlKey: true }));
    expect(run).toHaveBeenCalledTimes(1);
  });
});
