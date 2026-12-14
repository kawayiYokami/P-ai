// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import { i18n } from "../../../i18n";
import type { ChatMessageBlock } from "../../../types/app";
import ChatSystemNoticeItem from "./ChatSystemNoticeItem.vue";
import {
  formatSystemNoticePreview,
  resolveSystemNoticeKind,
  systemNoticeKindI18nKey,
} from "../utils/system-notice-display";

vi.setConfig({ testTimeout: 30000 });

const mounted: Array<{ unmount: () => void }> = [];

afterEach(() => {
  while (mounted.length > 0) {
    mounted.pop()?.unmount();
  }
});

function systemBlock(overrides: Partial<ChatMessageBlock> = {}): ChatMessageBlock {
  return {
    id: "sys-1",
    sourceMessageId: "sys-1",
    role: "system",
    speakerAgentId: "system-persona",
    createdAt: "2026-12-14T06:00:00.000Z",
    text: "定时提醒（现在 14:12）：**站起来喝水**",
    images: [],
    audios: [],
    attachmentFiles: [],
    toolCallCount: 0,
    lastToolName: "",
    toolCalls: [],
    activityItems: [],
    activityReasoningCharCount: 0,
    activityToolCountsByName: {},
    activityRunning: false,
    activityStatus: "idle",
    providerMeta: { messageKind: "timer_trigger" },
    ...overrides,
  };
}

async function mountNotice(block: ChatMessageBlock, expanded = false) {
  const onToggle = vi.fn();
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(ChatSystemNoticeItem, {
    noticeId: block.id,
    block,
    expanded,
    markdownIsDark: false,
    onToggle,
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  const handle = {
    container,
    onToggle,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
  mounted.push(handle);
  return handle;
}

describe("ChatSystemNoticeItem", () => {
  it("resolves messageKind and strips markdown in single-line preview", () => {
    const block = systemBlock({
      text: "## 会话说明\n\n仅用于**讨论**与[查证](https://example.com)",
      providerMeta: { messageKind: "discussion_notice" },
    });
    expect(resolveSystemNoticeKind(block)).toBe("discussion_notice");
    expect(systemNoticeKindI18nKey("discussion_notice")).toBe("chat.systemNotice.kinds.discussionNotice");
    expect(formatSystemNoticePreview(block)).toBe("会话说明 仅用于讨论与查证");
  });

  it("renders collapsed single-line trigger and emits toggle when clicked", async () => {
    const view = await mountNotice(systemBlock(), false);
    const trigger = view.container.querySelector("button[aria-expanded]");
    expect(trigger).not.toBeNull();
    expect(trigger?.getAttribute("aria-expanded")).toBe("false");
    expect(trigger?.textContent).toContain("定时提醒");
    expect(trigger?.textContent).toContain("站起来喝水");
    expect(view.container.querySelector(".ecall-markdown-content")).toBeNull();

    trigger?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(view.onToggle).toHaveBeenCalledWith("sys-1");
  });

  it("mounts detail markdown content and collapse action when expanded", async () => {
    const view = await mountNotice(systemBlock(), true);
    const trigger = view.container.querySelector("button[aria-expanded]");
    expect(trigger?.getAttribute("aria-expanded")).toBe("true");
    const markdown = view.container.querySelector(".ecall-markdown-content");
    expect(markdown).not.toBeNull();
    expect(markdown?.textContent).toContain("站起来喝水");

    const buttons = Array.from(view.container.querySelectorAll("button"));
    const collapseButton = buttons.find((btn) => btn.textContent?.trim() === "收起");
    expect(collapseButton).toBeDefined();
    collapseButton?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(view.onToggle).toHaveBeenCalledWith("sys-1");
  });
});
