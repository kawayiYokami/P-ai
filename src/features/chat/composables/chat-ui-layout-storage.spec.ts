import { describe, expect, it } from "vitest";
import {
  normalizeChatLeftPanelMode,
  normalizeChatMonitorPanelMode,
  normalizeChatRightPanelMode,
} from "./chat-ui-layout-storage";

describe("normalizeChatLeftPanelMode", () => {
  it("keeps left panel modes and converts the retired task tab", () => {
    expect(normalizeChatLeftPanelMode("local")).toBe("local");
    expect(normalizeChatLeftPanelMode("contact")).toBe("contact");
    expect(normalizeChatLeftPanelMode("timer")).toBe("timer");
    expect(normalizeChatLeftPanelMode("task")).toBe("timer");
    expect(normalizeChatLeftPanelMode("unknown")).toBe("local");
  });
});

describe("normalizeChatRightPanelMode", () => {
  it("preserves top-level panel modes", () => {
    expect(normalizeChatRightPanelMode("home")).toBe("home");
    expect(normalizeChatRightPanelMode("sideChat")).toBe("sideChat");
    expect(normalizeChatRightPanelMode("monitor")).toBe("monitor");
  });

  it("migrates legacy monitor tabs to the monitor panel", () => {
    expect(normalizeChatRightPanelMode("delegate")).toBe("monitor");
    expect(normalizeChatRightPanelMode("review")).toBe("monitor");
  });
});

describe("normalizeChatMonitorPanelMode", () => {
  it("keeps monitor tabs independent from the top-level panel", () => {
    expect(normalizeChatMonitorPanelMode("timers")).toBe("timers");
    expect(normalizeChatMonitorPanelMode("review")).toBe("tools");
  });

  it("migrates removed tabs to delegate and falls back to delegate", () => {
    expect(normalizeChatMonitorPanelMode("overview")).toBe("delegate");
    expect(normalizeChatMonitorPanelMode("backgroundShells")).toBe("delegate");
    expect(normalizeChatMonitorPanelMode("unknown")).toBe("delegate");
  });
});

describe("会话列表 tab 的持久化往返", () => {
  it("切到远程页后重新读取仍是远程页（刷新后 tab 不丢）", async () => {
    const { loadStoredChatLeftPanelMode, loadStoredConversationListTab, storeChatLeftPanelMode, storeConversationListTab } =
      await import("./chat-ui-layout-storage");
    const storage = new Map<string, string>();
    const previous = globalThis.window;
    // 该 spec 默认跑在 node 环境：只提供 storage 读写所需的最小 window
    (globalThis as unknown as { window: unknown }).window = {
      localStorage: {
        getItem: (key: string) => storage.get(key) ?? null,
        setItem: (key: string, value: string) => void storage.set(key, value),
        removeItem: (key: string) => void storage.delete(key),
      },
    };
    try {
      storeConversationListTab("contact");
      storeChatLeftPanelMode("contact");
      expect(loadStoredConversationListTab()).toBe("contact");
      expect(loadStoredChatLeftPanelMode()).toBe("contact");
    } finally {
      (globalThis as unknown as { window: unknown }).window = previous;
    }
  });
});
