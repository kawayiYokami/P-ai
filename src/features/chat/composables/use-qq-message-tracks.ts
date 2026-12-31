import { computed, ref, watch, type ComputedRef } from "vue";
import type { ChatConversationOverviewItem, ChatMessage } from "../../../types/app";

export function useQqMessageTracks(summary: ComputedRef<ChatConversationOverviewItem | null>) {
  const contact = computed(() => {
    const item = summary.value;
    return item?.kind === "remote_im_contact" && item.remotePlatform === "qq_official" ? item : null;
  });
  const qqLocalGuild = computed(() => contact.value?.remoteContactType === "guild");
  const qqRemoteOnly = computed(() => !!contact.value && !qqLocalGuild.value);
  const qqHistoryContactId = computed(() => qqLocalGuild.value || contact.value?.remoteContactType === "group"
    ? contact.value?.remoteContactId?.trim() || "" : "");
  // null = 主会话，空串 = 最新一页；历史定位只认本地消息 id。
  const qqHistoryAnchor = ref<string | null>(null);
  const qqHistoryOpen = computed(() => !!qqHistoryContactId.value && qqHistoryAnchor.value !== null);
  const qqSendBlocked = computed(() => qqHistoryOpen.value || qqRemoteOnly.value);
  watch([qqHistoryContactId, () => contact.value?.conversationId], () => {
    qqHistoryAnchor.value = null;
  }, { flush: "sync" });
  return { qqLocalGuild, qqRemoteOnly, qqHistoryContactId, qqHistoryAnchor, qqHistoryOpen, qqSendBlocked };
}

export function qqSourceLabel(meta: ChatMessage["providerMeta"], member: string) {
  // channelId 是 QQ 板块；origin.channel_id 是机器人通道，不能冒充来源。
  const board = String(meta?.boardId || (meta?.guildId && meta.channelId) || "").trim();
  return board ? `#${board} · ${member}` : member;
}
