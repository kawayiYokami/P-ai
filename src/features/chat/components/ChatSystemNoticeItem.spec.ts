// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import { i18n } from "../../../i18n";
import type { ChatMessageBlock } from "../../../types/app";
import ChatSystemNoticeItem from "./ChatSystemNoticeItem.vue";
import {
  parseSystemNoticeContent,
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
  it("resolves messageKind and unwraps outer details/summary without keeping nested fold", () => {
    const block = systemBlock({
      text: "<details>\n<summary>后台 shell 已完成</summary>\nid=bg-shell-1\ndescription=计时 5 秒\n</details>",
      providerMeta: { messageKind: "terminal_background_shell" },
    });
    expect(resolveSystemNoticeKind(block)).toBe("terminal_background_shell");
    expect(systemNoticeKindI18nKey("terminal_background_shell")).toBe("chat.systemNotice.kinds.terminalBackgroundShell");
    expect(parseSystemNoticeContent(block)).toEqual({
      title: "后台 shell 已完成",
      body: "id=bg-shell-1\ndescription=计时 5 秒",
    });
  });

  it("keeps legacy system messages readable and maps the retired task kind label", () => {
    // 旧数据：role=system、正文是纯文本，展示必须照旧可读。
    const legacy = systemBlock({
      role: "system",
      text: "定时提醒（现在 14:12）：站起来喝水",
      providerMeta: { messageKind: "task_trigger" },
    });
    expect(parseSystemNoticeContent(legacy)).toEqual({
      title: "",
      body: "定时提醒（现在 14:12）：站起来喝水",
    });
    expect(systemNoticeKindI18nKey("task_trigger")).toBe("chat.systemNotice.kinds.timerTrigger");
  });

  it("displays summary title directly on top row and avoids 2-level collapse when expanded", async () => {
    const foldedBlock = systemBlock({
      text: "<details>\n<summary>后台 shell 已完成</summary>\nid=bg-shell-1\nstatus=completed\n</details>",
      providerMeta: { messageKind: "terminal_background_shell" },
    });

    const collapsed = await mountNotice(foldedBlock, false);
    const trigger = collapsed.container.querySelector("button[aria-expanded]");
    expect(trigger?.textContent?.trim()).toBe("后台 shell 已完成");
    expect(trigger?.textContent).not.toContain("id=bg-shell-1");
    expect(trigger?.textContent).not.toContain("系统通知");
    expect(trigger?.textContent).not.toContain("后台终端");

    const expanded = await mountNotice(foldedBlock, true);
    const markdown = expanded.container.querySelector(".ecall-markdown-content");
    expect(markdown).not.toBeNull();
    expect(markdown?.querySelector("details")).toBeNull();
    expect(markdown?.textContent).toContain("id=bg-shell-1");
    expect(markdown?.textContent).toContain("status=completed");
  });

  it("displays notice type on top row when there is no summary title", async () => {
    const view = await mountNotice(systemBlock(), false);
    const trigger = view.container.querySelector("button[aria-expanded]");
    expect(trigger).not.toBeNull();
    expect(trigger?.getAttribute("aria-expanded")).toBe("false");
    expect(trigger?.textContent?.trim()).toBe("定时提醒");
    expect(trigger?.textContent).not.toContain("站起来喝水");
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
