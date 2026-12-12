import { computed, ref } from "vue";
import { describe, expect, it, vi } from "vitest";
import { useChatMedia } from "./use-chat-media";
import type { ApiConfigItem } from "../../../types/app";

/**
 * 只锁「按来源键删附件」这条同步口径：
 * 一次选中入两份附件（裁片图 + 元素信息 md）共用同一个键，
 * 删的时候两份都要走，不能只删命中的第一条。
 */
function createMedia() {
  const clipboardImages = ref<Array<{ mime: string; bytesBase64: string; savedPath?: string; browserSourceKey?: string }>>([]);
  const queuedAttachmentNotices = ref<Array<{ id: string; fileName: string; path: string; mime: string; browserSourceKey?: string }>>([]);
  const media = useChatMedia({
    t: (key) => key,
    setStatus: vi.fn(),
    setChatError: vi.fn(),
    setStatusError: vi.fn(),
    viewMode: ref<"chat" | "archives" | "config">("chat"),
    chatting: ref(false),
    trimming: ref(false),
    isRecording: () => false,
    activeChatApiConfig: computed<ApiConfigItem | null>(() => null),
    hasVisionFallback: computed(() => false),
    chatInput: ref(""),
    clipboardImages,
    queuedAttachmentNotices,
  });
  return { media, clipboardImages, queuedAttachmentNotices };
}

describe("useChatMedia.removeClipboardImageBySourceKey", () => {
  it("一条键对应图与 md 两份附件时两条都被删掉，别人的附件不动", () => {
    const { media, clipboardImages, queuedAttachmentNotices } = createMedia();
    clipboardImages.value.push(
      { mime: "image/webp", bytesBase64: "crop", browserSourceKey: "browser-annotation-1" },
      { mime: "image/webp", bytesBase64: "other", browserSourceKey: "browser-annotation-2" },
    );
    queuedAttachmentNotices.value.push(
      { id: "notice-1", fileName: "info.md", path: "C:/tmp/info.md", mime: "text/markdown", browserSourceKey: "browser-annotation-1" },
      { id: "notice-2", fileName: "other.md", path: "C:/tmp/other.md", mime: "text/markdown", browserSourceKey: "browser-annotation-9" },
    );

    media.removeClipboardImageBySourceKey("browser-annotation-1");

    expect(clipboardImages.value.map((item) => item.browserSourceKey)).toEqual(["browser-annotation-2"]);
    expect(queuedAttachmentNotices.value.map((item) => item.id)).toEqual(["notice-2"]);
  });

  it("两份附件落在同一清单时也全部删掉：无视觉模型时图降级到通知清单", () => {
    const { media, clipboardImages, queuedAttachmentNotices } = createMedia();
    // 无视觉时裁片图与 md 都在 queuedAttachmentNotices，只删第一条会留一份孤儿
    queuedAttachmentNotices.value.push(
      { id: "crop-notice", fileName: "crop.webp", path: "C:/tmp/crop.webp", mime: "image/webp", browserSourceKey: "browser-annotation-3" },
      { id: "info-notice", fileName: "info.md", path: "C:/tmp/info.md", mime: "text/markdown", browserSourceKey: "browser-annotation-3" },
    );
    clipboardImages.value.push(
      { mime: "image/webp", bytesBase64: "keep", browserSourceKey: "browser-annotation-4" },
    );

    media.removeClipboardImageBySourceKey("browser-annotation-3");

    expect(queuedAttachmentNotices.value).toHaveLength(0);
    expect(clipboardImages.value).toHaveLength(1);
  });

  it("空键是空操作：不误删任何附件", () => {
    const { media, clipboardImages } = createMedia();
    clipboardImages.value.push({ mime: "image/webp", bytesBase64: "x", browserSourceKey: "k" });

    media.removeClipboardImageBySourceKey("  ");

    expect(clipboardImages.value).toHaveLength(1);
  });
});
