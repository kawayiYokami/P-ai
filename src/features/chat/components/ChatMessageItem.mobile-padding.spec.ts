// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import { i18n } from "../../../i18n";
import type { ChatMessageBlock } from "../../../types/app";
import ChatMessageItem from "./ChatMessageItem.vue";
import ChatSystemNoticeItem from "./ChatSystemNoticeItem.vue";

vi.setConfig({ testTimeout: 30000 });

const mounted: Array<{ unmount: () => void }> = [];

afterEach(() => {
  while (mounted.length > 0) mounted.pop()?.unmount();
});

function baseBlock(role: "assistant" | "system" = "assistant"): ChatMessageBlock {
  return {
    id: "block-mobile-padding",
    sourceMessageId: "msg-mobile-padding",
    role,
    speakerAgentId: role === "assistant" ? "agent-1" : undefined,
    createdAt: "2026-12-20T09:00:00.000Z",
    text: "正文",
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
    activityStatus: "complete",
  };
}

async function mountMessage(mobileView: boolean, selectionModeEnabled = false) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(ChatMessageItem, {
    activeConversationId: "conv-1",
    block: baseBlock("assistant"),
    selectionKey: "block-mobile-padding",
    selectionModeEnabled,
    selected: false,
    chatting: false,
    busy: false,
    frozen: false,
    userAlias: "红豆",
    userAvatarUrl: "",
    personaNameMap: { "agent-1": "小黑塔" },
    personaAvatarUrlMap: {},
    markdownIsDark: false,
    playingAudioId: "",
    activeTurnUser: false,
    compactWithPrevious: false,
    canRegenerate: false,
    canConfirmPlan: false,
    mobileView,
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  mounted.push({ unmount: () => { app.unmount(); container.remove(); } });
  return container.querySelector<HTMLElement>(".pai-chat-message-row")!;
}

async function mountNotice(mobileView: boolean) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(ChatSystemNoticeItem, {
    noticeId: "notice-mobile-padding",
    block: baseBlock("system"),
    markdownIsDark: false,
    mobileView,
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  mounted.push({ unmount: () => { app.unmount(); container.remove(); } });
  return container.querySelector<HTMLElement>(".pai-system-notice-row")!;
}

describe("对话历史手机端窄留白", () => {
  it("手机端消息行固定使用 P2 留白类，且不受气泡背景模式影响", async () => {
    const row = await mountMessage(true);
    expect(row.classList.contains("pai-chat-message-row-mobile")).toBe(true);
    expect(row.classList.contains("px-5")).toBe(false);
    expect(row.classList.contains("px-8")).toBe(false);
  });

  it("手机端多选模式仍保持 P2 窄留白", async () => {
    const row = await mountMessage(true, true);
    expect(row.classList.contains("pai-chat-message-row-mobile")).toBe(true);
    expect(row.classList.contains("pai-chat-message-row-selectable")).toBe(true);
  });

  it("桌面端保持原来的合理留白，不挂手机端类", async () => {
    const row = await mountMessage(false);
    expect(row.classList.contains("pai-chat-message-row-mobile")).toBe(false);
    expect(row.classList.contains("px-5") || row.classList.contains("px-8")).toBe(true);
  });

  it("手机端系统提示行同样使用固定窄留白类", async () => {
    const row = await mountNotice(true);
    expect(row.classList.contains("pai-system-notice-row-mobile")).toBe(true);
    expect(row.classList.contains("px-5")).toBe(false);
    expect(row.classList.contains("px-8")).toBe(false);
  });
});
