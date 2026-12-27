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

type Point = { identifier?: number; clientX: number; clientY: number };

function dispatchTouch(
  target: EventTarget,
  type: "touchstart" | "touchmove" | "touchend" | "touchcancel",
  touches: Point[],
  changedTouches: Point[] = touches,
) {
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperty(event, "touches", { value: touches });
  Object.defineProperty(event, "changedTouches", { value: changedTouches });
  target.dispatchEvent(event);
  return event;
}

function touchTap(target: Element, point: Point = { identifier: 1, clientX: 120, clientY: 760 }) {
  dispatchTouch(target, "touchstart", [point], [point]);
  return dispatchTouch(target, "touchend", [], [point]);
}

function mountComposer(extra: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const state = reactive({ chatInput: "" });
  const emitted = {
    sendChat: [] as number[],
    stopChat: [] as number[],
    pickAttachments: [] as Array<string | undefined>,
  };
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
        activeConversationId: "conv-mobile-touch",
        unarchivedConversationItems: [],
        remoteImContactConversations: [],
        userAlias: "红豆",
        userAvatarUrl: "",
        personaName: "队长",
        personaNameMap: {},
        defaultCreateConversationAgentId: "",
        ideContextGroups: [],
        attachedIdeContextReferences: [],
        queueVisible: true,
        externalAgentActive: false,
        onSendChat: () => emitted.sendChat.push(1),
        onStopChat: () => emitted.stopChat.push(1),
        onPickAttachments: (kind?: string) => emitted.pickAttachments.push(kind),
        ...extra,
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    state,
    emitted,
    query: <T extends Element = HTMLElement>(selector: string) =>
      container.querySelector<T>(selector),
    textarea: () => container.querySelector<HTMLTextAreaElement>("textarea")!,
    sendButton: () => container.querySelector<HTMLButtonElement>(".pai-theme-send-wrap > button")!,
    stopButton: () => container.querySelector<HTMLButtonElement>(".pai-theme-stop")!,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

async function setInputValue(panel: ReturnType<typeof mountComposer>, text: string) {
  panel.state.chatInput = text;
  await nextTick();
  await nextTick();
}

async function waitForDropdownPanel() {
  let panel: Element | null = null;
  await vi.waitFor(() => {
    panel = document.querySelector("[data-pai-dropdown-panel]");
    expect(panel).not.toBeNull();
  });
  return panel!;
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("移动端底栏按钮首次点按", () => {
  it("触摸发送键在 touchend 直接发出消息，不等浏览器 click", async () => {
    const panel = mountComposer();
    await setInputValue(panel, "移动端消息");
    const send = panel.sendButton();
    expect(send.disabled).toBe(false);

    const endEvent = touchTap(send);

    expect(endEvent.defaultPrevented).toBe(true);
    expect(panel.emitted.sendChat).toHaveLength(1);

    // 模拟浏览器在 touchend 后仍补发 click：不能重复发送
    send.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    expect(panel.emitted.sendChat).toHaveLength(1);

    panel.unmount();
  });

  it("助手仍在输出时，触摸红色停止键首次点按即停止", async () => {
    const panel = mountComposer({ chatting: true });
    await setInputValue(panel, "继续输入中");
    const stop = panel.stopButton();
    expect(stop, "助手输出期间必须显示停止键").not.toBeNull();
    expect(stop.disabled).toBe(false);

    touchTap(stop);

    expect(panel.emitted.stopChat).toHaveLength(1);
    panel.unmount();
  });

  it("非发送按钮（模式按钮）触摸首按生效且不抢走输入框焦点", async () => {
    const panel = mountComposer();
    await setInputValue(panel, "写个计划");
    const textarea = panel.textarea();
    textarea.focus();
    expect(document.activeElement).toBe(textarea);

    const modeTrigger = panel.query<HTMLButtonElement>("[data-mode-trigger]")!;
    touchTap(modeTrigger);
    const modePanel = await waitForDropdownPanel();
    expect(document.activeElement, "点工具栏按钮不应让输入框失焦").toBe(textarea);
    expect(
      modePanel,
      "模式菜单必须被首次点按打开",
    ).not.toBeNull();

    panel.unmount();
  });

  it("Teleport 下拉面板里的按钮同样支持首次触摸点按", async () => {
    const panel = mountComposer();
    await setInputValue(panel, "看下这个");
    const moreTrigger = panel.query<HTMLButtonElement>("[data-composer-more]")!;

    touchTap(moreTrigger);
    const panelEl = await waitForDropdownPanel();
    expect(panelEl, "更多菜单必须被首次点按打开").not.toBeNull();
    const imageItem = panelEl!.querySelector<HTMLButtonElement>("button");
    expect(imageItem).not.toBeNull();

    touchTap(imageItem!);
    expect(panel.emitted.pickAttachments).toEqual(["image"]);

    panel.unmount();
  });

  it("桌面鼠标点击发送键行为保持不变", async () => {
    const panel = mountComposer();
    await setInputValue(panel, "桌面输入");

    panel.sendButton().click();

    expect(panel.emitted.sendChat).toHaveLength(1);
    panel.unmount();
  });
});
