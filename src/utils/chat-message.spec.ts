import { describe, expect, it } from "vitest";
import type { ChatMessage } from "../types/app";
import {
  extractMessageAttachmentFiles,
  extractMessageAudios,
  extractMessageImages,
} from "./chat-message";

describe("canonical chat attachments", () => {
  it("projects attachment paths by MIME while keeping legacy inputs readable", () => {
    const message: ChatMessage = {
      id: "message-1",
      role: "user",
      parts: [
        { type: "attachment", path: "C:/downloads/a.png", mime: "image/png", name: "a.png" },
        { type: "attachment", path: "C:/downloads/voice.mp3", mime: "audio/mpeg", name: "voice.mp3" },
        { type: "attachment", path: "C:/downloads/report.pdf", mime: "application/pdf", name: "report.pdf" },
        { type: "image", mime: "image/webp", bytesBase64: "@download:legacy/a.webp" },
      ],
      providerMeta: {
        attachments: [
          { fileName: "legacy.txt", relativePath: "downloads/legacy.txt", mime: "text/plain" },
        ],
      },
    };

    expect(extractMessageImages(message)).toEqual([
      { mime: "image/png", mediaRef: "C:/downloads/a.png", name: "a.png", partIndex: 0 },
      { mime: "image/webp", bytesBase64: undefined, mediaRef: "@download:legacy/a.webp", name: undefined, partIndex: 3 },
    ]);
    expect(extractMessageAudios(message)).toEqual([
      { mime: "audio/mpeg", mediaRef: "C:/downloads/voice.mp3", name: "voice.mp3", partIndex: 1 },
    ]);
    expect(extractMessageAttachmentFiles(message)).toEqual([
      { fileName: "report.pdf", path: "C:/downloads/report.pdf", mime: "application/pdf" },
      { fileName: "legacy.txt", path: "downloads/legacy.txt", mime: "text/plain" },
    ]);
  });
});

describe("远程入站媒体三态", () => {
  it("未下载（@remote:）→ 只带出 URL 与 partIndex，不塞进 bytesBase64 / mediaRef", () => {
    const message: ChatMessage = {
      id: "m-remote",
      role: "user",
      parts: [
        { type: "text", text: "看这张" },
        { type: "image", mime: "image/png", bytesBase64: "@remote:https://example.com/a.png", name: "照片.png" },
      ],
    };
    expect(extractMessageImages(message)).toEqual([
      { mime: "image/png", name: "照片.png", remoteMediaUrl: "https://example.com/a.png", partIndex: 1 },
    ]);
  });

  it("已下载（内联 base64）→ 走 bytesBase64，不带 remoteMediaUrl", () => {
    const message: ChatMessage = {
      id: "m-inline",
      role: "user",
      parts: [{ type: "image", mime: "image/png", bytesBase64: "QUJD" }],
    };
    const [entry] = extractMessageImages(message);
    expect(entry.bytesBase64).toBe("QUJD");
    expect(entry.mediaRef).toBeUndefined();
    expect(entry.remoteMediaUrl).toBeUndefined();
    expect(entry.partIndex).toBe(0);
  });

  it("已物化（后端改写为 attachment 落盘路径）→ 走 mediaRef，partIndex 保持原下标", () => {
    const message: ChatMessage = {
      id: "m-materialized",
      role: "user",
      parts: [
        { type: "text", text: "看这张" },
        { type: "attachment", path: "C:/downloads/照片.png", mime: "image/png", name: "照片.png" },
      ],
    };
    expect(extractMessageImages(message)).toEqual([
      { mime: "image/png", mediaRef: "C:/downloads/照片.png", name: "照片.png", partIndex: 1 },
    ]);
  });
});

describe("远程入站语音三态", () => {
  it("未下载（@remote:）→ 只带出 URL，bytesBase64 里绝不留 @remote:（否则会被拼成坏 data URI）", () => {
    const message: ChatMessage = {
      id: "m-audio-remote",
      role: "user",
      parts: [
        { type: "text", text: "听这个" },
        { type: "audio", mime: "audio/silk", bytesBase64: "@remote:https://example.com/a.silk", name: "语音1" },
      ],
    };
    expect(extractMessageAudios(message)).toEqual([
      { mime: "audio/silk", name: "语音1", remoteMediaUrl: "https://example.com/a.silk", partIndex: 1 },
    ]);
  });

  it("已下载与已物化各自走 bytesBase64 / mediaRef", () => {
    const inline: ChatMessage = {
      id: "m-audio-inline",
      role: "user",
      parts: [{ type: "audio", mime: "audio/webm", bytesBase64: "QUJD" }],
    };
    expect(extractMessageAudios(inline)).toEqual([
      { mime: "audio/webm", bytesBase64: "QUJD", name: undefined, partIndex: 0 },
    ]);

    const materialized: ChatMessage = {
      id: "m-audio-materialized",
      role: "user",
      parts: [
        { type: "text", text: "听这个" },
        { type: "attachment", path: "C:/downloads/语音1.silk", mime: "audio/silk", name: "语音1" },
      ],
    };
    expect(extractMessageAudios(materialized)).toEqual([
      { mime: "audio/silk", mediaRef: "C:/downloads/语音1.silk", name: "语音1", partIndex: 1 },
    ]);
  });
});
