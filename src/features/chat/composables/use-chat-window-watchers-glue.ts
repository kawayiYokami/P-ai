import { watch } from "vue";
import {
  isConversationIdInForegroundCandidates,
  writeLastActiveConversationId,
} from "../utils/last-active-conversation";

export function useChatWindowWatchersGlue(bindings: Record<string, any>) {
  watch(
    () => bindings.viewMode.value,
    () => {
      bindings.scheduleChatWindowActiveStateSync("viewmode_changed");
      // 视图晚就绪/传输还没好时靠它补一次；已同步则空转，桌面无感。
      bindings.scheduleChatWindowActiveStateRecheck?.("viewmode_changed_recheck");
    },
  );

  watch(
    () => bindings.currentChatConversationId.value,
    (conversationId) => {
      bindings.handleGoalConversationChanged();
      const cid = String(conversationId || "").trim();
      if (!cid) return;
      if (bindings.viewMode.value !== "chat") return;
      // 远程联系人会话不在本地未归档列表里，只认本地列表会让它永远记不成「上次活动会话」。
      if (!isConversationIdInForegroundCandidates(
        cid,
        bindings.unarchivedConversations.value,
        bindings.remoteImContactConversations?.value,
      )) return;
      writeLastActiveConversationId(cid);
    },
    { immediate: true },
  );

  watch(
    () => ({
      apiId: bindings.currentForegroundApiConfigId.value,
      imageEnabled: !!bindings.currentForegroundApiConfig.value?.enableImage,
      visionEnabled: bindings.hasVisionFallback.value,
    }),
    () => {
      bindings.clearMatchingConversationChatErrors((text: string) =>
        text.includes("不支持图片附件") || text.includes("PDF 附件"),
      );
    },
  );

  watch(
    () => ({
      mode: bindings.viewMode.value,
      apiId: bindings.currentForegroundApiConfigId.value,
      agentId: bindings.currentForegroundAgentId.value,
      conversationId: bindings.currentChatConversationId.value,
      conversationIds: bindings.unarchivedConversations.value
        .map((item: any) => String(item.conversationId || "").trim())
        .join("|"),
    }),
    ({ mode }) => {
      if (mode !== "chat" || !bindings.startupDataReady.value) return;
      void bindings.refreshChatWorkspaceState();
    },
    { immediate: true },
  );

  watch(
    () => ({
      mode: bindings.viewMode.value,
      workspaceName: bindings.chatWorkspaceName.value,
      workspaceRootPath: bindings.chatWorkspaceRootPath?.value,
    }),
    ({ mode }) => {
      if (mode !== "chat") return;
      bindings.syncCurrentConversationWorkspaceLabel();
    },
  );

  watch(
    () => bindings.viewMode.value,
    (mode) => {
      if (mode !== "chat") return;
      bindings.handleWindowFocusForMicPrewarm();
    },
  );

  watch(
    () => ({ uiFont: bindings.config.uiFont, codeFont: bindings.config.codeFont, uiLanguage: bindings.config.uiLanguage }),
    ({ uiFont, codeFont, uiLanguage }) => {
      bindings.applyUiFont(uiFont, uiLanguage);
      bindings.applyCodeFont(codeFont);
    },
    { immediate: true },
  );
}
