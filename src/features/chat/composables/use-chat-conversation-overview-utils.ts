export function useChatConversationOverviewUtils() {
  function unarchivedConversationActivityAt(item: Record<string, any>): string {
    return String(item.lastMessageAt || item.updatedAt || "").trim();
  }

  function sortUnarchivedConversationOverviewItems(items: any[]): any[] {
    return [...items].sort((a, b) => {
      if (!!a.isSystemNotificationConversation !== !!b.isSystemNotificationConversation) {
        return Number(!!b.isSystemNotificationConversation) - Number(!!a.isSystemNotificationConversation);
      }
      const aActivity = unarchivedConversationActivityAt(a);
      const bActivity = unarchivedConversationActivityAt(b);
      return bActivity.localeCompare(aActivity) || String(a.conversationId || "").localeCompare(String(b.conversationId || ""));
    });
  }

  function isNewerOverviewServerTime(serverTime: unknown, lastSyncedAt: unknown): boolean {
    const next = String(serverTime || "").trim();
    if (!next) return true;
    const previous = String(lastSyncedAt || "").trim();
    if (!previous) return true;
    const nextMs = Date.parse(next);
    const previousMs = Date.parse(previous);
    if (Number.isFinite(nextMs) && Number.isFinite(previousMs)) {
      return nextMs > previousMs;
    }
    return next > previous;
  }

  return {
    sortUnarchivedConversationOverviewItems,
    unarchivedConversationActivityAt,
    isNewerOverviewServerTime,
  };
}
