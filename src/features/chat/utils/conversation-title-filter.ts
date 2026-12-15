import type {
  ChatConversationOverviewItem,
  ConversationPreviewMessage,
} from "../../../types/app";
import {
  stripPreviewMarkdown,
  stripToolcallMarkers,
} from "../../../utils/chat-message-semantics";
import { resolveConversationDisplayTitle } from "./conversation-title";

export type ConversationTitleSearchLabels = {
  locale: string;
  untitledLabel: string;
  systemNotificationLabel: string;
  noPreviewLabel: string;
  previewPdfLabel: string;
  previewImageLabel: string;
  previewAudioLabel: string;
  previewAttachmentLabel: string;
};

function previewText(preview: ConversationPreviewMessage, labels: ConversationTitleSearchLabels): string {
  const text = stripPreviewMarkdown(stripToolcallMarkers(preview.textPreview || ""));
  if (text) return text;
  if (preview.hasPdf) return labels.previewPdfLabel;
  if (preview.hasImage) return labels.previewImageLabel;
  if (preview.hasAudio) return labels.previewAudioLabel;
  if (preview.hasAttachment) return labels.previewAttachmentLabel;
  return labels.noPreviewLabel;
}

/**
 * 侧栏旧「过滤会话」的匹配口径：显示标题或最近两条预览消息包含关键词即命中。
 * 关键词需由调用方 trim + 小写化后传入。
 */
export function conversationMatchesTitleSearch(
  item: ChatConversationOverviewItem,
  normalizedQuery: string,
  labels: ConversationTitleSearchLabels,
): boolean {
  if (!normalizedQuery) return true;
  const title = resolveConversationDisplayTitle(item, {
    locale: labels.locale,
    untitledLabel: labels.untitledLabel,
    systemNotificationLabel: labels.systemNotificationLabel,
  }).toLocaleLowerCase();
  if (title.includes(normalizedQuery)) return true;
  const previews = Array.isArray(item.previewMessages) ? item.previewMessages : [];
  const previewBlock = previews
    .slice(-2)
    .map((preview) => previewText(preview, labels).toLocaleLowerCase())
    .join("\n");
  return previewBlock.includes(normalizedQuery);
}
