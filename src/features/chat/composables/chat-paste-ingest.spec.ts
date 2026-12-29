import { describe, expect, it, vi } from "vitest";
import { nextTick, ref } from "vue";
import {
  clearChatComposerFocus,
  getActiveChatComposerScope,
  registerChatComposerFocus,
} from "./chat-composer-focus";
import {
  applyQueuedAttachmentResult,
  collectPastedFiles,
  ingestPastedImages,
  isEditableElement,
} from "./chat-paste-ingest";
import type { ApiConfigItem } from "../../../types/app";

const imageApiConfig = {
  id: "image-model",
  enableImage: true,
  enableText: true,
} as ApiConfigItem;

const textApiConfig = {
  id: "text-model",
  enableImage: false,
  enableText: true,
} as ApiConfigItem;

function makeTargets() {
  const clipboardImages = ref<Array<{ mime: string; bytesBase64: string; savedPath?: string; browserSourceKey?: string }>>([]);
  const queuedAttachmentNotices = ref<Array<{ id: string; fileName: string; path: string; mime: string; browserSourceKey?: string }>>([]);
  const setChatError = vi.fn();
  const setStatusError = vi.fn();
  return { clipboardImages, queuedAttachmentNotices, setChatError, setStatusError };
}

describe("chat-composer-focus（最后活跃输入框共享状态）", () => {
  it("focus 注册后能取到对应 scope，blur 后清除", async () => {
    expect(getActiveChatComposerScope()).toBeNull();
    registerChatComposerFocus("side");
    expect(getActiveChatComposerScope()).toBe("side");
    clearChatComposerFocus("side");
    await nextTick();
    expect(getActiveChatComposerScope()).toBeNull();
  });

  it("两个输入框先后聚焦时，后聚焦者覆盖前者", async () => {
    registerChatComposerFocus("main");
    registerChatComposerFocus("side");
    expect(getActiveChatComposerScope()).toBe("side");
    // 先失焦的非活跃方不会误清活跃方
    clearChatComposerFocus("main");
    expect(getActiveChatComposerScope()).toBe("side");
  });
});

describe("collectPastedFiles", () => {
  it("从 clipboardData.items 提取文件并推断 mime", () => {
    const file = new File(["x"], "photo.png", { type: "image/png" });
    const event = {
      clipboardData: {
        items: [{ kind: "file", getAsFile: () => file }],
        files: [file],
      },
    } as unknown as ClipboardEvent;
    const collected = collectPastedFiles(event);
    expect(collected).toEqual([{ file, mime: "image/png" }]);
  });

  it("无文件时返回空数组", () => {
    const event = {
      clipboardData: {
        items: [],
        files: [],
      },
    } as unknown as ClipboardEvent;
    expect(collectPastedFiles(event)).toEqual([]);
  });
});

describe("applyQueuedAttachmentResult", () => {
  it("图片且模型支持视觉时进入 clipboardImages（可作媒体直发）", () => {
    const targets = makeTargets();
    applyQueuedAttachmentResult(
      { id: "1", mime: "image/png", path: "C:/tmp/a.png", fileName: "a.png", size: 1, attachAsMedia: true, textNotice: "" },
      imageApiConfig,
      targets,
    );
    expect(targets.clipboardImages.value).toHaveLength(1);
    expect(targets.clipboardImages.value[0].mime).toBe("image/png");
    expect(targets.queuedAttachmentNotices.value).toHaveLength(0);
  });

  it("模型不支持视觉时，图片仍进入图片队列（预览与发送都不由视觉能力决定）", () => {
    const targets = makeTargets();
    applyQueuedAttachmentResult(
      { id: "1", mime: "image/png", path: "C:/tmp/a.png", fileName: "a.png", size: 1, attachAsMedia: true, textNotice: "" },
      textApiConfig,
      targets,
    );
    expect(targets.clipboardImages.value).toHaveLength(1);
    expect(targets.clipboardImages.value[0].savedPath).toBe("C:/tmp/a.png");
    expect(targets.queuedAttachmentNotices.value).toHaveLength(0);
  });

  it("图片超出多模态上限或格式不支持时降级为普通附件通知", () => {
    const targets = makeTargets();
    applyQueuedAttachmentResult(
      { id: "1", mime: "image/png", path: "C:/tmp/big.png", fileName: "big.png", size: 1024, attachAsMedia: false, textNotice: "" },
      imageApiConfig,
      targets,
    );
    expect(targets.clipboardImages.value).toHaveLength(0);
    expect(targets.queuedAttachmentNotices.value).toHaveLength(1);
    expect(targets.queuedAttachmentNotices.value[0].path).toBe("C:/tmp/big.png");
  });

  it("带来源键入队：图片附件与普通文件通知都保住 browserSourceKey（画面↔附件同步靠它）", () => {
    const mediaTargets = makeTargets();
    applyQueuedAttachmentResult(
      { id: "1", mime: "image/png", path: "C:/tmp/crop.png", fileName: "crop.png", size: 1, attachAsMedia: true, textNotice: "" },
      imageApiConfig,
      mediaTargets,
      "browser-annotation-7",
    );
    expect(mediaTargets.clipboardImages.value[0]?.browserSourceKey).toBe("browser-annotation-7");

    // 非媒体分支（超出上限/格式不支持）的裁片落普通通知，键不能丢——删这条通知也要能反删画布框
    const noticeTargets = makeTargets();
    applyQueuedAttachmentResult(
      { id: "1", mime: "image/heic", path: "C:/tmp/crop.heic", fileName: "crop.heic", size: 1, attachAsMedia: false, textNotice: "" },
      imageApiConfig,
      noticeTargets,
      "browser-annotation-8",
    );
    expect(noticeTargets.queuedAttachmentNotices.value[0]?.browserSourceKey).toBe("browser-annotation-8");
    expect(noticeTargets.queuedAttachmentNotices.value[0]?.id).toContain("browser-annotation-8");

    // 不带键的普通粘贴：键就是 undefined，不参与同步
    const plainTargets = makeTargets();
    applyQueuedAttachmentResult(
      { id: "1", mime: "image/png", path: "C:/tmp/a.png", fileName: "a.png", size: 1, attachAsMedia: true, textNotice: "" },
      imageApiConfig,
      plainTargets,
    );
    expect(plainTargets.clipboardImages.value[0]?.browserSourceKey).toBeUndefined();
  });

  it("路径非法时跳过并报错", () => {
    const targets = makeTargets();
    applyQueuedAttachmentResult(
      { id: "2", mime: "image/png", path: "not-absolute", fileName: "a.png", size: 1, attachAsMedia: true, textNotice: "" },
      imageApiConfig,
      targets,
    );
    expect(targets.clipboardImages.value).toHaveLength(0);
    expect(targets.setChatError).toHaveBeenCalled();
  });
});

const uploaderMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/attachment-transfer", () => ({
  ingestAttachment: async (source: { kind: "browser-file"; file: File }) =>
    uploaderMock(source.file),
  attachmentPreviewBase64: () => "data:image/png;base64,AA==",
}));

describe("ingestPastedImages", () => {
  it("逐个 ingest 并落入目标队列（上传失败不中断后续）", async () => {
    const targets = makeTargets();
    uploaderMock
      .mockReset()
      .mockResolvedValueOnce({
        mime: "image/png",
        path: "C:/tmp/a.png",
        fileName: "a.png",
        attachAsMedia: true,
        size: 1, textNotice: "",
      })
      .mockRejectedValueOnce(new Error("upload failed"))
      .mockResolvedValueOnce({
        mime: "image/jpeg",
        path: "C:/tmp/b.jpg",
        fileName: "b.jpg",
        attachAsMedia: true,
        size: 1, textNotice: "",
      });
    const fileA = new File(["a"], "a.png", { type: "image/png" });
    const fileB = new File(["b"], "b.jpg", { type: "image/jpeg" });
    const fileC = new File(["c"], "c.jpg", { type: "image/jpeg" });

    await ingestPastedImages(
      [
        { file: fileA, mime: "image/png" },
        { file: fileB, mime: "image/jpeg" },
        { file: fileC, mime: "image/jpeg" },
      ],
      imageApiConfig,
      targets,
    );

    expect(uploaderMock).toHaveBeenCalledTimes(3);
    expect(targets.clipboardImages.value).toHaveLength(2);
    expect(targets.setStatusError).toHaveBeenCalledTimes(1);
  });
});

describe("isEditableElement", () => {
  it("识别 textarea、文本类型 input 与 contenteditable", () => {
    const textarea = { tagName: "TEXTAREA" } as unknown as EventTarget;
    const textInput = { tagName: "INPUT", type: "text" } as unknown as EventTarget;
    const searchInput = { tagName: "INPUT", type: "search" } as unknown as EventTarget;
    const defaultInput = { tagName: "INPUT" } as unknown as EventTarget;

    const contentEditableDiv = { tagName: "DIV", isContentEditable: true } as unknown as EventTarget;
    const childSpan = {
      tagName: "SPAN",
      isContentEditable: false,
      closest: (sel: string) => (sel.includes("contenteditable") ? contentEditableDiv : null),
    } as unknown as EventTarget;

    expect(isEditableElement(textarea)).toBe(true);
    expect(isEditableElement(textInput)).toBe(true);
    expect(isEditableElement(searchInput)).toBe(true);
    expect(isEditableElement(defaultInput)).toBe(true);
    expect(isEditableElement(contentEditableDiv)).toBe(true);
    expect(isEditableElement(childSpan)).toBe(true);
  });

  it("对按钮、选择框、纯容器或 null 返回 false", () => {
    const button = { tagName: "BUTTON" } as unknown as EventTarget;
    const checkbox = { tagName: "INPUT", type: "checkbox" } as unknown as EventTarget;
    const submitBtn = { tagName: "INPUT", type: "submit" } as unknown as EventTarget;
    const div = { tagName: "DIV" } as unknown as EventTarget;

    expect(isEditableElement(button)).toBe(false);
    expect(isEditableElement(checkbox)).toBe(false);
    expect(isEditableElement(submitBtn)).toBe(false);
    expect(isEditableElement(div)).toBe(false);
    expect(isEditableElement(null)).toBe(false);
  });
});

