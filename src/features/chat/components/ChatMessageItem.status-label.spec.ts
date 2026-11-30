// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick, reactive } from "vue";
import { i18n } from "../../../i18n";
import type { ChatMessageBlock } from "../../../types/app";
import ChatMessageItem from "./ChatMessageItem.vue";

// 组件整链（markdown/katex/图标库）首次加载与并跑时较慢，单测默认 5s 不够
vi.setConfig({ testTimeout: 30000 });

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return { ...actual, invokeTauri: vi.fn(async () => null) };
});

function assistantBlock(patch: Partial<ChatMessageBlock> = {}): ChatMessageBlock {
  return {
    id: "block-1",
    sourceMessageId: "msg-1",
    role: "assistant",
    // 没有 speakerAgentId 的块会被当成「本机用户自己说的」，assistant 侧必须给发言人
    speakerAgentId: "fairy",
    text: "",
    createdAt: new Date(Date.now() - 5 * 60 * 1000).toISOString(),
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
    providerMeta: {},
    ...patch,
  } as ChatMessageBlock;
}

async function mountItem(block: ChatMessageBlock) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(ChatMessageItem, {
    activeConversationId: "conv-1",
    block,
    selectionKey: "selection-1",
    selectionModeEnabled: false,
    selected: false,
    chatting: true,
    busy: false,
    frozen: false,
    userAlias: "红豆",
    userAvatarUrl: "",
    personaNameMap: {},
    personaAvatarUrlMap: {},
    markdownIsDark: false,
    playingAudioId: "",
    activeTurnUser: false,
    compactWithPrevious: false,
    canRegenerate: false,
    canConfirmPlan: false,
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  return {
    container,
    /** 名字右侧那处状态胶囊：本次改动后 assistant 气泡里应当彻底不存在 */
    headerStatus: () => container.querySelector(".ecall-chat-bubble-streaming-meta, .ecall-chat-bubble-meta"),
    /** 第二行（折叠摘要行）的文案 */
    secondLine: () => String(container.querySelector("summary")?.textContent || "").replace(/\s+/g, " ").trim(),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

const mounted: Array<{ unmount: () => void }> = [];

afterEach(() => {
  while (mounted.length > 0) mounted.pop()!.unmount();
});

describe("ChatMessageItem 第二行更新条", () => {
  it("流式中：名字右侧没有状态文本，阶段文案落在第二行", async () => {
    const view = await mountItem(assistantBlock({
      isStreaming: true,
      providerMeta: { _schedulingState: "streaming_reasoning" },
    }));
    mounted.push(view);

    expect(view.headerStatus()).toBeNull();
    expect(view.secondLine()).toContain(i18n.global.t("chat.statusThinking"));
  });

  it("非流式历史消息：第二行只显示过程条，没有状态条残留", async () => {
    const view = await mountItem(assistantBlock({ activityReasoningCharCount: 1365 }));
    mounted.push(view);

    expect(view.container.querySelector(".ecall-chat-bubble-streaming-meta"), "名字右侧不该有流式胶囊").toBeNull();
    expect(view.secondLine()).toContain(i18n.global.t("chat.messageItem.thought"));
    expect(view.secondLine()).not.toContain(i18n.global.t("chat.statusThinking"));
  });

  it("流式中阶段变化：不打断正在播的那条，播完才切到新阶段", async () => {
    const block = reactive(assistantBlock({
      isStreaming: true,
      providerMeta: { _schedulingState: "streaming_reasoning" },
    }));
    const view = await mountItem(block);
    mounted.push(view);
    expect(view.secondLine()).toContain(i18n.global.t("chat.statusThinking"));

    block.providerMeta = { _schedulingState: "waiting_response" };
    await nextTick();
    // 新阶段已入队，但当前这条还在播，第二行不能立刻被抢走
    expect(view.secondLine()).toContain(i18n.global.t("chat.statusThinking"));

    await vi.waitFor(() => {
      expect(view.secondLine()).toContain(i18n.global.t("chat.statusWaitingReply"));
    }, { timeout: 5000, interval: 50 });
  });

  it("流式中：秒数照常走，状态文案不变", async () => {
    const block = reactive(assistantBlock({
      isStreaming: true,
      providerMeta: { _schedulingState: "streaming_reasoning", frontendDispatchElapsedMs: 5000 },
    }));
    const view = await mountItem(block);
    mounted.push(view);

    expect(view.secondLine()).toContain(i18n.global.t("chat.statusThinking"));
    expect(view.secondLine(), "流式中要显示已用时").toMatch(/5\s*秒|00:05|5s/);

    block.providerMeta = { _schedulingState: "streaming_reasoning", frontendDispatchElapsedMs: 6000 };
    await nextTick();

    expect(view.secondLine(), "秒数要照常走").toMatch(/6\s*秒|00:06|6s/);
    expect(view.secondLine()).toContain(i18n.global.t("chat.statusThinking"));
  });

  it("完成后时间回到名字右侧，流式中名字旁边仍然是空的", async () => {
    const done = await mountItem(assistantBlock({}));
    mounted.push(done);

    const meta = done.container.querySelector(".ecall-chat-bubble-meta");
    expect(meta, "完成的消息要在名字右侧显示时间").not.toBeNull();
    expect(String(meta!.textContent || "").trim().length).toBeGreaterThan(0);

    const streaming = await mountItem(assistantBlock({
      isStreaming: true,
      providerMeta: { _schedulingState: "streaming_reasoning" },
    }));
    mounted.push(streaming);
    expect(streaming.headerStatus(), "流式中名字右侧不显示任何状态").toBeNull();
  });
});
