import { computed, type Ref } from "vue";
import type { ChatMessageBlock } from "../../../types/app";
import {
  type ChatRenderItem,
  buildChatRenderTimeline,
  isRightAlignedMessage,
  estimateMessageBlockHeight,
  blockSizeDependencies,
} from "../utils/chat-render";
import { stableRenderIdFromBlock } from "../utils/stable-render-id";

interface UseChatVirtualListOptions {
  messageBlocks: Ref<ChatMessageBlock[]>;
  markdownIsDark: Ref<boolean>;
  playingAudioId: Ref<string>;
  userAlias: Ref<string>;
  userAvatarUrl: Ref<string>;
  personaNameMap: Ref<Record<string, string>>;
  personaAvatarUrlMap: Ref<Record<string, string>>;
  chatting: Ref<boolean>;
  conversationBusy: Ref<boolean>;
  frozen: Ref<boolean>;
  messageSelectionModeEnabled: Ref<boolean>;
  selectedMessageRenderIdSet: Ref<Set<string>>;
  systemNotificationMode?: Ref<boolean>;
  canRegenerateBlock: (block: ChatMessageBlock, blockIndex: number) => boolean;
  canConfirmPlan: (block: ChatMessageBlock) => boolean;
}

// ==================== blockRenderId ====================

// 注意：ephemeral map 由调用方（composable 实例）持有，避免多实例共享
export function blockRenderId(block: ChatMessageBlock, ephemeralMap?: WeakMap<ChatMessageBlock, string>, ephemeralSeqRef?: { value: number }): string {
  const stableRenderId = stableRenderIdFromBlock(block);
  if (stableRenderId) {
    if (block.isExtraTextBlock) return `${stableRenderId}::extra`;
    if (typeof block.segmentIndex === "number" && block.segmentIndex > 0) {
      return `${stableRenderId}::seg:${block.segmentIndex}`;
    }
    return stableRenderId;
  }
  const rawId = String(block.id || "").trim();
  if (rawId) return rawId;
  const sourceMessageId = String(block.sourceMessageId || "").trim();
  if (sourceMessageId) {
    if (block.isExtraTextBlock) return `${sourceMessageId}::extra`;
    if (typeof block.segmentIndex === "number" && block.segmentIndex > 0) {
      return `${sourceMessageId}::seg:${block.segmentIndex}`;
    }
    return sourceMessageId;
  }
  const createdAt = String(block.createdAt || "").trim();
  const speakerAgentId = String(block.speakerAgentId || "").trim();
  const role = String(block.role || "").trim();
  const textPreview = String(block.text || "").trim().slice(0, 64);
  if (createdAt || speakerAgentId || role || textPreview) {
    return ["block-stable", role || "no-role", speakerAgentId || "no-speaker", createdAt || "no-time", block.isExtraTextBlock ? "extra" : "base", textPreview || "no-text"].join(":");
  }
  if (!ephemeralMap || !ephemeralSeqRef) return `block-ephemeral-unknown`;
  const cached = ephemeralMap.get(block);
  if (cached) return cached;
  ephemeralSeqRef.value += 1;
  const nextId = `block-ephemeral-${ephemeralSeqRef.value}`;
  ephemeralMap.set(block, nextId);
  return nextId;
}

/** 聚合消息级选择键：同一条聚合消息拆分出的多个气泡共享同一选择键。 */
export function blockSelectionKey(block: ChatMessageBlock): string {
  const stableRenderId = stableRenderIdFromBlock(block);
  if (stableRenderId) return block.isExtraTextBlock ? `${stableRenderId}::extra` : stableRenderId;
  const sourceMessageId = String(block.sourceMessageId || block.id || "").trim();
  if (sourceMessageId) return block.isExtraTextBlock ? `${sourceMessageId}::extra` : sourceMessageId;
  return blockRenderId(block);
}

// ==================== 高度估算 ====================

export function estimateChatRenderItemHeight(item: ChatRenderItem): number {
  if (item.kind === "compaction" || item.kind === "plan_started" || item.kind === "chapter_divider") return 44;
  if (item.kind === "system_notice") return 34;
  return estimateMessageBlockHeight(item.block, isRightAlignedMessage(item.block)) + 8;
}

export function virtualItemSizeDependencies(item: ChatRenderItem): unknown[] {
  if (item.kind === "compaction" || item.kind === "plan_started") return [item.id, item.kind];
  if (item.kind === "chapter_divider") return [item.id, item.kind, item.chapter.title, item.chapter.summary || ""];
  if (item.kind === "system_notice") return [item.id, item.kind, String(item.block.text || ""), String(item.block.createdAt || "")];
  return [item.id, ...blockSizeDependencies(item.block)];
}

// ==================== composable ====================

export function useChatVirtualList(options: UseChatVirtualListOptions) {
  const {
    messageBlocks, markdownIsDark, playingAudioId, userAlias, userAvatarUrl,
    personaNameMap, personaAvatarUrlMap, chatting, conversationBusy, frozen,
    messageSelectionModeEnabled, selectedMessageRenderIdSet, systemNotificationMode,
    canRegenerateBlock, canConfirmPlan,
  } = options;

  // 实例级 ephemeral map，避免多 ChatView 实例共享
  const ephemeralMap = new WeakMap<ChatMessageBlock, string>();
  const ephemeralSeq = { value: 0 };
  const rid = (block: ChatMessageBlock) => blockRenderId(block, ephemeralMap, ephemeralSeq);

  const chatRenderItems = computed<ChatRenderItem[]>(() => {
    return buildChatRenderTimeline(messageBlocks.value, rid, {
      systemNotificationMode: !!systemNotificationMode?.value,
    });
  });

  function messageMemoKey(block: ChatMessageBlock, renderId: string, blockIndex: number, compactWithPrevious = false) {
    const selectionKey = blockSelectionKey(block);
    const selected = selectedMessageRenderIdSet.value.has(selectionKey) || selectedMessageRenderIdSet.value.has(renderId);
    const canRegenerate = canRegenerateBlock(block, blockIndex);
    const canConfirm = canConfirmPlan(block);
    const requiresInteractionState = canRegenerate || canConfirm;
    return [
      block, markdownIsDark.value, playingAudioId.value,
      ...blockSizeDependencies(block),
      userAlias.value, userAvatarUrl.value, personaNameMap.value, personaAvatarUrlMap.value,
      conversationBusy.value, messageSelectionModeEnabled.value, selected,
      canRegenerate, canConfirm,
      compactWithPrevious,
      requiresInteractionState ? chatting.value : false,
      requiresInteractionState ? conversationBusy.value : false,
      requiresInteractionState ? frozen.value : false,
    ];
  }

  return { chatRenderItems, messageMemoKey };
}
