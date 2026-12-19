// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick, reactive } from "vue";
import { i18n } from "../../../i18n";
import type { ChatMessageBlock } from "../../../types/app";
import { useChatMessageAppearance } from "../../shell/composables/use-chat-message-appearance";
import { formatIsoToLocalDateTime } from "../../../utils/time";
import ChatMessageItem from "./ChatMessageItem.vue";
// 样式规则原文走 Vite 的 ?raw，不依赖 @types/node（前端 tsconfig 只带 vite/client）
import CHAT_BUBBLE_SHELL_SOURCE from "./ChatBubbleShell.vue?raw";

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
    headerStatus: () => container.querySelector(".pai-chat-bubble-streaming-meta, .pai-chat-bubble-meta"),
    /** 第二行（自绘按钮里的状态胶囊）的文案：组件已从 details/summary 换成 .pai-status-capsule */
    secondLine: () => String(container.querySelector(".pai-status-capsule")?.textContent || "").replace(/\s+/g, " ").trim(),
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

    expect(view.container.querySelector(".pai-chat-bubble-streaming-meta"), "名字右侧不该有流式胶囊").toBeNull();
    expect(view.secondLine()).toContain(i18n.global.t("chat.messageItem.thought"));
    expect(view.secondLine()).toContain("1,365");
    expect(view.secondLine()).not.toMatch(/[（(]\s*1,365\s*[)）]/);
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

  // 3426bebea 起时间从「名字右侧」搬到了 #footer 槽：和复制 / 用量这些交互项同排，
  // 平时 opacity: 0，悬停或键盘聚焦时才露出。这里断言的是搬家后的事实。
  it("完成后时间落在 footer 槽里，值为绝对时间，平时隐身悬停才露", async () => {
    const createdAt = new Date(Date.now() - 5 * 60 * 1000).toISOString();
    const { chatTimeDisplayMode } = useChatMessageAppearance();
    const previousMode = chatTimeDisplayMode.value;
    chatTimeDisplayMode.value = "absolute";
    try {
      const done = await mountItem(assistantBlock({ createdAt }));
      mounted.push(done);

      const footer = done.container.querySelector(".pai-chat-bubble-footer");
      expect(footer, "时间要落在 footer 槽（承载隐身规则的那个容器）里").not.toBeNull();
      expect(String(footer!.textContent || "")).toContain(formatIsoToLocalDateTime(createdAt, ""));
      expect(done.headerStatus(), "名字右侧不再承载时间/状态").toBeNull();

      const streaming = await mountItem(assistantBlock({
        isStreaming: true,
        providerMeta: { _schedulingState: "streaming_reasoning" },
      }));
      mounted.push(streaming);
      expect(streaming.headerStatus(), "流式中名字右侧不显示任何状态").toBeNull();
      expect(streaming.container.querySelector(".pai-chat-bubble-footer"), "流式中没有 footer").toBeNull();
    } finally {
      chatTimeDisplayMode.value = previousMode;
    }

    // 隐身契约在 happy-dom 里没有 computed style（SFC 样式不注入，且 :hover 状态不参与
    // 计算），所以直接咬组件样式里的规则原文：基础规则 opacity: 0，悬停/聚焦置 1。
    // 真实观感由隔离实例截图验，不靠这条断言。
    expect(CHAT_BUBBLE_SHELL_SOURCE).toMatch(/\.pai-chat-bubble-footer \{[^}]*opacity: 0;/);
    expect(CHAT_BUBBLE_SHELL_SOURCE).toMatch(
      /\.pai-chat-bubble-shell:hover \.pai-chat-bubble-footer,\s*\.pai-chat-bubble-footer:has\(:focus-visible\) \{[^}]*opacity: 1;/,
    );
  });

  it("完成态摘要：改文件类工具合并为「编辑」，计数写在名字前面", async () => {
    const tool = (id: string, name: string) => ({
      kind: "tool" as const,
      id,
      name,
      argsText: "{}",
      resultText: "ok",
      status: "done" as const,
    });
    const items = [
      tool("t1", "write"),
      tool("t2", "update"),
      tool("t3", "delete"),
      tool("t4", "apply_patch"),
      ...Array.from({ length: 5 }, (_, i) => tool(`e${i}`, "exec")),
      tool("m1", "akasha_search"),
      tool("m2", "deepwiki_read_wiki_structure"),
      tool("w1", "wrap_up"),
    ];
    const view = await mountItem(assistantBlock({ activityItems: items }));
    mounted.push(view);

    const text = view.secondLine();
    expect(text).toContain("4 编辑");
    expect(text).toContain("5 执行");
    expect(text).toContain("2 MCP");
    expect(text).not.toContain("编辑(4)");
    expect(text).not.toContain("执行(5)");
    expect(text).not.toContain("akasha_search");
    expect(text).not.toContain("deepwiki_read_wiki_structure");
    expect(text).not.toContain(i18n.global.t("status.toolTimeline.actionWrapUp"));
  });
});
