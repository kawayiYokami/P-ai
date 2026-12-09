import type { ChatMessageBlock, ConversationChapterMark } from "../../../types/app";
import { USER_PERSONA_ID, isSystemSpeakerId } from "../../shared/builtin-persona-ids";

/**
 * 蛇形时间线的锚点判定。
 *
 * 锚点语义是「当前会话人格之外的发言」，不是「用户发言」：队伍会话里其他队员的发言同样以
 * `role: "user"` 入库，如果拿 `role === "user"` 当用户，队员提问会被算成自己提问。
 */

export type TimelineAnchor = {
  id: string;
  userText: string;
  assistantTail: string;
  userSpeaker?: string;
  assistantSpeaker?: string;
  index: number;
  kind?: "message" | "chapter";
};

/**
 * 发言人是否当前会话人格。
 * `speakerAgentId` 为空且 role 为 assistant 的旧数据算当前人格；`user-persona` 一律不算。
 */
export function isSessionPersonaBlock(block: ChatMessageBlock, sessionAgentId: string): boolean {
  const speakerId = String(block.speakerAgentId || "").trim();
  if (speakerId === USER_PERSONA_ID) return false;
  if (!speakerId) return String(block.role || "").trim() !== "user";
  const current = String(sessionAgentId || "").trim();
  return !!current && speakerId === current;
}

/**
 * 发言人是否用户：只管「这句谁说的」，用于时间线节点的名字与头像。
 * 参数只取 role 与 speakerAgentId 两个字段，标签预览卡里的摘要消息也能直接传进来——
 * 那里同样只有这两个字段，不该为此再写一份同样的判定。
 */
export function isUserBlock(block: { role?: string; speakerAgentId?: string }): boolean {
  const speakerId = String(block.speakerAgentId || "").trim();
  if (speakerId) return speakerId === USER_PERSONA_ID;
  return String(block.role || "").trim() === "user";
}

/** 该块能否成为锚点：非流式、非附加文本、非远程来源、非当前人格、非系统人格，且有实际内容。 */
export function isTimelineAnchorBlock(block: ChatMessageBlock, sessionAgentId: string): boolean {
  if (block.isStreaming || block.isExtraTextBlock || block.remoteImOrigin) return false;
  if (isSessionPersonaBlock(block, sessionAgentId)) return false;
  if (isSystemSpeakerId(block.speakerAgentId)) return false;
  const text = String(block.text || "");
  if (text.trim()) return true;
  return (block.images?.length || 0) > 0 || (block.audios?.length || 0) > 0
    || (block.attachmentFiles?.length || 0) > 0;
}

