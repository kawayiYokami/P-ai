import { computed, nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { emitTransportEvent, invokeTauri } from "../../../services/tauri-api";
import { useAppCore } from "../../shell/composables/use-app-core";
import { useAppTheme } from "../../shell/composables/use-app-theme";
import { normalizeUiSizeScale, useUiSizeAppearance } from "../../shell/composables/use-ui-size-appearance";
import { useGithubUpdateMethod } from "../../shell/composables/use-github-update-method";
import { usePipelineStatus } from "../../shell/composables/use-pipeline-status";
import { applyCodeFont, applyUiFont, normalizeUiFont } from "../../shell/composables/use-ui-font";
import { useMessageStoreMigrationGate } from "../../shell/composables/use-message-store-migration-gate";
import { useWindowActions } from "../../shell/composables/use-window-actions";
import { useWindowShell } from "../../shell/composables/use-window-shell";
import { searchConfigTabs } from "../../config/search/config-search";
import { useQuickModelUnavailableCard } from "../../config/composables/use-quick-model-unavailable-card";
import { useChatDialogRefs } from "./use-chat-dialog-refs";
import { useChatScrollCoordinator } from "./use-chat-scroll-coordinator";
import { useChatWindowShellDataOrchestrator } from "./use-chat-window-shell-data-orchestrator";
import { useChatWindowRuntimeOrchestrator } from "./use-chat-window-runtime-orchestrator";
import { useChatWindowContentOrchestrator } from "./use-chat-window-content-orchestrator";
import { useChatWindowWorkspaceOrchestrator } from "./use-chat-window-workspace-orchestrator";
import { useChatWindowLifecycleOrchestrator } from "./use-chat-window-lifecycle-orchestrator";
import { useChatWindowMediaOrchestrator } from "./use-chat-window-media-orchestrator";
import { useChatWindowState } from "./use-chat-window-state";
import { useChatUiStateOrchestrator } from "./use-chat-ui-state-orchestrator";
import { useChatComposerDrafts } from "./use-chat-composer-drafts";
import { extractMessageAttachmentFiles, extractMessageImages, messageText } from "../../../utils/chat-message";
import { formatI18nError } from "../../../utils/error";
import { setAssistantSpacePath } from "../../../utils/shell-workspaces";
import type { AppConfig, ChildConversationSummary } from "../../../types/app";
import { normalizeLocale } from "../../../i18n";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";
import { ensureConversationMessageIds } from "../utils/message-id";
import { useChatWindowConfigOrchestrator } from "./use-chat-window-config-orchestrator";
import { resolveSideChatSelectionAfterClose } from "./side-chat-tabs";
import {
  resolveSideConversationPanel,
  resolveSideConversationToSelect,
  sideConversationIdsOfPanel,
  type SideConversationPanel,
} from "./side-conversation-panel";
import { loadStoredChatRightPanelMode } from "./chat-ui-layout-storage";
import { rememberedSideConversationInHistory } from "./use-chat-right-panel-history";
import { useChatWindowPaneExpansion } from "./use-chat-window-pane-expansion";

type ConversationActionsBridge = {
  refreshChatUnarchivedConversations: () => Promise<void>;
  syncUnarchivedConversationOverviewChangedSinceWatermark: (reason?: string) => Promise<void>;
  freezeForegroundConversation: (reason: string) => void;
  restoreForegroundConversationProjection: (conversationId: string, reason: string) => Promise<void>;
  switchUnarchivedConversation: (conversationId: string) => Promise<void>;
  sendChatFromCurrentWindow: (overrides?: { text?: string; extraTextBlocks?: string[] }) => Promise<void>;
  deleteUnarchivedConversationFromArchives: (conversationId: string) => Promise<void>;
  applyConversationRuntimeStateUpdated: (payload: { conversationId: string; runtimeState: "idle" | "assistant_streaming" | "organizing_context" }) => void;
};

export function useChatWindowApp() {
  const { t, locale } = useI18n();
  const tr = (key: string, params?: Record<string, unknown>) => (params ? t(key, params) : t(key));
  const isMacPlatform = /Mac|iPhone|iPad|iPod/i.test(window.navigator.platform || "");
  const {
    windowReady,
    alwaysOnTop,
    maximized,
    initWindow,
    syncWindowControlsState,
    closeWindow,
    startDrag,
    toggleAlwaysOnTop,
    minimizeWindow,
    toggleMaximizeWindow: toggleMaximizeWindowBase,
  } = useWindowShell();
  const chatWindowPaneExpansion = useChatWindowPaneExpansion();
  const {
    currentTheme,
    generatedThemeControls,
    generatedThemeTokens,
    generatedThemeTokensByMode,
    themeMode,
    themeSource,
    presetLightTheme,
    presetDarkTheme,
    applyTheme,
    setThemeMode,
    setThemeSource,
    setPresetTheme,
    updateGeneratedThemeControls,
    resetGeneratedTheme,
    restoreThemeFromStorage,
  } = useAppTheme();
  const generatedLightTokens = computed(() => generatedThemeTokensByMode.value.light);
  const generatedDarkTokens = computed(() => generatedThemeTokensByMode.value.dark);
  
  const {
    BACKGROUND_CONVERSATION_CACHE_LIMIT,
    FOREGROUND_SNAPSHOT_RECENT_LIMIT,
    OLDER_HISTORY_PAGE_SIZE,
    viewMode,
    config,
    recordHotkeyProbeLastSeq,
    recordHotkeyProbeDown,
    chatWindowActiveSynced,
    chatWindowEventUnlisteners,
    currentChatConversationId,
    currentChatPreferredApiConfigId,
    personas,
    assistantAgentId,
    personaEditorId,
    userAlias,
    selectedResponseStyleId,
    selectedPdfReadMode,
    backgroundVoiceScreenshotKeywords,
    backgroundVoiceScreenshotMode,
    conversationForegroundSyncing,
    lastOverviewSyncAt,
    backgroundConversationBadgeMap,
    sideConversationRuntimeMap,
    sideConversationUnreadMap,
    setSideConversationRuntimeState,
    clearSideConversationRuntimeState,
    bumpSideConversationUnread,
    clearSideConversationUnread,
    conversationMessageCache,
    latestUserText,
    latestUserImages,
    latestOwnMessageAlignRequest,
    latestContextUsagePreview,
    clipboardImages,
    queuedAttachmentNotices,
    allMessages,
    status,
    terminalApprovalQueue,
    terminalApprovalResolving,
    loading,
    saving,
    startupDataReady,
    startupOverlayVisible,
    chatting,
    trimming,
    compactingConversation,
    trimmingConversationId,
    compactingConversationId,
    suppressNextCompactionReload,
    branchingConversation,
    forwardingConversationSelection,
    hasMoreBackendHistory,
    loadingOlderConversationHistory,
    refreshingModels,
    modelRefreshError,
    modelRefreshOkFlags,
    checkingToolsStatus,
    toolStatuses,
    avatarSaving,
    avatarError,
    personaSaving,
    apiModelOptions,
    suppressAutosave,
    lastSavedConfigJson,
    lastSavedPersonasJson,
    PERF_DEBUG,
    CHAT_STREAM_DEBUG,
    toolReviewRefreshTick,
    currentChatTodos,
    currentChatQuestions,
    foregroundTailLatestReady,
  } = useChatWindowState({
    isMacPlatform,
    t,
  });
  let conversationActions: ConversationActionsBridge = {
    refreshChatUnarchivedConversations: async () => {},
    syncUnarchivedConversationOverviewChangedSinceWatermark: async () => {},
    freezeForegroundConversation: () => {},
    restoreForegroundConversationProjection: async () => {},
    switchUnarchivedConversation: async () => {},
    sendChatFromCurrentWindow: async () => {},
    deleteUnarchivedConversationFromArchives: async () => {},
    applyConversationRuntimeStateUpdated: () => {},
  };
  const refreshChatUnarchivedConversations = () => conversationActions.refreshChatUnarchivedConversations();
  const syncUnarchivedConversationOverviewChangedSinceWatermark = (reason?: string) =>
    conversationActions.syncUnarchivedConversationOverviewChangedSinceWatermark(reason);
  const freezeForegroundConversation = (reason: string) => conversationActions.freezeForegroundConversation(reason);
  const restoreForegroundConversationProjection = (conversationId: string, reason: string) =>
    conversationActions.restoreForegroundConversationProjection(conversationId, reason);
  const switchUnarchivedConversation = (conversationId: string) =>
    conversationActions.switchUnarchivedConversation(conversationId);
  const sendChatFromCurrentWindow = (overrides?: { text?: string; extraTextBlocks?: string[] }) => conversationActions.sendChatFromCurrentWindow(overrides);
  const deleteUnarchivedConversationFromArchives = (conversationId: string) => conversationActions.deleteUnarchivedConversationFromArchives(conversationId);
  const applyConversationRuntimeStateUpdated: ConversationActionsBridge["applyConversationRuntimeStateUpdated"] =
    (payload) => conversationActions.applyConversationRuntimeStateUpdated(payload);
  const conversationApi = {
    bind: (actions: ConversationActionsBridge) => { conversationActions = actions; },
    applyConversationRuntimeStateUpdated,
  };
  let chatFlow: any = null;
  let pendingOwnMessageAlignConversationId = "";
  let pendingOwnMessageAlignToken = 0;
  let pendingOwnMessageAlignTimer = 0;

  function clearPendingOwnMessageAlignTimer() {
    if (pendingOwnMessageAlignTimer) {
      window.clearTimeout(pendingOwnMessageAlignTimer);
      pendingOwnMessageAlignTimer = 0;
    }
  }

  function bumpOwnUserDraftAlign() {
    const conversationId = String(currentChatConversationId.value || "").trim();
    pendingOwnMessageAlignConversationId = conversationId;
    pendingOwnMessageAlignToken += 1;
    latestOwnMessageAlignRequest.value = pendingOwnMessageAlignToken;
    clearPendingOwnMessageAlignTimer();
    if (!conversationId) return;
    triggerConversationScrollToBottom(conversationId, "draft_inserted", "own_top");
  }

  function consumeOrQueueOwnMessageAlign() {
    const conversationId = pendingOwnMessageAlignConversationId || String(currentChatConversationId.value || "").trim();
    const token = pendingOwnMessageAlignToken || (latestOwnMessageAlignRequest.value + 1);
    if (!conversationId) return;
    pendingOwnMessageAlignConversationId = conversationId;
    pendingOwnMessageAlignToken = token;
    latestOwnMessageAlignRequest.value = token;
    clearPendingOwnMessageAlignTimer();
    triggerConversationScrollToBottom(conversationId, "own_message_aligned", "own_top");
  }
  const {
    messageStoreMigration,
    ensureMessageStoreMigrationGate,
    confirmMessageStoreMigrationSummary,
    retryMessageStoreMigration,
  } = useMessageStoreMigrationGate({
    formatRequestFailed: (error) => formatI18nError(tr, "status.requestFailed", error),
    t: tr,
  });
  const { perfNow, perfLog, setStatus, setStatusError, statusTone, localeOptions, applyUiLanguage } = useAppCore({
    t: tr,
    config,
    locale,
    status,
    perfDebug: PERF_DEBUG,
  });
  const { setUiSizeScale, uiSizeScale } = useUiSizeAppearance();
  const { updateGithubUpdateMethod } = useGithubUpdateMethod(config, setStatusError);

  // 助理空间路径随配置同步：工作区候选靠它区分「项目」与「不关联项目」那一档。
  watch(
    () => String(((config as AppConfig | undefined)?.shellWorkspaces || [])[0]?.path || ""),
    (path) => setAssistantSpacePath(path),
    { immediate: true },
  );
  const { clearConversationStatus } = usePipelineStatus({
    activeConversationId: computed(() => String(currentChatConversationId.value || "").trim()),
  });
  const chatUiState = useChatUiStateOrchestrator({
    viewMode,
    currentChatConversationId,
    clearConversationStatus: (conversationId, statusKind) => {
      clearConversationStatus(conversationId, statusKind);
    },
    searchConfigTabs,
    resolveConfigLocale: () => normalizeLocale(config.uiLanguage),
    windowPaneExpansion: {
      beforeOpen: chatWindowPaneExpansion.beforeOpen,
      afterOpen: chatWindowPaneExpansion.afterOpen,
      beforeClose: chatWindowPaneExpansion.beforeClose,
      afterClose: chatWindowPaneExpansion.afterClose,
    },
  });
  const {
    configTab,
    configSearchQuery,
    configSearchResults,
    selectedChatMentions,
    chatInput,
    conversationListTab,
    chatLeftPanelMode,
    chatRightPanelMode,
    chatMonitorPanelMode,
    sideConversationListVisible,
    toolReviewPanelOpenVisible,
    chatSidePanelWidths,
    chatErrorText,
    handleChatInputUpdate,
    updateConfigSearchQuery,
    handleSelectConfigSearchResult,
    addChatMention,
    removeChatMention,
    handleSideConversationListVisibleChange,
    handleToolReviewPanelOpenChange,
    updateConversationListTab,
    updateChatLeftPanelMode,
    updateChatRightPanelMode,
    openChatReaderPanel,
    updateChatMonitorPanelMode,
    handleChatSidePanelWidthsChange,
    toggleSideConversationList,
    toggleToolReviewPanel,
    setConversationChatErrorText,
    clearMatchingConversationChatErrors,
    clearChatError,
  } = chatUiState;
  function currentPaneVisibility() {
    return {
      leftVisible: sideConversationListVisible.value,
      rightVisible: toolReviewPanelOpenVisible.value,
      leftWidth: chatSidePanelWidths.value.leftWidth,
      rightWidth: chatSidePanelWidths.value.rightWidth,
    };
  }

  async function toggleMaximizeWindow() {
    await chatWindowPaneExpansion.collapseVisiblePanes(currentPaneVisibility());
    await toggleMaximizeWindowBase();
    if (!maximized.value) {
      await chatWindowPaneExpansion.syncVisiblePanes(currentPaneVisibility());
    }
  }

  watch(
    windowReady,
    (ready) => {
      if (!ready || viewMode.value !== "chat") return;
      void chatWindowPaneExpansion.syncVisiblePanes(currentPaneVisibility());
    },
    { immediate: true },
  );
  useChatComposerDrafts({
    activeConversationId: currentChatConversationId,
    chatInput,
    selectedMentions: selectedChatMentions,
    clipboardImages,
    queuedAttachmentNotices,
  });
  const shellData = useChatWindowShellDataOrchestrator({
    tr,
    viewMode,
    status,
    config,
    setStatus,
    setStatusError,
    currentChatConversationId,
  });
  const {
    unarchivedConversations,
    delegateConversations,
    remoteImContactConversations,
    loadArchives,
    loadDelegateConversations,
    deleteUnarchivedConversation: deleteUnarchivedConversationFromArchivesRaw,
  } = shellData.archivesView;
  // 打开（含刷新后恢复）远程联系人会话时，左栏同步切到「远程」页：
  // 左栏 tab 与活动会话各自持久化，两者可能对不上，会出现「会话是远程的、列表停在本地」。
  watch(
    () => String(currentChatConversationId.value || "").trim(),
    (conversationId) => {
      if (!conversationId || viewMode.value !== "chat") return;
      if (chatLeftPanelMode.value === "contact") return;
      const isRemoteContactConversation = remoteImContactConversations.value.some(
        (item: { conversationId?: string }) => String(item?.conversationId || "").trim() === conversationId,
      );
      if (isRemoteContactConversation) updateChatLeftPanelMode("contact");
    },
  );
  // 远程会话的权限档只有只读 / 完全；工作区面板与设置页都按这个归属切换选项。
  const currentConversationIsRemoteContact = computed(() => {
    const conversationId = String(currentChatConversationId.value || "").trim();
    if (!conversationId) return false;
    return remoteImContactConversations.value.some(
      (item: { conversationId?: string }) =>
        String(item?.conversationId || "").trim() === conversationId,
    );
  });
  const { setConversationPlanMode } = shellData.conversationPlanMode;
  const {
    refreshActiveGoalTask,
    startGoalTaskPolling,
    clearGoalTaskPollTimer,
    handleConversationChanged: handleGoalConversationChanged,
    applyConversationGoalUpdated,
  } = shellData.goalTask;
  const agentWorkPresence = shellData.agentWorkPresence;
  let refreshToolsStatus: () => void | Promise<void> = () => {};
  const configOrchestrator = useChatWindowConfigOrchestrator({
    t,
    config,
    locale,
    personas,
    configTab,
    apiModelOptions,
    modelRefreshOkFlags,
    lastSavedConfigJson,
    lastSavedPersonasJson,
    currentChatPreferredApiConfigId,
    normalizeLocale,
    applyUiLanguage,
    refreshToolsStatus: () => refreshToolsStatus(),
    setStatus,
    setStatusError,
  });
  const {
    configDerived,
    configCore,
    configUi,
    configActions,
  } = configOrchestrator;
  const contentOrchestrator = useChatWindowContentOrchestrator({
    t,
    tr,
    viewMode,
    maximized,
    config,
    configDerived,
    locale,
    personas,
    assistantAgentId,
    personaEditorId,
    currentChatConversationId,
    currentChatPreferredApiConfigId,
    personaDirty: configUi.personaDirty,
    unarchivedConversations,
    remoteImContactConversations,
    backgroundConversationBadgeMap,
    allMessages,
    foregroundTailLatestReady,
    status,
    setStatus,
    setStatusError,
    selectedResponseStyleId,
    selectedPdfReadMode,
    backgroundVoiceScreenshotKeywords,
    backgroundVoiceScreenshotMode,
    clipboardImages,
    queuedAttachmentNotices,
    normalizeLocale,
    PERF_DEBUG,
    perfNow,
    userAlias,
    agentWorkPresence,
    terminalApprovalQueue,
    terminalApprovalResolving,
  });
  const {
    selectedApiConfig,
    selectedApiProvider,
    normalizeRuntimeConfigNumbers,
    hasVisionFallback,
    activeSttApiConfig,
    shouldUseRemoteStt,
  } = configDerived;
  const chatMedia = useChatWindowMediaOrchestrator({
    tr,
    normalizeLocale,
    viewMode,
    config,
    status,
    setStatusError,
    chatting,
    trimming,
    chatInput,
    chatErrorText,
    clipboardImages,
    queuedAttachmentNotices,
    activeSttApiConfig,
    shouldUseRemoteStt,
    currentChatConversationId,
    currentForegroundAgentId: contentOrchestrator.personaConversation.currentForegroundAgentId,
    startupDataReady,
    recordHotkeyProbeLastSeq,
    recordHotkeyProbeDown,
    chatWindowActiveSynced,
    allMessages,
    FOREGROUND_SNAPSHOT_RECENT_LIMIT,
    BACKGROUND_CONVERSATION_CACHE_LIMIT,
    getChatFlow: () => chatFlow,
    applyConversationRuntimeStateUpdated,
    refreshChatUnarchivedConversations,
    syncUnarchivedConversationOverviewChangedSinceWatermark,
    freezeForegroundConversation,
    restoreForegroundConversationProjection,
    switchUnarchivedConversation,
    parseBackgroundVoiceScreenshotKeywords: (text: string) => parseBackgroundVoiceScreenshotKeywords(text),
    matchBackgroundVoiceScreenshotKeyword: (text: string, keywords: string[]) => matchBackgroundVoiceScreenshotKeyword(text, keywords),
    queueAutoScreenshotFromVoice: (input: {
      source: "local" | "remote";
      keyword: string;
      mode: "desktop" | "focused_window";
      startedAt: number;
    }) => queueAutoScreenshotFromVoice(input),
    backgroundVoiceScreenshotKeywords,
    backgroundVoiceScreenshotMode,
    sendChatFromCurrentWindow,
    getCurrentForegroundApiConfig: () => currentForegroundApiConfig.value,
    hasVisionFallback,
  });
  const { isChatWindowActiveNow } = chatMedia;
  const {
    conversationScrollToBottomRequest,
    scrollToBottomBehavior,
    clearPendingConversationScrollToBottomFallback,
    clearPendingManualScrollToBottom,
    triggerConversationScrollToBottom,
    scheduleConversationScrollToBottomFallback,
    setPendingManualScrollState,
    getPendingManualScrollToBottomConversationId,
    getPendingManualScrollToBottomRequestId,
  } = useChatScrollCoordinator({
    currentChatConversationId,
  });
  
  const {
    resolveAvatarUrl,
    ensureAvatarCached,
    preloadPersonaAvatars,
  } = contentOrchestrator.avatarCache;
  const {
    userPersona,
    assistantPersonas,
    currentForegroundConversationSummary,
    currentForegroundAgentId,
    currentForegroundApiConfigId,
    currentForegroundApiConfig,
    currentForegroundPersona,
    selectedPersonaEditor,
    toolApiConfig,
    userPersonaAvatarUrl,
    currentForegroundPersonaAvatarUrl,
    selectedPersonaEditorAvatarUrl,
    chatPersonaAvatarUrlMap,
    createConversationAgentOptions,
  } = contentOrchestrator.personaConversation;
  const {
    openSettingsWindow,
    summonChatWindowFromConfig,
    closeWindowAndClearForeground,
    minimizeWindowAndClearForeground,
    openGithubRepository,
  } = useWindowActions({
    closeWindow,
    minimizeWindow,
    freezeForegroundConversation,
  });
  const workspaceOrchestrator = useChatWindowWorkspaceOrchestrator({
    currentForegroundApiConfigId,
    currentForegroundAgentId,
    currentChatConversationId,
    currentConversationIsRemoteContact,
    setStatus,
    setStatusError,
    tr,
  });
  const {
    chatWorkspaceName,
    chatWorkspaceDisplayName,
    refreshChatWorkspaceState,
  } = workspaceOrchestrator;
  const {
    createApiProvider,
    createApiConfig,
    normalizeApiBindingsLocal,
    buildConfigPayload,
    buildConfigSnapshotJson,
  } = configCore;
  const {
    defaultCreateConversationAgentId,
    responseStyleIds,
  } = configUi;

  const {
    syncUserAliasFromPersona,
  } = contentOrchestrator.messageHelpers;
  
  const {
    updatePersonaEditorIdWithNotice,
    updateAssistantAgentId,
    updateConversationPreferredApiConfigId,
    updateSelectedResponseStyleId,
    updateSelectedPdfReadMode,
    updateBackgroundVoiceScreenshotKeywords,
    updateBackgroundVoiceScreenshotMode,
    waitPendingConversationPreferredModelPersist,
    parseBackgroundVoiceScreenshotKeywords,
    matchBackgroundVoiceScreenshotKeyword,
    queueAutoScreenshotFromVoice,
  } = contentOrchestrator.localTools;
  const {
    buildPersonasSnapshotJson,
    setUiLanguage,
    importPersonaMemories,
    handleToolsChanged,
  } = configActions;

  const runtimeOrchestrator = useChatWindowRuntimeOrchestrator({
    BACKGROUND_CONVERSATION_CACHE_LIMIT,
    FOREGROUND_SNAPSHOT_RECENT_LIMIT,
    OLDER_HISTORY_PAGE_SIZE,
    conversationApi,
    tr,
    setStatus,
    setStatusError,
    personas,
    /**
     * 当前会话是否由外部智能体执行。
     *
     * 判据和输入区一致：会话绑定的人格带 `external`。发送那一步要靠它放行
     * 「外部会话没有内部模型配置」这种情况，否则消息在本地就被拦掉，后端收不到。
     */
    currentSessionIsExternalAgent: computed(() => {
      const agentId = String(currentForegroundAgentId.value || "").trim();
      if (!agentId) return false;
      return (personas?.value || []).some(
        (persona) => String(persona?.id || "").trim() === agentId && !!persona?.external,
      );
    }),
    assistantAgentId,
    avatarSaving,
    avatarError,
    selectedApiConfig,
    selectedApiProvider,
    refreshingModels,
    modelRefreshError,
    apiModelOptions,
    modelRefreshOkFlags,
    toolApiConfig,
    checkingToolsStatus,
    toolStatuses,
    ensureAvatarCached,
    config,
    locale,
    normalizeLocale,
    suppressAutosave,
    loading,
    saving,
    personaSaving,
    assistantPersonas,
    personaEditorId,
    userAlias,
    selectedResponseStyleId,
    selectedPdfReadMode,
    backgroundVoiceScreenshotKeywords,
    backgroundVoiceScreenshotMode,
    responseStyleIds,
    createApiConfig,
    normalizeApiBindingsLocal,
    buildConfigPayload,
    buildConfigSnapshotJson,
    buildPersonasSnapshotJson,
    lastSavedConfigJson,
    lastSavedPersonasJson,
    syncUserAliasFromPersona,
    preloadPersonaAvatars,
    selectedPersonaEditor,
    createApiProvider,
    chatErrorText,
    currentForegroundApiConfigId,
    chatUsagePercent: contentOrchestrator.messageBlocks.chatUsagePercent,
    currentForegroundAgentId,
    currentForegroundConversationSummary,
    currentChatConversationId,
    currentConversationIsRemoteContact,
    currentChatPreferredApiConfigId,
    currentChatTodos,
    currentChatQuestions,
    trimmingConversationId,
    compactingConversationId,
    chatting,
    trimming,
    compactingConversation,
    suppressNextCompactionReload,
    allMessages,
    refreshChatUnarchivedConversations,
    refreshChatWorkspaceState,
    perfNow,
    perfLog,
    PERF_DEBUG,
    configTab,
    unarchivedConversations,
    delegateConversations,
    remoteImContactConversations,
    conversationForegroundSyncing,
    sideConversationListVisible,
    hasMoreBackendHistory,
    loadingOlderConversationHistory,
    foregroundTailLatestReady,
    chatWorkspaceName,
    chatWorkspaceDisplayName,
    chatWorkspaceRootPath: workspaceOrchestrator.chatWorkspaceRootPath,
    chatWorkspaceStateConversationId: workspaceOrchestrator.chatWorkspaceStateConversationId,
    viewMode,
    chatWindowActiveSynced,
    applyConversationRuntimeStateUpdated,
    syncUnarchivedConversationOverviewChangedSinceWatermark,
    switchUnarchivedConversation,
    onBackground: chatMedia.cancelForegroundRecordingOnBackground,
    onVisibilityChange: chatMedia.clearChatMicPrewarmTimer,
    onCleanup: chatMedia.cleanupChatForegroundRecording,
    conversationMessageCache,
    backgroundConversationBadgeMap,
    ensureConversationMessageIds,
    isChatWindowActiveNow,
    closeWindow,
    freezeForegroundConversation,
    clearPendingManualScrollToBottom,
    triggerConversationScrollToBottom,
    getPendingManualScrollToBottomConversationId,
    getPendingManualScrollToBottomRequestId,
    createConversationAgentOptions,
    defaultCreateConversationAgentId,
    branchingConversation,
    forwardingConversationSelection,
    deleteUnarchivedConversationFromArchivesRaw,
    getChatFlow: () => chatFlow,
    waitPendingConversationPreferredModelPersist,
    chatInput,
    selectedChatMentions,
    clipboardImages,
    queuedAttachmentNotices,
    latestUserText,
    latestUserImages,
    setConversationChatErrorText,
    bumpOwnUserDraftAlign,
    consumeOrQueueOwnMessageAlign,
    deleteUnarchivedConversationFromArchives,
    sendChatFromCurrentWindow,
    setConversationPlanMode,
    messageText,
    extractMessageImages,
    extractMessageAttachmentFiles,
    rehydrateTerminalApprovals: () => contentOrchestrator.terminalApproval.rehydrateTerminalApprovals(),
    terminalApproval: contentOrchestrator.terminalApproval,
  });
  const {
    configRuntime,
    configPersistence,
    configEditors,
    chatRuntime,
    promptPreviewActions,
    memoryViewerActions,
    shellDialogFlows,
    chatDialogActions,
    conversationOrchestrator,
    handleConfirmPlan,
    deleteUnarchivedConversation,
    handleCreateConversationBranchFromTurn,
    handleRecallTurn,
    handleRegenerateTurn,
  } = runtimeOrchestrator;
  chatFlow = runtimeOrchestrator.chatFlow;
  const sideConversationId = ref("");
  const closingSideConversationIds = ref<string[]>([]);
  // 新建页锁定：点 + 后停留在追问新建页，不自动选中任一追问，直到用户选择或创建
  const sideChatNewPageRequested = ref(false);
  // 只记住每个父会话本次运行里选中的标签；真实标签集合始终以后端父摘要为准。
  // 不落盘：刷新后「上次看的是哪个标签」由右面板浏览历史给出，不另存一份重复状态。
  const activeSideConversationByParent = new Map<string, string>();
  // 最近的打开/切换顺序：新开一个就顶到最前，之前的整体往后挤一层，像浏览器标签。
  // 这份只在内存里，重启后回到后端给的顺序。
  const sideConversationRecentOrder = ref<string[]>([]);
  /** 没进过记录的一律排在后面，彼此之间保持后端顺序（sort 稳定，不受影响）。 */
  function sideConversationRecentRank(item: ChildConversationSummary): number {
    const conversationId = String(item?.conversationId || "").trim();
    const index = sideConversationRecentOrder.value.indexOf(conversationId);
    return index < 0 ? Number.MAX_SAFE_INTEGER : index;
  }
  function touchSideConversation(conversationId: string): void {
    const id = String(conversationId || "").trim();
    if (!id) return;
    if (sideConversationRecentOrder.value[0] === id) return;
    sideConversationRecentOrder.value = [
      id,
      ...sideConversationRecentOrder.value.filter((item) => item !== id),
    ];
  }
  const sideConversations = computed<ChildConversationSummary[]>(() => {
    const parentId = String(currentChatConversationId.value || "").trim();
    const parent =
      unarchivedConversations.value.find(
        (item) => String(item?.conversationId || "").trim() === parentId,
      )
      || remoteImContactConversations.value.find(
        (item) => String(item?.conversationId || "").trim() === parentId,
      );
    const closingIds = new Set(closingSideConversationIds.value);
    const liveRuntimeMap = sideConversationRuntimeMap.value;
    return (Array.isArray(parent?.childConversations) ? parent.childConversations : [])
      .filter((item) => {
        const conversationId = String(item?.conversationId || "").trim();
        return conversationId && !closingIds.has(conversationId);
      })
      // 子会话的运行态由 runtimeStateUpdated 事件实时维护在 sideConversationRuntimeMap 里，
      // 概览摘要里那份是拉取那一刻的快照。不在这里盖回实时值，侧栏标签与磁贴的忙碌圈
      // 就永远停在打开侧栏那一瞬。
      .map((item) => {
        const conversationId = String(item?.conversationId || "").trim();
        const liveRuntimeState = String(liveRuntimeMap[conversationId] || "").trim();
        if (!liveRuntimeState || liveRuntimeState === item.runtimeState) return item;
        return { ...item, runtimeState: liveRuntimeState };
      })
      // 最近打开或切到的排最前，新开一个就把之前的整体往后挤一层。
      // 没进过记录的一律排在有记录的后面，彼此之间保持后端给的顺序。
      .sort((left, right) => sideConversationRecentRank(left) - sideConversationRecentRank(right));
  });
  let observedSideConversationParentId = "";
  watch(
    [currentChatConversationId, sideConversations],
    ([parentConversationId, children]) => {
      const parentId = String(parentConversationId || "").trim();
      const parentChanged = parentId !== observedSideConversationParentId;
      observedSideConversationParentId = parentId;
      // 用户显式停留在新建页时，不随父会话变化自动选中追问
      if (sideChatNewPageRequested.value) return;
      if (!parentId) {
        sideConversationId.value = "";
        return;
      }
      const childIds = children.map((item) => String(item?.conversationId || "").trim()).filter(Boolean);
      const currentId = String(sideConversationId.value || "").trim();
      if (!parentChanged && childIds.includes(currentId)) return;
      // 本次运行记过的优先；刷新后内存表是空的，退回浏览历史里最近看过的那个会话标签
      const rememberedId = String(
        activeSideConversationByParent.get(parentId)
        || rememberedSideConversationInHistory(parentId)
        || "",
      ).trim();
      // 面板模式是按父会话记的：必须先读这个父会话自己的模式。
      // 用当前（还是上一个会话的）模式去筛，父子切换那一次就会筛出空列表。
      const parentPanelMode = loadStoredChatRightPanelMode("home", parentId);
      const scopedPanel: SideConversationPanel | "" = parentPanelMode === "sideChat" || parentPanelMode === "teamMember"
        ? parentPanelMode
        : "";
      const nextId = resolveSideConversationToSelect(
        children.map((item) => ({
          conversationId: String(item?.conversationId || "").trim(),
          teamName: String(item?.teamName || "").trim(),
        })),
        rememberedId,
        scopedPanel,
      );
      sideConversationId.value = nextId;
      if (nextId) activeSideConversationByParent.set(parentId, nextId);
    },
    { immediate: true },
  );
  // 后端基线播种：子会话摘要现带未读/运行态/错误，首见即记入前端自维护表；
  // 打开清零后不再用旧基线回灌，等后端刷新到新值才跟进，避免 ghost 未读/红标反复出现。
  const sideBaselineMap = new Map<string, { unread: number; hasError: boolean; busy: boolean }>();
  watch(
    sideConversations,
    (children) => {
      if (!Array.isArray(children)) return;
      for (const item of children) {
        const cid = String((item as { conversationId?: string })?.conversationId || "").trim();
        if (!cid) continue;
        const backendUnread = Math.max(0, Number((item as { unreadCount?: number })?.unreadCount || 0));
        const backendHasError = !!String((item as { lastError?: string })?.lastError || "").trim();
        const backendRuntime = String((item as { runtimeState?: string })?.runtimeState || "").trim();
        const backendBusy = backendRuntime === "assistant_streaming" || backendRuntime === "organizing_context";
        const last = sideBaselineMap.get(cid) || { unread: 0, hasError: false, busy: false };
        const firstSeen = !sideBaselineMap.has(cid);
        // 未读：首见有数即播种；之后仅当后端出现比上次更大的新数且前端缺口时补齐
        const liveHasUnread = cid in sideConversationUnreadMap.value;
        const liveUnread = Math.max(0, Number(sideConversationUnreadMap.value[cid] || 0));
        if (!liveHasUnread && backendUnread > 0 && (firstSeen || backendUnread !== last.unread)) {
          sideConversationUnreadMap.value = { ...sideConversationUnreadMap.value, [cid]: backendUnread };
        } else if (liveHasUnread && backendUnread > liveUnread && backendUnread !== last.unread) {
          sideConversationUnreadMap.value = { ...sideConversationUnreadMap.value, [cid]: backendUnread };
        }
        // 错误：首见有错即记红；之后仅新错才记，避免清错后被旧基线顶回去
        const liveHasBadge = cid in backgroundConversationBadgeMap.value;
        if (!liveHasBadge && backendHasError && (firstSeen || backendHasError !== last.hasError)) {
          backgroundConversationBadgeMap.value = { ...backgroundConversationBadgeMap.value, [cid]: "failed" };
        }
        // 忙态：首见忙即记；之后仅新忙才记，闲置由事件驱动回落
        const liveRuntime = String(sideConversationRuntimeMap.value[cid] || "").trim();
        if (!liveRuntime && backendBusy && (firstSeen || backendBusy !== last.busy)) {
          sideConversationRuntimeMap.value = { ...sideConversationRuntimeMap.value, [cid]: backendRuntime };
        }
        sideBaselineMap.set(cid, { unread: backendUnread, hasError: backendHasError, busy: backendBusy });
      }
      // 父切走或追问被删时，基线跟随收敛，避免旧 id 常驻
      const alive = new Set(
        (Array.isArray(children) ? children : [])
          .map((item) => String((item as { conversationId?: string })?.conversationId || "").trim())
          .filter(Boolean),
      );
      for (const key of Array.from(sideBaselineMap.keys())) {
        if (!alive.has(key)) sideBaselineMap.delete(key);
      }
    },
    { immediate: true },
  );
  const selectSideChatConversation = (conversationId: string) => {
    const normalizedId = String(conversationId || "").trim();
    if (!sideConversations.value.some((item) => String(item.conversationId || "").trim() === normalizedId)) return;
    sideChatNewPageRequested.value = false;
    sideConversationId.value = normalizedId;
    touchSideConversation(normalizedId);
    clearSideConversationUnread(normalizedId);
    const parentId = String(currentChatConversationId.value || "").trim();
    if (parentId) activeSideConversationByParent.set(parentId, normalizedId);
  };
  // 打开追问新建页（Chrome 新标签页式）：不创建会话，停留在选择页直到用户点击
  const openSideChatNewPage = () => {
    sideChatNewPageRequested.value = true;
    sideConversationId.value = "";
    chatUiState.updateChatRightPanelMode("sideChat");
  };
  // 打开侧会话即已读：切到哪张就清哪张的未读，避免磁贴残留绿标
  watch(sideConversationId, (nextId) => {
    const cid = String(nextId || "").trim();
    if (cid) clearSideConversationUnread(cid);
  });
  // 右面板浏览历史：文件页、侧边会话、队伍成员之间来回切，靠它后退/前进。
  // 历史记的是标签身份（种类 + 标识），按父会话分片落 localStorage；
  // 它需要同时握住文件阅读器实例与侧边会话切换，因此挂在 AppWindowContent 上。
  const createSideChatConversation = async (withContext = true) => {
    const conversationId = await conversationOrchestrator.createSideChatConversation(undefined, withContext);
    if (conversationId) {
      sideChatNewPageRequested.value = false;
      sideConversationId.value = conversationId;
      touchSideConversation(conversationId);
      const parentId = String(currentChatConversationId.value || "").trim();
      if (parentId) activeSideConversationByParent.set(parentId, conversationId);
      chatUiState.updateChatRightPanelMode("sideChat");
      toolReviewPanelOpenVisible.value = true;
      // 追问创建不重建主列表：父会话单项事件已推送，这里仅差量兜底。
      await syncUnarchivedConversationOverviewChangedSinceWatermark("side_chat_created").catch((error) => {
        setStatusError("status.requestFailed", error);
      });
    }
    return conversationId;
  };
  const createSideConversationBranchFromTurn = async (payload: { turnId: string; sourceConversationId?: string }) => {
    const sourceConversationId = String(payload?.sourceConversationId || "").trim();
    const turnMessageId = String(payload?.turnId || "").trim();
    if (!sourceConversationId || !turnMessageId) return;
    try {
      const result = await invokeTauri<{
        conversationId: string;
        title: string;
        warning?: string | null;
      }>("conversation.branchFromMessage", {
        input: {
          sourceConversationId,
          turnMessageId,
        },
      });
      const conversationId = String(result?.conversationId || "").trim();
      if (!conversationId) return;
      // 分支创建已由后端单项事件插入，这里仅差量兜底。
      await syncUnarchivedConversationOverviewChangedSinceWatermark("side_chat_branch_created").catch((error) => {
        setStatusError("status.requestFailed", error);
      });
      // 分支产出的会话是普通会话，不属于追问列表，切到主会话视图打开
      await switchUnarchivedConversation(conversationId);
    } catch (error) {
      setStatusError("status.createBranchFailed", error);
    }
  };
  const closeSideChatConversations = async (conversationIds: string[]) => {
    const orderedIds = sideConversations.value.map((item) => String(item.conversationId || "").trim()).filter(Boolean);
    const requestedIds = new Set((conversationIds || []).map((item) => String(item || "").trim()).filter(Boolean));
    const idsToClose = orderedIds.filter((conversationId) => requestedIds.has(conversationId));
    if (idsToClose.length === 0) return;
    const closingSet = new Set(idsToClose);
    const activeId = String(sideConversationId.value || "").trim();
    if (closingSet.has(activeId)) {
      // 下一个选中只在「被关闭会话所属面板」里找：跨面板挑会把看不见那栏的会话静默激活，
      // 顺手清掉它的未读。本面板关空了就留空，让该面板显示自己的空态。
      const activeTeamName = sideConversations.value.find(
        (item) => String(item.conversationId || "").trim() === activeId,
      )?.teamName;
      const scopedIds = sideConversationIdsOfPanel(
        sideConversations.value.map((item) => ({
          conversationId: String(item.conversationId || "").trim(),
          teamName: String(item.teamName || "").trim(),
        })),
        resolveSideConversationPanel(activeTeamName),
      );
      const nextId = resolveSideChatSelectionAfterClose(scopedIds, activeId, closingSet);
      sideConversationId.value = nextId;
      const parentId = String(currentChatConversationId.value || "").trim();
      if (parentId) {
        if (nextId) activeSideConversationByParent.set(parentId, nextId);
        else activeSideConversationByParent.delete(parentId);
      }
    }
    closingSideConversationIds.value = Array.from(new Set([
      ...closingSideConversationIds.value,
      ...idsToClose,
    ]));
    await nextTick();
    try {
      for (const conversationId of idsToClose) {
        // 关闭追问是「整条会话不要了」：走中断命令让后台轮次真的停下，
        // 而不是按身份停止某一次调度——这里拿不到在跑那一轮的身份。
        await invokeTauri("chat.interrupt", {
          session: {
            apiConfigId: String(currentForegroundApiConfigId.value || "").trim(),
            agentId: String(currentForegroundAgentId.value || "").trim(),
            conversationId,
          },
        }).catch(() => {});
        await invokeTauri("conversation.delete", {
          input: { conversationId },
        }).catch((error) => {
          setStatusError("status.requestFailed", error);
        });
      }
      // 删除追问：后端已注册 watermark 删除语义，前端差量同步收敛。
      await syncUnarchivedConversationOverviewChangedSinceWatermark("side_chat_closed").catch((error) => {
        setStatusError("status.requestFailed", error);
      });
    } finally {
      closingSideConversationIds.value = closingSideConversationIds.value
        .filter((conversationId) => !closingSet.has(conversationId));
      for (const conversationId of idsToClose) {
        clearSideConversationUnread(conversationId);
        clearSideConversationRuntimeState(conversationId);
        if (conversationId in backgroundConversationBadgeMap.value) {
          const next = { ...backgroundConversationBadgeMap.value };
          delete next[conversationId];
          backgroundConversationBadgeMap.value = next;
        }
      }
    }
  };
  refreshToolsStatus = configRuntime.refreshToolsStatus;
  const {
    setMemoryDialogRef,
    setPromptPreviewDialogRef,
  } = useChatDialogRefs({
    memoryDialog: memoryViewerActions.memoryDialog,
    promptPreviewDialog: promptPreviewActions.promptPreviewDialog,
  });

  // 招募人格时头像生成失败，就在聊天窗口弹「快速模型不可用」卡片，与配置窗口共用同一份实现。
  const quickModelUnavailable = useQuickModelUnavailableCard({
    patchConversationApiSettings: configPersistence.patchConversationApiSettings,
    currentModelId: () => String(config.toolReviewApiConfigId ?? ""),
  });

  useChatWindowLifecycleOrchestrator({
    viewMode,
    config,
    locale,
    tr,
    perfNow,
    perfLog,
    setStatus,
    setStatusError,
    initWindow,
    applyTheme,
    restoreThemeFromStorage,
    normalizeLocale,
    normalizeUiSizeScale,
    updateGithubUpdateMethod,
    applyUiFont,
    applyCodeFont,
    chatWindowEventUnlisteners,
    currentChatConversationId,
    currentChatPreferredApiConfigId,
    chatWindowActiveSynced,
    currentChatTodos,
    currentChatQuestions,
    startupDataReady,
    startupOverlayVisible,
    toolReviewRefreshTick,
    recordHotkeyProbeLastSeq,
    recordHotkeyProbeDown,
    userAlias,
    selectedResponseStyleId,
    selectedPdfReadMode,
    backgroundVoiceScreenshotKeywords,
    backgroundVoiceScreenshotMode,
    allMessages,
    conversationMessageCache,
    backgroundConversationBadgeMap,
    sideConversationRuntimeMap,
    sideConversationUnreadMap,
    setSideConversationRuntimeState,
    bumpSideConversationUnread,
    clearSideConversationUnread,
    clearSideConversationRuntimeState,
    sideConversationId,
    ensureConversationMessageIds,
    CHAT_STREAM_DEBUG,
    getChatFlow: () => chatFlow,
    ensureMessageStoreMigrationGate,
    syncWindowControlsState,
    refreshGithubUpdateState: shellData.githubUpdate.refreshGithubUpdateState,
    loadDelegateConversations,
    loadArchives,
    unarchivedConversations,
    agentWorkPresence,
    cancelPendingRewindConfirm: shellDialogFlows.cancelPendingRewindConfirm,
    handleGoalConversationChanged,
    clearGoalTaskPollTimer,
    startGoalTaskPolling,
    refreshActiveGoalTask,
    applyConversationGoalUpdated,
    ...configDerived,
    ...configCore,
    ...configRuntime,
    ...configPersistence,
    ...chatRuntime,
    ...contentOrchestrator.terminalApproval,
    ...contentOrchestrator.personaConversation,
    ...contentOrchestrator.messageHelpers,
    ...chatUiState,
    ...chatMedia,
    ...runtimeOrchestrator.chatRuntimeSetup,
    ...workspaceOrchestrator,
    ...conversationOrchestrator,
    personas,
    avatarError,
    ensureAvatarCached,
    quickModelUnavailable,
    userPersona: contentOrchestrator.personaConversation.userPersona,
    assistantPersonas: contentOrchestrator.personaConversation.assistantPersonas,
    assistantAgentId,
    personaEditorId,
    selectedApiConfig: configDerived.selectedApiConfig,
    toolApiConfig: contentOrchestrator.personaConversation.toolApiConfig,
    modelRefreshError,
    toolStatuses,
  });

  function notifySidebarCodeReview() {
    void emitTransportEvent("codeReview.requested");
  }

  async function rebindConversationRecipient(payload: { conversationId: string; agentId: string }) {
    const conversationId = String(payload?.conversationId || "").trim();
    const agentId = String(payload?.agentId || "").trim();
    if (!conversationId || !agentId) return;
    try {
      const result = await invokeTauri<{
        conversationId: string;
        agentId: string;
        preferredApiConfigId?: string | null;
      }>("conversation.rebindRecipient", {
        input: { conversationId, agentId },
      });
      if (String(currentChatConversationId.value || "").trim() === conversationId) {
        currentChatPreferredApiConfigId.value = String(result.preferredApiConfigId || "").trim();
      }
      await syncUnarchivedConversationOverviewChangedSinceWatermark("rebind_conversation_recipient");
      setStatus(t("status.conversationRecipientRebound"));
    } catch (error) {
      setStatusError("status.rebindConversationRecipientFailed", error);
    }
  }

  function updateUiSizeScale(value: unknown) {
    config.uiSizeScale = setUiSizeScale(value);
  }

  watch(uiSizeScale, (scale) => {
    if (config.uiSizeScale !== scale) {
      config.uiSizeScale = scale;
    }
  });

  // 录音/转写状态只走窗口级 toast（原 ChatView 输入区 infobar 已移除）
  const statusToastText = computed(() => {
    if (chatMedia.transcribing.value) return tr("chat.transcribing");
    if (chatMedia.recording.value) {
      return tr("chat.recording", { seconds: Math.max(1, Math.round(chatMedia.recordingMs.value / 1000)) });
    }
    return status.value;
  });
  const statusToastTone = computed(() =>
    chatMedia.recording.value || chatMedia.transcribing.value ? "default" : statusTone.value,
  );

  return {
    messageText,
    extractMessageImages,
    statusToastText,
    statusToastTone,
    extractMessageAttachmentFiles,
    viewMode,
    t,
    locale,
    tr,
    windowReady,
    maximized,
    startDrag,
    toggleMaximizeWindow,
    currentTheme,
    generatedThemeControls,
    generatedThemeTokens,
    generatedLightTokens,
    generatedDarkTokens,
    themeMode,
    themeSource,
    presetLightTheme,
    presetDarkTheme,
    setThemeMode,
    setThemeSource,
    setPresetTheme,
    updateGeneratedThemeControls,
    resetGeneratedTheme,
    config,
    currentChatConversationId,
    currentConversationIsRemoteContact,
    currentChatPreferredApiConfigId,
    personas,
    assistantAgentId,
    personaEditorId,
    userAlias,
    selectedResponseStyleId,
    selectedPdfReadMode,
    backgroundVoiceScreenshotKeywords,
    backgroundVoiceScreenshotMode,
    latestUserText,
    latestUserImages,
    latestOwnMessageAlignRequest,
    latestContextUsagePreview,
    clipboardImages,
    queuedAttachmentNotices,
    status,
    statusTone,
    terminalApprovalResolving,
    loading,
    saving,
    startupDataReady,
    startupOverlayVisible,
    messageStoreMigration,
    chatting,
    trimming,
    compactingConversation,
    trimmingConversationId,
    compactingConversationId,
    branchingConversation,
    forwardingConversationSelection,
    hasMoreBackendHistory,
    loadingOlderConversationHistory,
    refreshingModels,
    modelRefreshError,
    toolStatuses,
    avatarSaving,
    avatarError,
    quickModelUnavailable,
    personaSaving,
    lastSavedConfigJson,
    setStatus,
    localeOptions,
    updateUiSizeScale,
    updateGithubUpdateMethod,
    toolReviewRefreshTick,
    currentChatTodos,
    currentChatQuestions,
    ...runtimeOrchestrator.chatRuntimeSetup,
    chatFlow,
    ...chatUiState,
    ...shellData.githubUpdate,
    ...shellData.archivesView,
    ...shellData.conversationPlanMode,
    ...shellData.conversationWheelchairMode,
    ...shellData.goalTask,
    ...shellData.archiveImport,
    ...configDerived,
    ...configCore,
    ...configUi,
    ...configActions,
    ...contentOrchestrator.conversationItems,
    ...contentOrchestrator.personaConversation,
    ...contentOrchestrator.messageBlocks,
    ...contentOrchestrator.terminalApproval,
    ...contentOrchestrator.basicState,
    ...contentOrchestrator.localTools,
    ...chatMedia,
    ...workspaceOrchestrator,
    ...configRuntime,
    ...configPersistence,
    ...configEditors,
    ...promptPreviewActions,
    ...memoryViewerActions,
    ...shellDialogFlows,
    ...chatDialogActions,
    ...conversationOrchestrator,
    sideConversations,
    sideConversationId,
    sideConversationRuntimeMap,
    sideConversationUnreadMap,
    backgroundConversationBadgeMap,
    selectSideChatConversation,
    openSideChatNewPage,
    createSideChatConversation,
    createSideConversationBranchFromTurn,
    closeSideChatConversations,
    openSettingsWindow,
    summonChatWindowFromConfig,
    minimizeWindowAndClearForeground,
    openGithubRepository,
    conversationScrollToBottomRequest,
    scrollToBottomBehavior,
    handleConfirmPlan,
    deleteUnarchivedConversation,
    rebindConversationRecipient,
    handleCreateConversationBranchFromTurn,
    handleRecallTurn,
    handleRegenerateTurn,
    setMemoryDialogRef,
    setPromptPreviewDialogRef,
    confirmMessageStoreMigrationSummary,
    retryMessageStoreMigration,
    notifySidebarCodeReview,
  };
}
