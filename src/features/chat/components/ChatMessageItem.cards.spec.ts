// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import { i18n } from "../../../i18n";
import type { ChatMessageBlock } from "../../../types/app";
import ChatMessageItem from "./ChatMessageItem.vue";

// 与 ConversationTodoDropdown.vue 里的 NormalizedTodo 同形。
// 不能写成 `import type { NormalizedTodo } from "./ConversationTodoDropdown.vue"`：
// 纯 tsc 走 `*.vue` 的通配声明，那里只有 default 导出，取名会在 `pnpm build` 阶段报 TS2614。
type NormalizedTodo = { content: string; status: "pending" | "in_progress" | "completed" };

vi.setConfig({ testTimeout: 30000 });

const mounted: Array<{ unmount: () => void }> = [];

afterEach(() => {
  while (mounted.length > 0) {
    mounted.pop()?.unmount();
  }
});

function baseAssistantBlock(overrides: Partial<ChatMessageBlock> = {}): ChatMessageBlock {
  return {
    id: "assistant-1",
    sourceMessageId: "msg-assistant-1",
    role: "assistant",
    speakerAgentId: "agent-1",
    createdAt: "2026-12-09T10:00:00.000Z",
    text: "这里是正文内容",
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
    ...overrides,
  };
}

async function mountItem(
  block: ChatMessageBlock,
  extraProps: {
    conversationTodos?: ReadonlyArray<NormalizedTodo>;
    canConfirmPlan?: boolean;
  } = {},
) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(ChatMessageItem, {
    activeConversationId: "conv-1",
    block,
    selectionKey: block.id,
    selectionModeEnabled: false,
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
    canConfirmPlan: extraProps.canConfirmPlan ?? false,
    conversationTodos: extraProps.conversationTodos,
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  const handle = {
    container,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
  mounted.push(handle);
  return handle;
}

const UNIFIED_CARD_CLASSES = [
  "ecall-message-card",
  "rounded-xl",
  "border",
  "border-base-300/80",
  "bg-base-100/90",
  "p-4",
  "shadow-xs",
];

describe("ChatMessageItem 统一消息卡片区（计划卡 / 收尾卡 / TodoCard）", () => {
  it("三类卡片都位于气泡之后、功能行之前，并统一使用收尾卡的卡片容器样式", async () => {
    const view = await mountItem(
      baseAssistantBlock({
        planCard: { action: "present", path: "/workspace/.pai/plan/demo.md" },
        providerMeta: { planCard: { action: "present", path: "/workspace/.pai/plan/demo.md" } },
        wrapUpCard: {
          recap: "已完成首轮梳理",
          ask: "接下来怎么推进？",
          actions: ["继续执行", "先停一下"],
        },
      }),
      {
        canConfirmPlan: true,
        conversationTodos: [
          { content: "统一卡片样式", status: "completed" },
          { content: "移动 TodoCard 到最后一条消息", status: "in_progress" },
        ],
      },
    );

    const body = view.container.querySelector(".ecall-chat-bubble-body");
    expect(body).not.toBeNull();
    const children = Array.from(body!.children);
    const surfaceIndex = children.findIndex((el) => el.classList.contains("ecall-chat-bubble-surface"));
    const cardsIndex = children.findIndex((el) => el.classList.contains("ecall-chat-bubble-cards"));
    const footerIndex = children.findIndex((el) => el.classList.contains("ecall-chat-bubble-footer"));

    expect(surfaceIndex).toBeGreaterThanOrEqual(0);
    expect(cardsIndex).toBe(surfaceIndex + 1);
    expect(footerIndex).toBe(cardsIndex + 1);

    const planCard = view.container.querySelector(".ecall-plan-card");
    const wrapUpCard = view.container.querySelector(".ecall-wrap-up-card");
    const todoCard = view.container.querySelector(".ecall-todo-card");
    expect(planCard).not.toBeNull();
    expect(wrapUpCard).not.toBeNull();
    expect(todoCard).not.toBeNull();

    for (const card of [planCard!, wrapUpCard!, todoCard!]) {
      for (const cls of UNIFIED_CARD_CLASSES) {
        expect(card.classList.contains(cls), `${card.className} 应包含 ${cls}`).toBe(true);
      }
    }

    const planConfirmBtn = planCard!.querySelector<HTMLButtonElement>(".ecall-plan-confirm-action");
    expect(planConfirmBtn).not.toBeNull();
    expect(planConfirmBtn!.classList.contains("btn-neutral")).toBe(true);
  });

  it("TodoCard 仅在有未完成项时显示，且默认展开无折叠按钮", async () => {
    const doneView = await mountItem(baseAssistantBlock({ id: "done-1" }), {
      conversationTodos: [{ content: "已完成", status: "completed" }],
    });
    expect(doneView.container.querySelector(".ecall-todo-card")).toBeNull();

    const activeView = await mountItem(baseAssistantBlock({ id: "active-1" }), {
      conversationTodos: [
        { content: "步骤一", status: "completed" },
        { content: "步骤二", status: "in_progress" },
        { content: "步骤三", status: "pending" },
      ],
    });
    const todoCard = activeView.container.querySelector(".ecall-todo-card")!;
    expect(todoCard.querySelector('[role="button"]')).toBeNull();
    expect(todoCard.textContent).toContain("1/3");
    expect(todoCard.textContent).toContain("步骤一");
    expect(todoCard.textContent).toContain("步骤二");
    expect(todoCard.textContent).toContain("步骤三");

    const rows = Array.from(todoCard.querySelectorAll("li"));
    expect(rows).toHaveLength(3);
    expect(rows[0]!.querySelector(".ecall-todo-check")).not.toBeNull();
    expect(rows[0]!.querySelector(".loading")).toBeNull();
    expect(rows[0]!.querySelector(".ecall-todo-pending")).toBeNull();
    expect(rows[1]!.querySelector(".loading.loading-spinner")).not.toBeNull();
    expect(rows[1]!.querySelector(".ecall-todo-check")).toBeNull();
    expect(rows[1]!.querySelector(".ecall-todo-pending")).toBeNull();
    expect(rows[2]!.querySelector(".ecall-todo-pending")).not.toBeNull();
    expect(rows[2]!.querySelector(".ecall-todo-check")).toBeNull();
    expect(rows[2]!.querySelector(".loading")).toBeNull();
  });
});