/** 取一段回复的干净文本，用作悬停预览里的回复尾段。 */
export function timelineAssistantTail(raw: string): string {
  return String(raw || "")
    .replace(/\[toolcall:[^\]\n]+\]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

/**
 * 计算全部锚点。
 *
 * `virtualIndexById` 是「消息块 id → 虚拟列表下标」，只在实际渲染出来的块上出现；
 * 拿不到下标的锚点无法跳转，直接丢弃。
 */
export function buildTimelineAnchors(
  blocks: ChatMessageBlock[],
  virtualIndexById: Map<string, number>,
  sessionAgentId: string,
  resolveSpeakerName?: (block: ChatMessageBlock) => string,
): TimelineAnchor[] {
  const anchors: TimelineAnchor[] = [];
  for (let i = 0; i < blocks.length; i++) {
    const block = blocks[i]!;
    if (!isTimelineAnchorBlock(block, sessionAgentId)) continue;
    const index = virtualIndexById.get(String(block.id || ""));
    if (index === undefined) continue;
    let assistantTail = "";
    let assistantSpeaker = "";
    for (let j = i + 1; j < blocks.length; j++) {
      const next = blocks[j]!;
      if (next.isStreaming) continue;
      // 遇到下一个非当前人格发言即收束尾段，取紧随其后的那一轮人格回复
      if (!isSessionPersonaBlock(next, sessionAgentId)) break;
      const tail = timelineAssistantTail(String(next.text || ""));
      if (tail) {
        assistantTail = tail;
        assistantSpeaker = resolveSpeakerName ? String(resolveSpeakerName(next) || "").trim() : "";
      }
    }
    const userSpeaker = resolveSpeakerName ? String(resolveSpeakerName(block) || "").trim() : "";
    anchors.push({
      id: String(block.id || `timeline-${i}`),
      // 纯附件消息 text 为空，时间线预览与无障碍标签回退到附件文件名，避免空白节点。
      userText: String(block.text || "").trim()
        || (block.attachmentFiles || []).map((item) => String(item.fileName || "").trim()).filter(Boolean).join("、"),
      assistantTail,
      userSpeaker: userSpeaker || undefined,
      assistantSpeaker: assistantSpeaker || undefined,
      index,
    });
  }
  return anchors;
}

function buildMessageBlockIndexBounds(blocks: ChatMessageBlock[]): {
  firstByMessageId: Map<string, number>;
  lastByMessageId: Map<string, number>;
} {
  const firstByMessageId = new Map<string, number>();
  const lastByMessageId = new Map<string, number>();
  blocks.forEach((block, idx) => {
    const sourceId = String(block?.sourceMessageId || "").trim();
    const blockId = String(block?.id || "").trim();
    if (sourceId) {
      if (!firstByMessageId.has(sourceId)) firstByMessageId.set(sourceId, idx);
      lastByMessageId.set(sourceId, idx);
    }
    if (blockId) {
      if (!firstByMessageId.has(blockId)) firstByMessageId.set(blockId, idx);
      lastByMessageId.set(blockId, idx);
    }
  });
  return { firstByMessageId, lastByMessageId };
}

/**
 * 合并元数据章节目录与已加载消息块里的章节标记，并严格按消息顺序重排：
 * 1) 优先按后端 `message_locator.sequence`（`messageSequence`）排序；
 * 2) 未加载的历史章节排在已加载消息之前，保持各自序；
 * 3) 已加载消息按 `messageBlocks` 下标排序，同消息多章节保持原提取顺序。
 */
export function mergeAndSortChapterMarks(
  metadataChapters: ConversationChapterMark[],
  blocks: ChatMessageBlock[],
): ConversationChapterMark[] {
  const merged: ConversationChapterMark[] = [];
  const indexById = new Map<string, number>();

  const pushOrUpdate = (raw: ConversationChapterMark, fallbackCreatedAt?: string) => {
    const id = String(raw?.id || "").trim();
    const title = String(raw?.title || "").trim();
    const messageId = String(raw?.messageId || "").trim();
    if (!id || !title || !messageId) return;
    const sequence = typeof raw?.messageSequence === "number" && Number.isFinite(raw.messageSequence)
      ? raw.messageSequence
      : undefined;
    const summary = String(raw?.summary || "").trim() || undefined;
    const createdAt = String(raw?.createdAt || fallbackCreatedAt || "").trim();
    const existingIdx = indexById.get(id);
    if (existingIdx !== undefined) {
      const existing = merged[existingIdx]!;
      if (existing.messageSequence === undefined && sequence !== undefined) {
        existing.messageSequence = sequence;
      }
      return;
    }
    indexById.set(id, merged.length);
    merged.push({
      id,
      messageId,
      title,
      summary,
      createdAt,
      ...(sequence !== undefined ? { messageSequence: sequence } : {}),
    });
  };

  for (const chapter of metadataChapters) {
    pushOrUpdate(chapter);
  }
  for (const block of blocks) {
    const blockMarks = Array.isArray(block.chapterMarks) ? block.chapterMarks : [];
    const fallbackMessageId = String(block.sourceMessageId || block.id || "").trim();
    for (const chapter of blockMarks) {
      pushOrUpdate(
        {
          ...chapter,
          messageId: String(chapter?.messageId || fallbackMessageId).trim(),
        },
        block.createdAt,
      );
    }
  }

  if (merged.length <= 1) return merged;

  const { firstByMessageId } = buildMessageBlockIndexBounds(blocks);
  const annotated = merged.map((chapter, order) => ({
    chapter,
    order,
    sequence: typeof chapter.messageSequence === "number" && Number.isFinite(chapter.messageSequence)
      ? chapter.messageSequence
      : null,
    blockIdx: firstByMessageId.get(chapter.messageId) ?? -1,
  }));

  annotated.sort((a, b) => {
    if (a.sequence !== null && b.sequence !== null && a.sequence !== b.sequence) {
      return a.sequence - b.sequence;
    }
    const aLoaded = a.blockIdx >= 0;
    const bLoaded = b.blockIdx >= 0;
    if (aLoaded !== bLoaded) {
      return aLoaded ? 1 : -1;
    }
    if (aLoaded && bLoaded && a.blockIdx !== b.blockIdx) {
      return a.blockIdx - b.blockIdx;
    }
    return a.order - b.order;
  });

  return annotated.map((item) => item.chapter);
}

/** 取已加载消息块中所有章节对应的最大块下标，避免只看最后一项导致尾部消息截断错位。 */
export function findLastLoadedChapterBlockIndex(
  chapters: ConversationChapterMark[],
  blocks: ChatMessageBlock[],
): number {
  if (chapters.length === 0 || blocks.length === 0) return -1;
  const { lastByMessageId } = buildMessageBlockIndexBounds(blocks);
  let maxBlockIndex = -1;
  for (const chapter of chapters) {
    const blockIdx = lastByMessageId.get(String(chapter.messageId || "").trim()) ?? -1;
    if (blockIdx > maxBlockIndex) {
      maxBlockIndex = blockIdx;
    }
  }
  return maxBlockIndex;
}
