import type { ChatMessage, ChatMessageAudioEntry, ChatMessageImageEntry } from "../types/app";

const MEDIA_REF_PREFIX = "@media:";
const DOWNLOAD_REF_PREFIX = "@download:";
/** 远程入站图片未下载时，后端把原始 URL 存在 bytesBase64 里并带此前缀 */
const REMOTE_MEDIA_REF_PREFIX = "@remote:";
const IMAGE_ATTACHMENT_EXTENSIONS = new Set([
  "avif",
  "bmp",
  "gif",
  "heic",
  "heif",
  "jpg",
  "jpeg",
  "png",
  "svg",
  "webp",
]);

function isStoredImageRef(value: string): boolean {
  return value.startsWith(MEDIA_REF_PREFIX) || value.startsWith(DOWNLOAD_REF_PREFIX);
}

function fileExtension(value: string): string {
  const name = String(value || "").trim().split(/[\\/]/).filter(Boolean).pop() || "";
  const index = name.lastIndexOf(".");
  return index >= 0 ? name.slice(index + 1).trim().toLowerCase() : "";
}

function isImageAttachmentFile(fileName: string, relativePath: string, mime?: string): boolean {
  const normalizedMime = String(mime || "").trim().toLowerCase();
  if (normalizedMime.startsWith("image/")) return true;
  return IMAGE_ATTACHMENT_EXTENSIONS.has(fileExtension(fileName || relativePath));
}

export function stripHiddenExtraBlocks(text: string): string {
  return (text || "")
    .replace(/<memory_board>[\s\S]*?<\/memory_board>/g, "")
    .replace(/\[MEMORY BOARD\][\s\S]*$/g, "")
    .trim();
}

export function messageText(msg: ChatMessage): string {
  const visible = msg.parts
    .filter((p) => p.type === "text")
    .map((p) => p.text)
    .join("\n");
  return stripHiddenExtraBlocks(visible);
}

export function extractMessageImages(msg?: ChatMessage): ChatMessageImageEntry[] {
  if (!msg) return [];
  const entries: ChatMessageImageEntry[] = [];
  msg.parts.forEach((part, partIndex) => {
    if (part.type === "attachment") {
      const mime = String(part.mime || "").trim();
      if (!mime.toLowerCase().startsWith("image/")) return;
      entries.push({
        mime,
        mediaRef: String(part.path || "").trim() || undefined,
        name: String(part.name || "").trim() || undefined,
        partIndex,
      });
      return;
    }
    if (part.type !== "image") return;
    const rawPart = part as unknown as { mime?: string; bytesBase64?: string; bytes_base64?: string; name?: string };
    const mime = String(rawPart.mime || "image/webp").trim() || "image/webp";
    const raw = String(rawPart.bytesBase64 || rawPart.bytes_base64 || "").trim();
    const name = String(rawPart.name || "").trim() || undefined;
    if (raw.startsWith(REMOTE_MEDIA_REF_PREFIX)) {
      // 未下载的远程媒体：单独带出 URL，不当成本地 mediaRef，也不塞进 bytesBase64
      entries.push({
        mime,
        name,
        remoteMediaUrl: raw.slice(REMOTE_MEDIA_REF_PREFIX.length).trim() || undefined,
        partIndex,
      });
      return;
    }
    const storedRef = isStoredImageRef(raw);
    entries.push({
      mime,
      bytesBase64: raw && !storedRef ? raw : undefined,
      mediaRef: storedRef ? raw : undefined,
      name,
      partIndex,
    });
  });
  return entries.filter((entry) => !!entry.bytesBase64 || !!entry.mediaRef || !!entry.remoteMediaUrl);
}

