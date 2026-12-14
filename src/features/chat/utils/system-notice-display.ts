import type { ChatMessageBlock } from "../../../types/app";

const SYSTEM_NOTICE_KIND_I18N_KEYS: Record<string, string> = {
  timer_trigger: "chat.systemNotice.kinds.timerTrigger",
  team_notice: "chat.systemNotice.kinds.teamNotice",
  browser_instance_notice: "chat.systemNotice.kinds.browserNotice",
  discussion_notice: "chat.systemNotice.kinds.discussionNotice",
  goal_continue: "chat.systemNotice.kinds.goalContinue",
  activation_event: "chat.systemNotice.kinds.activationEvent",
  unexpected_exit_recovery: "chat.systemNotice.kinds.unexpectedExitRecovery",
  session_notification: "chat.systemNotice.kinds.sessionNotification",
};

/** 从系统消息块的 providerMeta 提取语义类别（`messageKind` / `message_meta.kind`）。 */
export function resolveSystemNoticeKind(block: ChatMessageBlock): string {
  const providerMeta = (block.providerMeta || {}) as Record<string, unknown>;
  const messageMeta = (
    providerMeta.message_meta
    || providerMeta.messageMeta
    || {}
  ) as Record<string, unknown>;
  return String(providerMeta.messageKind || messageMeta.kind || "").trim();
}

/** 将系统消息语义类别映射到面向用户的多语言标签键。 */
export function systemNoticeKindI18nKey(kind: string): string {
  const normalized = String(kind || "").trim();
  return SYSTEM_NOTICE_KIND_I18N_KEYS[normalized] || "chat.systemNotice.kinds.default";
}

/** 将系统消息正文整理成单行摘要，供极简折叠行展示。 */
export function formatSystemNoticePreview(block: ChatMessageBlock): string {
  const raw = String(block.text || "").trim();
  if (raw) {
    const plain = raw
      .replace(/<\/?(?:details|summary)\b[^>]*>/gi, " ")
      .replace(/!\[([^\]]*)\]\([^)]+\)/g, "$1")
      .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
      .replace(/^\s{0,3}#{1,6}\s+/gm, "")
      .replace(/^\s{0,3}>\s?/gm, "")
      .replace(/[*_`~]/g, "")
      .replace(/\s+/g, " ")
      .trim();
    if (plain) return plain;
  }
  const fileNames = (block.attachmentFiles || [])
    .map((item) => String(item.fileName || "").trim())
    .filter(Boolean);
  if (fileNames.length > 0) return fileNames.join(", ");
  return "";
}
