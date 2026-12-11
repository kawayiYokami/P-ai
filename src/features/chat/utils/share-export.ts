import { i18n } from "../../../i18n";
import { readTransportChatImage } from "../../../services/tauri-api";
import type { ChatMessageBlock } from "../../../types/app";
import { stripToolcallMarkers } from "../../../utils/chat-message-semantics";

const t = i18n.global.t;

export type ShareRenderableEntry = {
  id: string;
  align: "left" | "right";
  displayName: string;
  avatarSrc: string;
  createdAtText: string;
  text: string;
  toolCalls: Array<{ name: string; argsText: string; status?: string }>;
  images: Array<{ src: string; alt: string }>;
  attachmentNames: string[];
  audioCount: number;
  remoteContactLabel: string;
};

type PrepareShareEntriesOptions = {
  blocks: ChatMessageBlock[];
  userAlias: string;
  userAvatarUrl: string;
  personaNameMap: Record<string, string>;
  personaAvatarUrlMap: Record<string, string>;
  trigger?: string;
};

export async function prepareShareEntries(
  options: PrepareShareEntriesOptions,
): Promise<ShareRenderableEntry[]> {
  const startedAt = performance.now();
  const entries = await Promise.all(
    options.blocks.map(async (block, index): Promise<ShareRenderableEntry> => ({
      id: String(block.id || block.sourceMessageId || `share-${index}`).trim() || `share-${index}`,
      align: isOwnShareBlock(block) ? "right" : "left",
      displayName: shareDisplayName(block, options.userAlias, options.personaNameMap),
      avatarSrc: shareAvatarSrc(block, options.userAvatarUrl, options.personaAvatarUrlMap),
      createdAtText: formatShareTime(block.createdAt),
      text: stripToolcallMarkers(block.text || ""),
      toolCalls: Array.isArray(block.toolCalls)
        ? block.toolCalls.map((call) => ({
          name: String(call?.name || "").trim(),
          argsText: String(call?.argsText || "").trim(),
          status: String(call?.status || "").trim() || undefined,
        })).filter((call) => !!call.name || !!call.argsText)
        : [],
      images: await Promise.allSettled(
        (Array.isArray(block.images) ? block.images : []).map(async (image, imageIndex) => {
          try {
            const src = await resolveShareImageSrc(image);
            if (!src) return null;
            return {
              src,
              alt: `image-${index + 1}-${imageIndex + 1}`,
            };
          } catch (error) {
            console.warn("[分享导出] 图片资源解析失败，已跳过", {
              fn: "prepareShareEntries",
              trigger: options.trigger || "unknown",
              blockId: block.id || block.sourceMessageId || `share-${index}`,
              imageIndex,
              error: String(error),
            });
            return null;
          }
        }),
      ).then((results) => results
        .map((result) => (result.status === "fulfilled" ? result.value : null))
        .filter((item): item is { src: string; alt: string } => !!item?.src)),
      attachmentNames: Array.isArray(block.attachmentFiles)
        ? block.attachmentFiles
          .map((item) => String(item?.fileName || "").trim())
          .filter((item) => !!item)
        : [],
      audioCount: Array.isArray(block.audios) ? block.audios.length : 0,
      remoteContactLabel: block.remoteImOrigin
        ? String(block.remoteImOrigin.senderName || block.remoteImOrigin.remoteContactName || "").trim()
        : "",
    })),
  );
  console.info("[分享导出] 消息条目准备完成", {
    task: "prepareShareEntries",
    trigger: options.trigger || "unknown",
    inputCount: options.blocks.length,
    outputCount: entries.length,
    durationMs: Math.round(performance.now() - startedAt),
  });
  return entries;
}

async function resolveShareImageSrc(image: {
  mime: string;
  bytesBase64?: string;
  mediaRef?: string;
}): Promise<string> {
  const mime = String(image.mime || "").trim() || "image/png";
  const bytesBase64 = String(image.bytesBase64 || "").trim();
  if (bytesBase64) {
    return `data:${mime};base64,${bytesBase64}`;
  }
  const mediaRef = String(image.mediaRef || "").trim();
  if (!mediaRef) return "";
  try {
    const legacyMarker = mediaRef.startsWith("@media:") || mediaRef.startsWith("@download:");
    const result = await readTransportChatImage({
      ...(legacyMarker ? { mediaRef } : { path: mediaRef }),
      mime,
      original: true,
    });
    return String(result?.dataUrl || "").trim();
  } catch (error) {
    console.warn("[分享导出] 读取图片数据失败，已跳过", {
      fn: "resolveShareImageSrc",
      mediaRef,
      mime,
      error: String(error),
    });
    return "";
  }
}

function shareDisplayName(
  block: ChatMessageBlock,
  userAlias: string,
  personaNameMap: Record<string, string>,
): string {
  if (block.remoteImOrigin) {
    return String(
      block.remoteImOrigin.senderName
      || block.remoteImOrigin.remoteContactName
      || t('chat.shareExport.contact'),
    ).trim();
  }
  const speakerAgentId = String(block.speakerAgentId || "").trim();
  if (!speakerAgentId || speakerAgentId === "user-persona" || block.role === "user") {
    return String(userAlias || t('chat.shareExport.user')).trim() || t('chat.shareExport.user');
  }
  const mapped = String(personaNameMap[speakerAgentId] || "").trim();
  if (mapped) return mapped;
  return speakerAgentId || String(block.role || "assistant").trim() || "assistant";
}

function isOwnShareBlock(block: ChatMessageBlock): boolean {
  // 远程会话的消息一律在他人侧，私聊与群聊同一理
  if (block.remoteImOrigin) return false;
  if (block.role === "user") return true;
  const speakerAgentId = String(block.speakerAgentId || "").trim();
  return speakerAgentId === "user-persona";
}

function formatShareTime(input?: string): string {
  const raw = String(input || "").trim();
  if (!raw) return "";
  const date = new Date(raw);
  if (Number.isNaN(date.getTime())) return raw;
  return date.toLocaleString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function shareAvatarSrc(
  block: ChatMessageBlock,
  userAvatarUrl: string,
  personaAvatarUrlMap: Record<string, string>,
): string {
  if (block.remoteImOrigin) return "";
  const speakerAgentId = String(block.speakerAgentId || "").trim();
  if (!speakerAgentId || speakerAgentId === "user-persona" || block.role === "user") {
    return String(userAvatarUrl || "").trim();
  }
  return String(personaAvatarUrlMap[speakerAgentId] || "").trim();
}
