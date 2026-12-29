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

function mountComposer(extra: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const state = reactive({ chatInput: "" });
  const emitted = {
    previews: [] as Array<{ mime: string; dataUrl: string; localPath: string }>,
    removed: [] as number[],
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
        clipboardImages: [
          {
            mime: "image/png",
            bytesBase64: "AA==",
            previewDataUrl: "data:image/png;base64,AA==",
            savedPath: "C:/tmp/pasted.png",
          },
        ],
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
        activeConversationId: "conv-attachment-preview",
        unarchivedConversationItems: [],
        remoteImContactConversations: [],
        userAlias: "红豆",
        userAvatarUrl: "",
        personaName: "队长",
        personaNameMap: {},
        defaultCreateConversationAgentId: "",
        ideContextGroups: [],
        attachedIdeContextReferences: [],
        onPreviewAttachmentImage: (payload: { mime: string; dataUrl: string; localPath: string }) =>
          emitted.previews.push(payload),
        onRemoveClipboardImage: (index: number) => emitted.removed.push(index),
        ...extra,
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    emitted,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("输入卡待发图片缩略图", () => {
  it("点缩略图上报放大预览，带上原图路径", async () => {
    const panel = mountComposer();
    await nextTick();

    const trigger = panel.container.querySelector<HTMLButtonElement>(".input-panel-image-preview-open");
    expect(trigger).not.toBeNull();
    trigger!.click();

    expect(panel.emitted.previews).toEqual([
      {
        mime: "image/png",
        dataUrl: "data:image/png;base64,AA==",
        localPath: "C:/tmp/pasted.png",
      },
    ]);
    // 点图放大不该顺带把这张图删掉
    expect(panel.emitted.removed).toHaveLength(0);

    panel.unmount();
  });

  it("删除按钮仍只负责删除，不触发放大", async () => {
    const panel = mountComposer();
    await nextTick();

    const remove = panel.container.querySelector<HTMLButtonElement>(".input-panel-image-remove");
    expect(remove).not.toBeNull();
    remove!.click();

    expect(panel.emitted.removed).toEqual([0]);
    expect(panel.emitted.previews).toHaveLength(0);

    panel.unmount();
  });
});
