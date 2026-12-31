import { computed } from "vue";
import type { ChatConversationOverviewItem, ChildConversationSummary } from "../../../types/app";
import { conversationRuntimeBusy } from "../utils/conversation-item-display";

export function useChatConversationItemsDerivedState(bindings: Record<string, any>) {
  function runningChildCount(children: ChildConversationSummary[] = []) {
    const live = bindings.sideConversationRuntimeMap?.value;
    return children.filter((child) => conversationRuntimeBusy(
      live?.[child.conversationId] ?? child.runtimeState,
    )).length;
  }

  const CONVERSATION_COLORS = [
    "primary",
    "warning",
    "secondary",
    "error",
    "accent",
    "info",
    "success",
    "neutral",
  ] as const;

  const chatUnarchivedConversationItems = computed(() => {
    const trimmingConversationId = String(bindings.trimmingConversationId?.value || "").trim();
    const compactingConversationId = String(bindings.compactingConversationId?.value || "").trim();
    const items = bindings.unarchivedConversations.value
      .map((item: any) => {
        const conversationId = String(item.conversationId || "").trim();
        const isSystemNotificationConversation =
          !!item.isSystemNotificationConversation || !!item.isMainConversation;
        // 来源判定跟后端 conversation_kind 走：ACP 会话的 kind 落成 acp，与 IM 私聊同级。
        const isAcpConversation = String(item.conversationKind || "").trim() === "acp";
        const localRuntimeState = conversationId && conversationId === trimmingConversationId
          ? "archiving"
          : conversationId && conversationId === compactingConversationId
            ? "compacting"
            : "";
        return {
        conversationId: item.conversationId,
        title: item.title,
        summaryTitle: item.summaryTitle,
        kind: isAcpConversation ? ("acp_session" as const) : ("local_unarchived" as const),
        // 会话语义类型（chat / side_chat / system_notification / delegate / remote_im_contact / acp），
        // 不是上面的列表来源 kind。状态标记按它做白名单判定；投影是逐字段重建，不在这里列出就等于丢。
        conversationKind: String(item.conversationKind || "").trim() || undefined,
        messageCount: Number(item.messageCount || 0),
        bodyMessageCount: Number(item.bodyMessageCount ?? item.messageCount ?? 0),
        bodyTextLength: Number(item.bodyTextLength || 0),
        hasAssistantReply: item.hasAssistantReply !== false,
        unreadCount: Number(item.unreadCount || 0),
        // 待答问题数：随概览项下发，0 不渲染。逐字段重建的投影不列出这个字段就等于丢掉。
        questionCount: Number(item.questionCount || 0),
        automationCount: item.automationCount ?? 0,
        agentId: String(item.agentId || "").trim(),
        parentConversationId: String(item.parentConversationId || "").trim() || undefined,
        forkMessageCursor: String(item.forkMessageCursor || "").trim() || undefined,
        workspaceLabel: String(item.workspaceLabel || "").trim() || "默认会话目录",
        workspaceRootPath: String(item.workspaceRootPath || "").trim() || undefined,
        isActive: !!item.isActive,
        isSystemNotificationConversation,
        isPinned: !!item.isPinned,
        isDraft: !!item.isDraft,
        pinIndex: Number.isFinite(Number(item.pinIndex)) ? Number(item.pinIndex) : undefined,
        runningChildCount: runningChildCount(item.childConversations),
        runningDelegateCount: item.runningDelegateCount ?? 0,
        runtimeState: localRuntimeState || item.runtimeState,
        currentTodo: String(item.currentTodo || "").trim(),
        autoPushRemoteContactId: String(item.autoPushRemoteContactId || "").trim() || undefined,
        currentTodos: Array.isArray(item.currentTodos) ? item.currentTodos : [],
        detachedWindowOpen: !!item.detachedWindowOpen,
        detachedWindowLabel: String(item.detachedWindowLabel || "").trim() || undefined,
        updatedAt: item.lastMessageAt || item.updatedAt || "",
        lastMessageAt: item.lastMessageAt || item.updatedAt || "",
        previewMessages: Array.isArray(item.previewMessages) ? item.previewMessages : [],
        chapters: Array.isArray(item.chapters) ? item.chapters : [],
        // 会话记录的外部模型与档位：逐字段重建的投影不列出就等于丢掉，
        // 主聊天窗口的模型行会因此永远回落到人格默认值（写会话、读人格的错位）。
        externalModel: String(item.externalModel || "").trim() || undefined,
        externalThinkingLevel: String(item.externalThinkingLevel || "").trim() || undefined,
        externalBindingPresent: !!item.externalBindingPresent,
        backgroundStatus:
          bindings.backgroundConversationBadgeMap.value[String(item.conversationId || "").trim()] || undefined,
        };
      });

    const usedIndices = new Set<number>();
    return items.map((item: any) => {
      let colorIdx = 0;
      for (let i = 0; i < 8; i++) {
        if (!usedIndices.has(i)) {
          colorIdx = i;
          usedIndices.add(i);
          break;
        }
      }
      return {
        ...item,
        color: CONVERSATION_COLORS[colorIdx],
        canCreateNew: items.length < 8,
      };
    });
  });

  const chatRemoteImConversationItems = computed<ChatConversationOverviewItem[]>(() =>
    bindings.remoteImContactConversations.value.map((item: any) => ({
      conversationId: String(item.conversationId || "").trim(),
      title: String(item.title || "").trim() || String(item.contactDisplayName || "").trim(),
      kind: "remote_im_contact",
      remoteContactId: String(item.contactId || "").trim(),
      remoteContactDisplayName: String(item.contactDisplayName || "").trim(),
      remotePlatform: String(item.platform || "").trim() || undefined,
      remoteContactType: String(item.remoteContactType || "").trim() || undefined,
      teamMemberCount: Number(item.teamMemberCount || 0),
      runningDelegateCount: item.runningDelegateCount ?? 0,
      runningChildCount: runningChildCount(item.childConversations),
      teamMembers: Array.isArray(item.teamMembers) ? item.teamMembers : [],
      channelId: String(item.channelId || item.channel_id || "").trim() || undefined,
      channelName: String(item.channelName || item.channel_name || "").trim() || undefined,
      messageCount: Number(item.messageCount || 0),
      automationCount: item.automationCount ?? 0,
      agentId: String(item.boundAgentId || "").trim() || undefined,
      runtimeState: String(item.runtimeState || "").trim() || undefined,
      // 远程概览项的 lastMessageAt 后端取的是「最后一次 assistant 外发」，入站更晚时会偏旧；
      // updatedAt 才是这条会话最后一次写入的时间，不能像本地项那样被 lastMessageAt 顶掉。
      updatedAt: item.updatedAt || item.lastMessageAt || "",
      lastMessageAt: item.lastMessageAt || item.updatedAt || "",
      previewMessages: Array.isArray(item.previewMessages) ? item.previewMessages : [],
    })),
  );

  const chatConversationItems = computed<ChatConversationOverviewItem[]>(() => ([
    ...chatUnarchivedConversationItems.value,
    ...chatRemoteImConversationItems.value,
  ]));

  return {
    CONVERSATION_COLORS,
    chatUnarchivedConversationItems,
    chatRemoteImConversationItems,
    chatConversationItems,
  };
}
