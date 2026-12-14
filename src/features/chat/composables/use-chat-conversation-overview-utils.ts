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

  return {
    sortUnarchivedConversationOverviewItems,
    unarchivedConversationActivityAt,
  };
}
