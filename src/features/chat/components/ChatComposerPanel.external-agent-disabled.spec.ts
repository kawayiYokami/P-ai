// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import { i18n } from "../../../i18n";

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    onTransportNotification: vi.fn(() => () => {}),
  };
});

import ChatComposerPanel from "./ChatComposerPanel.vue";
import type { ChatQueueEvent } from "../composables/use-chat-queue";

/**
 * 守卫：外部智能体执行的会话，输入面板里那几组「改 PAI 提示词/上下文」的动作必须关掉。
 *
 * 外部智能体自己拼提示词、自己管上下文，PAI 这边的三模式、@人格、引用议题、
 * 队列撤回、预览提示词对它们全都不成立。禁不禁用是模板上的事，所以断言落在
 * 真实 DOM 的 disabled 与面板是否渲染，而不是组件里的某个变量。
 */

const QUEUED_EVENT: ChatQueueEvent = {
  id: "queue-1",
  source: "user",
  queueMode: "normal",
  createdAt: "2026-01-01T00:00:00+08:00",
  messagePreview: "排队中的消息",
  conversationId: "conv-external",
};

function mountComposer(extra: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  // chatInput 是受控 prop：输入框里敲字要先 emit 回父级再回流，
  // 否则 localChatInput 读到的还是空串，@ 解析根本走不到。
  const state = reactive({ chatInput: "" });
  const app = createApp({
    render: () =>
      h(ChatComposerPanel, {
        selectionModeEnabled: false,
        selectedMessageCount: 0,
        chatInput: state.chatInput,
        "onUpdate:chatInput": (value: string) => {
          state.chatInput = value;
        },
        mentionEntries: [],
        selectedMentions: [],
        clipboardImages: [],
        queuedAttachmentNotices: [],
        conversationCallPrimaryApiConfigId: "",
        chatModelOptions: [],
        apiProviders: [],
        planModeEnabled: false,
        chatting: false,
        busy: false,
        frozen: false,
        goalActive: false,
        showSideConversationList: false,
        activeConversationId: "conv-external",
        unarchivedConversationItems: [],
        remoteImContactConversations: [],
        userAlias: "红豆",
        userAvatarUrl: "",
        personaName: "外部智能体",
        personaNameMap: {},
        defaultCreateConversationAgentId: "",
        ideContextGroups: [],
        attachedIdeContextReferences: [],
        queueVisible: true,
        queueEventsOverride: [QUEUED_EVENT],
        chatUsagePercent: 42,
        ...extra,
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    setChatInput: (value: string) => {
      state.chatInput = value;
    },
    query: <T extends Element = HTMLElement>(selector: string) =>
      container.querySelector<T>(selector),
    /** 面板 teleport 到 body，@ 与 # 的容器却留在组件内 */
    outerQuery: <T extends Element = HTMLElement>(selector: string) =>
      document.querySelector<T>(selector),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

async function openDropdown(trigger: HTMLElement | null) {
  if (!trigger) throw new Error("dropdown trigger not found");
  trigger.click();
  await nextTick();
  // Reka 的 Popover 走 Portal + 延迟测量，happy-dom 下要多等一个宏任务才能看到面板。
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
}

function inputTextarea(container: HTMLElement): HTMLTextAreaElement {
  const textarea = container.querySelector<HTMLTextAreaElement>("textarea");
  if (!textarea) throw new Error("composer textarea not found");
  return textarea;
}

async function typeInto(
  panel: ReturnType<typeof mountComposer>,
  text: string,
) {
  // chatInput 是受控 prop：真实父级也是下一轮渲染才把新值送回子组件，
  // 所以先把值回流到 props，再派发一次 input —— 后者读到的才是新文本。
  panel.setChatInput(text);
  await nextTick();
  await nextTick();
  const textarea = inputTextarea(panel.container);
  textarea.focus();
  textarea.value = text;
  // 光标放在末尾：@ / # 的解析读的是 selectionStart
  textarea.setSelectionRange(text.length, text.length);
  textarea.dispatchEvent(new Event("input"));
  await nextTick();
  await nextTick();
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("外部智能体会话里输入面板的功能禁用", () => {
  it("三模式、引用议题、队列撤回、预览提示词全部禁用", async () => {
    const panel = mountComposer({
      externalAgentActive: true,
      kanbanIssues: [],
    });

    const modeTrigger = panel.query<HTMLButtonElement>("[data-mode-trigger]");
    expect(modeTrigger, "模式按钮必须还在，只是禁用").not.toBeNull();
    expect(modeTrigger?.disabled, "外部会话不该能切三模式").toBe(true);

    await openDropdown(panel.query<HTMLButtonElement>("[data-composer-more]"));
    const referenceIssue = panel.outerQuery<HTMLButtonElement>("[data-reference-issue]");
    expect(referenceIssue, "引用议题按钮必须还在，只是禁用").not.toBeNull();
    expect(referenceIssue?.disabled, "外部会话不该能引用议题").toBe(true);

    expect(
      panel.query<HTMLButtonElement>("[data-queue-recall]")?.disabled,
      "外部会话也能撤回排队消息：它作用的是还没投递出去的本地队列",
    ).toBe(false);

    await openDropdown(panel.query<HTMLButtonElement>("[data-usage-ring-trigger]"));
    expect(
      panel.outerQuery<HTMLButtonElement>("[data-preview-prompt]"),
      "外部会话不该渲染预览提示词按钮",
    ).toBeNull();

    panel.unmount();
  });

  it("输入 @ 与 # 都不弹候选面板", async () => {
    const panel = mountComposer({
      externalAgentActive: true,
      kanbanIssues: [
        { number: 1, title: "某条议题", status: "todo" },
      ] as never,
      mentionEntries: [
        { agentId: "member-a", agentName: "某个队员", mentionable: true },
      ] as never,
    });

    await typeInto(panel, "@");
    expect(panel.query("[data-mention-panel]"), "外部会话不该弹 @ 人格面板").toBeNull();

    await typeInto(panel, "#");
    expect(panel.query("[data-issue-panel]"), "外部会话不该弹 # 议题面板").toBeNull();

    panel.unmount();
  });

  it("内置会话里这些入口照旧可用", async () => {
    const panel = mountComposer({
      externalAgentActive: false,
      kanbanIssues: [
        { number: 1, title: "某条议题", status: "todo" },
      ] as never,
      mentionEntries: [
        { agentId: "member-a", agentName: "某个队员", mentionable: true },
      ] as never,
    });

    expect(panel.query<HTMLButtonElement>("[data-mode-trigger]")?.disabled).toBe(false);

    await openDropdown(panel.query<HTMLButtonElement>("[data-composer-more]"));
    expect(panel.outerQuery<HTMLButtonElement>("[data-reference-issue]")?.disabled).toBe(false);

    expect(panel.query<HTMLButtonElement>("[data-queue-recall]")?.disabled).toBe(false);

    await openDropdown(panel.query<HTMLButtonElement>("[data-usage-ring-trigger]"));
    expect(panel.outerQuery<HTMLButtonElement>("[data-preview-prompt]")?.disabled).toBe(false);

    await typeInto(panel, "@");
    expect(panel.query("[data-mention-panel]"), "内置会话里 @ 应该照旧弹面板").not.toBeNull();

    await typeInto(panel, "#");
    expect(panel.query("[data-issue-panel]"), "内置会话里 # 应该照旧弹面板").not.toBeNull();

    panel.unmount();
  });
});
