// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
import { i18n } from "../../../i18n";
import type { ChatMessage, ChatMessageBlock } from "../../../types/app";
import { projectMessageForDisplay } from "../../../utils/chat-message-semantics";
import ChatMessageItem from "./ChatMessageItem.vue";

// 组件整链（markdown/katex/图标库）首次加载与并跑时较慢，单测默认 5s 不够
vi.setConfig({ testTimeout: 30000 });

const downloadChatRemoteMedia = vi.fn();
const readTransportChatImage = vi.fn();

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    downloadChatRemoteMedia: (...args: unknown[]) => downloadChatRemoteMedia(...args),
    readTransportChatImage: (...args: unknown[]) => readTransportChatImage(...args),
  };
});

async function mountItem(
  block: ChatMessageBlock,
  activeConversationId = "conv-1",
  onToggleAudio?: (payload: { id: string; audio: { mime: string; bytesBase64?: string; mediaRef?: string } }) => void,
) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(ChatMessageItem, {
    activeConversationId,
    block,
    selectionKey: "selection-1",
    selectionModeEnabled: false,
    selected: false,
    chatting: false,
    busy: false,
    frozen: true,
    userAlias: "红豆",
    userAvatarUrl: "",
    personaNameMap: {},
    personaAvatarUrlMap: {},
    markdownIsDark: false,
    playingAudioId: "",
    activeTurnUser: true,
    compactWithPrevious: false,
    canRegenerate: false,
    canConfirmPlan: false,
    ...(onToggleAudio ? { onToggleAudioPlayback: onToggleAudio } : {}),
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  return {
    container,
    draftButton: () => container.querySelector<HTMLButtonElement>(`button[title="https://example.com/a.png"]`),
    audioDraftButton: () =>
      container.querySelector<HTMLButtonElement>(`button[title="https://example.com/a.silk"]`),
    /** 下载完成后草稿收敛成普通语音条：标题不再是 URL 的那个按钮就是播放按钮 */
    audioPlayButton: () =>
      Array.from(container.querySelectorAll<HTMLButtonElement>("button")).find(
        (button) => !String(button.title || "").startsWith("http")
          && String(button.textContent || "").includes("语音"),
      ) ?? null,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

function remoteImageBlock(): ChatMessageBlock {
  return {
    id: "block-1",
    sourceMessageId: "msg-1",
    role: "user",
    text: "",
    images: [
      { mime: "image/png", remoteMediaUrl: "https://example.com/a.png", name: "照片.png", partIndex: 2 },
    ],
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
  } as ChatMessageBlock;
}

function remoteAudioBlock(): ChatMessageBlock {
  // 走真实的显示投影：让 `@remote:` 从原始 message 一路穿到 block，
  // 这样「不许拼坏 data URI」这条断言才真的在验东西
  const projection = projectMessageForDisplay({
    id: "msg-1",
    role: "user",
    parts: [
      { type: "audio", mime: "audio/silk", bytesBase64: "@remote:https://example.com/a.silk", name: "语音1" },
    ],
  } as ChatMessage);
  return {
    id: "block-audio",
    sourceMessageId: "msg-1",
    role: "user",
    text: projection.text,
    images: projection.images,
    audios: projection.audios,
    attachmentFiles: projection.attachmentFiles,
    toolCallCount: 0,
    lastToolName: "",
    toolCalls: [],
    activityItems: [],
    activityReasoningCharCount: 0,
    activityToolCountsByName: {},
    activityRunning: false,
    activityStatus: "idle",
  } as ChatMessageBlock;
}

describe("ChatMessageItem 远程图片草稿", () => {
  beforeEach(() => {
    downloadChatRemoteMedia.mockReset();
    readTransportChatImage.mockReset();
  });

  it("未下载时只渲染草稿，挂载不触发任何下载", async () => {
    const view = await mountItem(remoteImageBlock());
    const button = view.draftButton();
    expect(button).not.toBeNull();
    expect(button!.textContent).toContain(i18n.global.t("chat.messageItem.remoteMediaNotDownloaded"));
    expect(view.container.querySelector("img")).toBeNull();
    expect(downloadChatRemoteMedia).not.toHaveBeenCalled();
    expect(readTransportChatImage).not.toHaveBeenCalled();
    view.unmount();
  });

  it("点击成功后按消息 id + partIndex 下载并换成真实图片", async () => {
    downloadChatRemoteMedia.mockResolvedValue({
      conversationId: "conv-1",
      messageId: "msg-1",
      partIndex: 2,
      part: { type: "attachment", path: "C:/downloads/照片.png", mime: "image/png", name: "照片.png" },
    });
    readTransportChatImage.mockResolvedValue({ dataUrl: "data:image/png;base64,QUJD" });
    const view = await mountItem(remoteImageBlock());
    view.draftButton()!.click();
    await vi.waitFor(() => {
      expect(view.container.querySelector("img")).not.toBeNull();
    });
    expect(downloadChatRemoteMedia).toHaveBeenCalledWith({
      conversationId: "conv-1",
      messageId: "msg-1",
      partIndex: 2,
    });
    expect(view.container.querySelector("img")!.getAttribute("src")).toBe("data:image/png;base64,QUJD");
    expect(view.draftButton()).toBeNull();
    view.unmount();
  });

  it("点击失败留在草稿上显示可重试文案，不出现裂图", async () => {
    downloadChatRemoteMedia.mockRejectedValue(new Error("下载失败：连接超时"));
    const view = await mountItem(remoteImageBlock());
    view.draftButton()!.click();
    await vi.waitFor(() => {
      expect(view.draftButton()!.textContent).toContain(
        i18n.global.t("chat.messageItem.remoteMediaDownloadFailed"),
      );
    });
    expect(view.container.querySelector("img")).toBeNull();
    expect(view.draftButton()!.disabled).toBe(false);
    view.unmount();
  });

  it("缺少定位信息时不发请求，直接标记失败", async () => {
    const block = remoteImageBlock();
    block.images = [{ mime: "image/png", remoteMediaUrl: "https://example.com/a.png" }];
    const view = await mountItem(block);
    view.draftButton()!.click();
    await vi.waitFor(() => {
      expect(view.draftButton()!.textContent).toContain(
        i18n.global.t("chat.messageItem.remoteMediaDownloadFailed"),
      );
    });
    expect(downloadChatRemoteMedia).not.toHaveBeenCalled();
    view.unmount();
  });
});

describe("ChatMessageItem 远程语音草稿", () => {
  beforeEach(() => {
    downloadChatRemoteMedia.mockReset();
    readTransportChatImage.mockReset();
  });

  it("未下载时渲染语音草稿，不拼任何 data: URI、不自动下载", async () => {
    const view = await mountItem(remoteAudioBlock());
    const button = view.audioDraftButton();
    expect(button).not.toBeNull();
    expect(button!.textContent).toContain("语音1");
    expect(view.container.innerHTML).not.toContain("@remote:");
    expect(view.container.innerHTML).not.toContain("data:audio");
    expect(downloadChatRemoteMedia).not.toHaveBeenCalled();
    view.unmount();
  });

  it("点击成功后按消息 id + partIndex 下载，并换成可播放的条目", async () => {
    downloadChatRemoteMedia.mockResolvedValue({
      conversationId: "conv-1",
      messageId: "msg-1",
      partIndex: 0,
      part: { type: "attachment", path: "C:/downloads/语音1.silk", mime: "audio/silk", name: "语音1" },
    });
    const emitted: Array<{ id: string; audio: { mime: string; bytesBase64?: string; mediaRef?: string } }> = [];
    const view = await mountItem(remoteAudioBlock(), "conv-1", (payload) => emitted.push(payload));
    view.audioDraftButton()!.click();
    await vi.waitFor(() => {
      expect(view.audioDraftButton()).toBeNull();
    });
    expect(downloadChatRemoteMedia).toHaveBeenCalledWith({
      conversationId: "conv-1",
      messageId: "msg-1",
      partIndex: 0,
    });
    // 换成了可播放条目：再点会走播放事件，带上落盘路径
    view.audioPlayButton()!.click();
    expect(emitted).toHaveLength(1);
    expect(emitted[0].audio.mediaRef).toBe("C:/downloads/语音1.silk");
    expect(emitted[0].audio.bytesBase64).toBeUndefined();
    view.unmount();
  });

  it("点击失败留在草稿上显示可重试文案", async () => {
    downloadChatRemoteMedia.mockRejectedValue(new Error("下载失败：连接超时"));
    const view = await mountItem(remoteAudioBlock());
    view.audioDraftButton()!.click();
    await vi.waitFor(() => {
      expect(view.container.textContent).toContain(
        i18n.global.t("chat.messageItem.remoteMediaDownloadFailed"),
      );
    });
    expect(view.audioDraftButton()).not.toBeNull();
    expect(view.container.innerHTML).not.toContain("@remote:");
    view.unmount();
  });
});

describe("ChatMessageItem 远程群聊消息的对齐与气泡", () => {
  beforeEach(() => {
    downloadChatRemoteMedia.mockReset();
    readTransportChatImage.mockReset();
  });

  function remoteTextBlock(contactType: string, senderName: string): ChatMessageBlock {
    return {
      id: "block-im",
      sourceMessageId: "msg-im",
      role: "user",
      text: "我这边现在能调用 7 个队友",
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
      remoteImOrigin: {
        senderName,
        remoteContactName: "fairy的情报室",
        remoteContactType: contactType,
        channelId: "onebot",
        contactId: "group-1",
      },
    } as ChatMessageBlock;
  }

  it.each(["group", "guild"])("QQ %s 直接入站显示成员，板块取自消息而非机器人通道", async (contactType) => {
    const message: ChatMessage = {
      id: "direct", role: "user", parts: [{ type: "text", text: "@PAI 哪里反馈？" }],
      providerMeta: {
        origin: { kind: "remote_im", platform: "qq_official", contact_type: contactType, channel_id: "bot-id", sender_name: "小林" },
        ...(contactType === "guild" ? { guildId: "guild-id", channelId: "板块A" } : {}),
      },
    };
    const view = await mountItem({ ...remoteTextBlock(contactType, ""), ...projectMessageForDisplay(message), providerMeta: message.providerMeta });
    expect(view.container.textContent).toContain(contactType === "guild" ? "QQ · #板块A · 小林" : "QQ · 小林");
    expect(view.container.textContent).not.toContain("bot-id");
    view.unmount();
  });

  it("群友消息走他人气泡：不套自己的右对齐灰底，显示发送者昵称", async () => {
    const view = await mountItem(remoteTextBlock("group", "花火花火"));
    const shell = view.container.querySelector(".pai-chat-bubble-shell");
    expect(shell).not.toBeNull();
    expect(shell!.className).toContain("pai-chat-bubble-tone-assistant");
    expect(shell!.className).not.toContain("pai-chat-bubble-tone-user");
    expect(view.container.textContent).toContain("花火花火");
    // 群友没有真实头像，但头像列要占位，否则整条消息会顶到最左边没有对齐基准
    expect(view.container.querySelector(".pai-chat-bubble-avatar")).not.toBeNull();
    expect(view.container.querySelector(".pai-chat-bubble-avatar img")).toBeNull();
    expect(view.container.querySelector(".pai-chat-bubble-avatar-skeleton")).not.toBeNull();
    view.unmount();
  });

  it("私聊入站消息同样走他人气泡（远程会话里没有本机用户这一侧）", async () => {
    const view = await mountItem(remoteTextBlock("private", "某个好友"));
    const shell = view.container.querySelector(".pai-chat-bubble-shell");
    expect(shell!.className).toContain("pai-chat-bubble-tone-assistant");
    expect(shell!.className).not.toContain("pai-chat-bubble-tone-user");
    view.unmount();
  });
});