export function extractMessageAudios(msg?: ChatMessage): ChatMessageAudioEntry[] {
  if (!msg) return [];
  const entries: ChatMessageAudioEntry[] = [];
  msg.parts.forEach((part, partIndex) => {
    if (part.type === "attachment") {
      const mime = String(part.mime || "").trim();
      if (!mime.toLowerCase().startsWith("audio/")) return;
      entries.push({
        mime,
        mediaRef: String(part.path || "").trim() || undefined,
        name: String(part.name || "").trim() || undefined,
        partIndex,
      });
      return;
    }
    if (part.type !== "audio") return;
    const rawPart = part as unknown as { mime?: string; bytesBase64?: string; bytes_base64?: string; name?: string };
    const mime = String(rawPart.mime || "audio/webm").trim() || "audio/webm";
    const raw = String(rawPart.bytesBase64 || rawPart.bytes_base64 || "").trim();
    const name = String(rawPart.name || "").trim() || undefined;
    if (raw.startsWith(REMOTE_MEDIA_REF_PREFIX)) {
      // 未下载的远程语音：只带出 URL。绝不留在 bytesBase64 里，否则会被拼成坏 data URI
      entries.push({
        mime,
        name,
        remoteMediaUrl: raw.slice(REMOTE_MEDIA_REF_PREFIX.length).trim() || undefined,
        partIndex,
      });
      return;
    }
    entries.push({ mime, bytesBase64: raw, name, partIndex });
  });
  return entries.filter((entry) => !!entry.bytesBase64 || !!entry.mediaRef || !!entry.remoteMediaUrl);
}

export function extractMessageAttachmentFiles(
  msg?: ChatMessage,
): Array<{ fileName: string; path: string; mime?: string }> {
  if (!msg) return [];
  const out: Array<{ fileName: string; path: string; mime?: string }> = [];
  const seen = new Set<string>();
  const hasVisibleImages = extractMessageImages(msg).length > 0;
  for (const part of msg.parts) {
    if (part.type !== "attachment") continue;
    const path = String(part.path || "").trim().replace(/\\/g, "/");
    const mime = String(part.mime || "").trim();
    const normalizedMime = mime.toLowerCase();
    if (!path || normalizedMime.startsWith("image/") || normalizedMime.startsWith("audio/")) continue;
    const fileName = String(part.name || "").trim() || path.split("/").pop() || "attachment";
    const key = `${fileName}::${path}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ fileName, path, mime: mime || undefined });
  }
  const metaAttachments = Array.isArray((msg.providerMeta as { attachments?: unknown } | undefined)?.attachments)
    ? ((msg.providerMeta as { attachments?: Array<{ fileName?: unknown; relativePath?: unknown; mime?: unknown }> }).attachments || [])
    : [];
  for (const item of metaAttachments) {
    const fileName = String(item?.fileName || "").trim();
    const relativePath = String(item?.relativePath || "").trim().replace(/\\/g, "/");
    const mime = String(item?.mime || "").trim();
    if (!fileName || !relativePath) continue;
    if (hasVisibleImages && isImageAttachmentFile(fileName, relativePath, mime)) continue;
    const key = `${fileName}::${relativePath}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ fileName, path: relativePath, mime: mime || undefined });
  }
  if (!Array.isArray(msg.extraTextBlocks)) return out;
  for (const raw of msg.extraTextBlocks) {
    const text = String(raw || "").trim();
    if (!text) continue;
    const fileMatch = text.match(/用户本次上传了一个附件：([^\n\r]+)/);
    const pathMatch = text.match(/路径：([^\n\r）)]+)(?:）|\)|$)/);
    const fileName = String(fileMatch?.[1] || "").trim();
    const relativePath = String(pathMatch?.[1] || "").trim().replace(/\\/g, "/");
    if (!fileName || !relativePath) continue;
    if (hasVisibleImages && isImageAttachmentFile(fileName, relativePath)) continue;
    const key = `${fileName}::${relativePath}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ fileName, path: relativePath });
  }
  return out;
}

export function estimateTextTokens(text: string): number {
  let zh = 0;
  let other = 0;
  for (const ch of text || "") {
    if (/\s/.test(ch)) continue;
    if (/[\u3400-\u9fff\uf900-\ufaff]/.test(ch)) zh += 1;
    else other += 1;
  }
  return zh * 0.6 + other * 0.3;
}

export function estimateConversationTokens(messages: ChatMessage[]): number {
  let total = 0;
  for (const m of messages) {
    total += 12;
    for (const p of m.parts || []) {
      if (p.type === "text") total += estimateTextTokens((p as { text?: string }).text || "");
      else if (p.type === "image" || (p.type === "attachment" && p.mime.startsWith("image/"))) total += 280;
      else if (p.type === "audio" || (p.type === "attachment" && p.mime.startsWith("audio/"))) total += 320;
    }
  }
  return Math.ceil(total);
}
