import { nextTick, ref } from "vue";
import { describe, expect, it } from "vitest";
import { useChatComposerDrafts } from "./use-chat-composer-drafts";

function createComposable() {
  const activeConversationId = ref("conv-a");
  const chatInput = ref("");
  const selectedMentions = ref([] as Array<{ agentId: string; agentName: string; avatarUrl?: string }>);
  const clipboardImages = ref<Array<{ mime: string; bytesBase64: string; savedPath?: string; browserSourceKey?: string }>>([]);
  const queuedAttachmentNotices = ref<Array<{ id: string; fileName: string; path: string; mime: string; browserSourceKey?: string }>>([]);

  useChatComposerDrafts({
    activeConversationId,
    chatInput,
    selectedMentions,
    clipboardImages,
    queuedAttachmentNotices,
  });

  return {
    activeConversationId,
    chatInput,
    selectedMentions,
    clipboardImages,
    queuedAttachmentNotices,
  };
}

describe("useChatComposerDrafts", () => {
  it("keeps savedPath-only image drafts when switching conversations", async () => {
    const state = createComposable();
    await nextTick();

    state.clipboardImages.value = [
      {
        mime: "image/png",
        bytesBase64: "",
        savedPath: "C:/workspace/downloads/pasted.png",
      },
    ];
    await nextTick();

    state.activeConversationId.value = "conv-b";
    await nextTick();
    state.activeConversationId.value = "conv-a";
    await nextTick();

    expect(state.clipboardImages.value).toHaveLength(1);
    expect(state.clipboardImages.value[0]).toMatchObject({
      mime: "image/png",
      bytesBase64: "",
      savedPath: "C:/workspace/downloads/pasted.png",
    });
  });

  it("keeps browserSourceKey on image and notice drafts when switching conversations", async () => {
    const state = createComposable();
    await nextTick();

    state.clipboardImages.value = [
      {
        mime: "image/webp",
        bytesBase64: "",
        savedPath: "C:/workspace/downloads/browser-element-button-1.webp",
        browserSourceKey: "browser-annotation-11",
      },
    ];
    state.queuedAttachmentNotices.value = [
      {
        id: "C:/workspace/downloads/crop.webp::image/webp::browser-annotation-12",
        fileName: "crop.webp",
        path: "C:/workspace/downloads/crop.webp",
        mime: "image/webp",
        browserSourceKey: "browser-annotation-12",
      },
    ];
    await nextTick();

    state.activeConversationId.value = "conv-b";
    await nextTick();
    state.activeConversationId.value = "conv-a";
    await nextTick();

    // 来源键漏克隆等于切回来断同步：画布还认着标注，附件却找不到键了。
    expect(state.clipboardImages.value[0]?.browserSourceKey).toBe("browser-annotation-11");
    expect(state.queuedAttachmentNotices.value[0]?.browserSourceKey).toBe("browser-annotation-12");
  });
});
