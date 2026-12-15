
<template>
  <div class="window-shell text-sm pai-frost">
    <AppWindowHeader
      v-if="!hideWindowHeader"
      :view-mode="viewMode"
      :current-theme="currentTheme"
      :title-text="titleText"
      :current-persona-name="String(currentForegroundPersona?.name || '').trim() || t('archives.roleAssistant')"
      :side-conversation-list-visible="sideConversationListVisible"
      :tool-review-panel-open-visible="toolReviewPanelOpenVisible"
      :chat-side-panel-widths="chatSidePanelWidths"
      :active-conversation-id="currentChatConversationId"
      :conversation-items="chatConversationItems"
      :user-alias="userAlias"
      :user-avatar-url="userAvatarUrl"
      :persona-name-map="chatPersonaNameMap"
      :persona-avatar-url-map="chatPersonaAvatarUrlMap"
      :maximized="maximized"
      :window-ready="windowReady"
      :close-title="t('common.close')"
      :show-update-to-latest-button="showUpdateToLatestButton"
      :has-available-update="hasAvailableUpdate"
      :checking-update="checkingUpdate"
      :update-to-latest-label="updateToLatestLabel"
      :update-to-latest-title="updateToLatestTitle"
      @open-archives="openConversationList"
      @minimize-window="minimizeWindowAndClearForeground"
      @toggle-maximize-window="toggleMaximizeWindow"
      @update-to-latest="triggerUpdateToLatest"
      @toggle-side-conversation-list="toggleSideConversationList"
      @toggle-tool-review-panel="toggleToolReviewPanel"
      @start-pane-resize="handleStartPaneResize"
      @switch-conversation="switchChatConversation"
      @rename-conversation="renameCurrentConversation"
      @archive-conversation="archiveConversationFromList"
      @delete-conversation="deleteUnarchivedConversationFromArchives"
      @create-conversation="openDraftConversationFromEntry"
      @open-first-launch="openFirstLaunchWizard"
      @start-drag="startDrag"
      @close-window="handleCloseWindow"
    />

    <AppWindowContent
      :text-capable-api-configs="textCapableApiConfigs"
      :pane-resize-start="paneResizeStart"
      :t="tr"
      :view-mode="viewMode"
      :chat-usage-percent="chatUsagePercent"
      :side-conversation-list-visible="sideConversationListVisible"
      :initial-tool-review-panel-open="toolReviewPanelOpenVisible"
      :conversation-list-tab="conversationListTab"
      :chat-left-panel-mode="chatLeftPanelMode"
      :chat-right-panel-mode="chatRightPanelMode"
      :chat-monitor-panel-mode="chatMonitorPanelMode"
      :side-conversations="sideConversations"
      :side-conversation-id="sideConversationId"
      :side-conversation-runtime-map="sideConversationRuntimeMap"
      :side-conversation-unread-map="sideConversationUnreadMap"
      :side-conversation-badge-map="backgroundConversationBadgeMap"
      :create-side-chat-conversation="createSideChatConversation"
      :open-side-chat-new-page="openSideChatNewPage"
      :select-side-chat-conversation="selectSideChatConversation"
      :create-side-conversation-branch-from-turn="createSideConversationBranchFromTurn"
      :close-side-chat-conversations="closeSideChatConversations"
      :config="config"
      :config-tab="configTab"
      :locale-options="localeOptions"
      :current-theme="currentTheme"
      :theme-mode="themeMode"
      :theme-source="themeSource"
      :preset-light-theme="presetLightTheme"
      :preset-dark-theme="presetDarkTheme"
      :generated-theme-controls="generatedThemeControls"
      :generated-theme-tokens="generatedThemeTokens"
      :generated-light-tokens="generatedLightTokens"
      :generated-dark-tokens="generatedDarkTokens"
      :on-refresh-tool-review-message="refreshForegroundConversationMessageById"
      :selected-api-config="selectedApiConfig"
      :tool-api-config="toolApiConfig"
      :base-url-reference="baseUrlReference"
      :refreshing-models="refreshingModels"
      :selected-model-options="selectedModelOptions"
      :model-refresh-ok="selectedModelRefreshOk"
      :model-refresh-error="modelRefreshError"
      :tool-statuses="toolStatuses"
      :personas="personas"
      :assistant-personas="assistantPersonas"
      :user-persona="userPersona"
      :persona-editor-id="personaEditorId"
      :assistant-agent-id="assistantAgentId"
      :selected-persona-editor="selectedPersonaEditor"
      :tool-persona="selectedPersonaEditor"
      :selected-persona-editor-avatar-url="selectedPersonaEditorAvatarUrl"
      :user-persona-avatar-url="userPersonaAvatarUrl"
      :selected-pdf-read-mode="selectedPdfReadMode"
      :background-voice-screenshot-keywords="backgroundVoiceScreenshotKeywords"
      :background-voice-screenshot-mode="backgroundVoiceScreenshotMode"
      :stt-capable-api-configs="sttCapableApiConfigs"
      :avatar-saving="avatarSaving"
      :avatar-error="avatarError"
      :persona-saving="personaSaving"
      :persona-dirty="personaDirty"
      :config-dirty="configDirty"
      :saving="saving"
      :normalize-api-bindings-action="normalizeApiBindingsLocal"
      :hotkey-test-recording="hotkeyTestRecording"
      :hotkey-test-recording-ms="hotkeyTestRecordingMs"
      :hotkey-test-audio="hotkeyTestAudio"
      :microphone-permission-state="microphonePermissionState"
      :microphone-permission-requesting="microphonePermissionRequesting"
      :user-alias="userAlias"
      :selected-persona-name="currentForegroundPersona?.name || t('archives.roleAssistant')"
      :current-chat-workspace-name="chatWorkspaceName"
      :current-chat-workspace-display-name="chatWorkspaceDisplayName"
      :current-chat-workspace-root-path="chatWorkspaceRootPath"
      :current-chat-workspace-autonomous-mode="chatWorkspaceAutonomousMode"
      :current-chat-workspace-team-agent-ids="chatWorkspaceTeamAgentIds"
      :current-chat-workspaces="chatWorkspaceChoices"
      :current-chat-work-mode="chatWorkspaceWorkMode"
      :current-chat-worktree-path="chatWorkspaceWorktreePath"
      :current-chat-worktree-exists="chatWorkspaceWorktreeExists"
      :check-branch-before-send="checkBranchBeforeSend"
      :accept-branch-guard-prompt="acceptBranchGuardPrompt"
      :save-draft-workspaces="saveChatWorkspaces"
      :sync-workspace-branch="syncChatWorkspaceBranch"
      :draft-workspace-git-root-check="checkChatWorkspaceGitRoot"
      :current-chat-agent-id="currentForegroundAgentId"
      :user-avatar-url="userAvatarUrl"
      :selected-persona-avatar-url="currentForegroundPersonaAvatarUrl"
      :chat-persona-name-map="chatPersonaNameMap"
      :chat-persona-avatar-url-map="chatPersonaAvatarUrlMap"
      :chat-mention-entries="chatMentionEntries"
      :selected-chat-mentions="selectedChatMentions"
      :latest-user-text="latestUserText"
      :latest-user-images="latestUserImages"
      :frontend-round-phase="chatFlow.frontendRoundPhase.value"
      :submit-pending="chatFlow.submitPending.value"
      :chat-error-text="chatErrorText"
      :clipboard-images="clipboardImages"
      :queued-attachment-notices="queuedAttachmentNotices"
      :chat-input="chatInput"
      :conversation-call-primary-api-config-id="currentForegroundApiConfigId"
      :preferred-chat-model-id="currentConversationPreferredApiConfigId"
      :tool-review-refresh-tick="toolReviewRefreshTick"
      :terminal-approvals="terminalApprovalConversationItems"
      :terminal-approval-conversation-ids="pendingApprovalConversationIds"
      :list-conversation-terminal-approvals="listConversationTerminalApprovals"
      :terminal-approval-resolving="terminalApprovalResolving"
      :approve-terminal-approval="approveTerminalApproval"
      :deny-terminal-approval="denyTerminalApproval"
      :approve-terminal-approval-for-session="approveTerminalApprovalForSession"
      :approve-terminal-approval-for-workspace="approveTerminalApprovalForWorkspace"
      :plan-mode-enabled="currentConversationPlanModeEnabled"
      :wheelchair-mode-enabled="currentConversationWheelchairModeEnabled"
      :wheelchair-suggestion="wheelchairSuggestion"
      :media-drag-active="mediaDragActive"
      :chatting="chatting"
      :trimming="trimming"
      :trimming-conversation-id="trimmingConversationId"
      :compacting-conversation="compactingConversation"
      :compacting-conversation-id="compactingConversationId"
      :branching-conversation="branchingConversation"
      :forwarding-conversation-selection="forwardingConversationSelection"
      :visible-message-blocks="displayMessageBlocks"
      :chat-has-more-history="hasMoreBackendHistory"
      :chat-loading-older-history="loadingOlderConversationHistory"
      :latest-own-message-align-request="latestOwnMessageAlignRequest"
      :conversation-scroll-to-bottom-request="conversationScrollToBottomRequest"
      :scroll-to-bottom-behavior="scrollToBottomBehavior"
      :current-chat-conversation-id="currentChatConversationId"
      :current-chat-todos="currentChatTodos"
      :current-chat-questions="currentChatQuestions"
      :chat-goal-active="chatGoalActive"
      :goal-dialog-open="goalDialogOpen"
      :goal-saving="goalSaving"
      :goal-error="goalError"
      :active-goal-task="activeGoalTask"
      :recent-goal-task-history="recentGoalTaskHistory"
      :chat-unarchived-conversation-items="chatUnarchivedConversationItems"
      :chat-conversation-items="chatConversationItems"
      :create-conversation-agent-options="createConversationAgentOptions"
      :recipient-options-ready="startupDataReady"
      :default-create-conversation-agent-id="defaultCreateConversationAgentId"
      :archives="archives"
      :selected-archive-id="selectedArchiveId"
      :archive-blocks="archiveBlocks"
      :selected-archive-block-id="selectedArchiveBlockId"
      :archive-has-prev-block="archiveHasPrevBlock"
      :archive-has-next-block="archiveHasNextBlock"
      :archive-messages="archiveMessages"
      :unarchived-conversations="unarchivedConversations"
      :unarchived-blocks="unarchivedBlocks"
      :selected-unarchived-conversation-id="selectedUnarchivedConversationId"
      :selected-unarchived-block-id="selectedUnarchivedBlockId"
      :unarchived-has-prev-block="unarchivedHasPrevBlock"
      :unarchived-has-next-block="unarchivedHasNextBlock"
      :unarchived-messages="unarchivedMessages"
      :delegate-conversations="delegateConversations"
      :delegate-blocks="delegateBlocks"
      :selected-delegate-conversation-id="selectedDelegateConversationId"
      :selected-delegate-block-id="selectedDelegateBlockId"
      :delegate-has-prev-block="delegateHasPrevBlock"
      :delegate-has-next-block="delegateHasNextBlock"
      :delegate-messages="delegateMessages"
      :remote-im-contact-conversations="remoteImContactConversations"
      :remote-im-contact-blocks="remoteImContactBlocks"
      :selected-remote-im-contact-id="selectedRemoteImContactId"
      :selected-remote-im-contact-block-id="selectedRemoteImContactBlockId"
      :remote-im-has-prev-block="remoteImHasPrevBlock"
      :remote-im-has-next-block="remoteImHasNextBlock"
      :remote-im-contact-messages="remoteImContactMessages"
      :message-text="messageText"
      :extract-message-images="extractMessageImages"
      :on-load-older-chat-history="loadOlderConversationHistory"
      :on-load-older-compaction-segment="loadOlderCompactionSegmentHistory"
      :on-load-older-until-message="loadOlderHistoryUntilMessage"
      :memory-list="memoryList"
      :memory-page="memoryPage"
      :memory-page-count="memoryPageCount"
      :paged-memories="pagedMemories"
      :prompt-preview-mode="promptPreviewMode"
      :prompt-preview-loading="promptPreviewLoading"
      :prompt-preview-text="promptPreviewText"
      :prompt-preview-latest-user-text="promptPreviewLatestUserText"
      :prompt-preview-latest-images="promptPreviewLatestImages"
      :prompt-preview-latest-audios="promptPreviewLatestAudios"
      :prompt-preview-conversation-scope="promptPreviewConversationScope"
      :prompt-preview-conversation-id="promptPreviewConversationId"
      :prompt-preview-conversation-options="promptPreviewConversationOptions"
      :prompt-preview-dialog-open="promptPreviewDialogOpen"
      :mark-prompt-preview-dialog-closed="markPromptPreviewDialogClosed"
      :load-prompt-preview="loadPromptPreview"
      :select-prompt-preview-conversation-scope="selectPromptPreviewConversationScope"
      :select-prompt-preview-conversation="selectPromptPreviewConversation"
      :set-memory-dialog-ref="setMemoryDialogRef"
      :set-prompt-preview-dialog-ref="setPromptPreviewDialogRef"
      :set-status="setStatus"
      :attach-tool-review-report="attachToolReviewReport"
      :update-config-tab="(value) => { configTab = value; }"
      :set-ui-language="setUiLanguage"
      :update-persona-editor-id="updatePersonaEditorIdWithNotice"
      :update-selected-persona-id="updateAssistantAgentId"
      :update-selected-pdf-read-mode="updateSelectedPdfReadMode"
      :update-background-voice-screenshot-keywords="updateBackgroundVoiceScreenshotKeywords"
      :update-background-voice-screenshot-mode="updateBackgroundVoiceScreenshotMode"
      :patch-conversation-api-settings="patchConversationApiSettings"
      :patch-chat-settings="patchChatSettings"
      :update-ui-size-scale="updateUiSizeScale"
      :update-github-update-method="updateGithubUpdateMethod"
      :set-theme-mode="setThemeMode"
      :set-theme-source="setThemeSource"
      :set-preset-theme="setPresetTheme"
      :update-generated-theme-controls="updateGeneratedThemeControls"
      :reset-generated-theme="resetGeneratedTheme"
      :refresh-models="refreshModels"
      :on-tools-changed="handleToolsChanged"
      :save-config="saveConfig"
      :update-record-hotkey="updateRecordHotkey"
      :update-record-background-wake-enabled="updateRecordBackgroundWakeEnabled"
      :restore-config="restoreLastSavedConfigSnapshot"
      :add-api-config="addApiConfig"
      :add-persona="addPersona"
      :add-subagent="addSubagent"
      :remove-subagent="removeSubagent"
      :remove-selected-persona="removeSelectedPersona"
      :reset-personas="loadPersonas"
      :save-personas="savePersonas"
      :import-persona-memories="importPersonaMemories"
      :open-conversation-list="openConversationList"
      :open-conversation-summary="openConversationSummary"
      :trim-compact-now="compactNow"
      :open-settings-window="openSettingsWindow"
      :open-prompt-preview="openPromptPreview"
      :open-system-prompt-preview="openSystemPromptPreview"
      :open-memory-viewer="openMemoryViewer"
      :open-runtime-logs="openRuntimeLogsDialog"
      :start-hotkey-record-test="startHotkeyRecordTest"
      :stop-hotkey-record-test="stopHotkeyRecordTest"
      :play-hotkey-record-test="playHotkeyRecordTest"
      :request-microphone-permission="requestMicrophonePermission"
      :capture-hotkey="captureHotkey"
      :summon-chat-now="summonChatWindowFromConfig"
      :save-agent-avatar="saveAgentAvatar"
      :clear-agent-avatar="clearAgentAvatar"
      :update-chat-input="handleChatInputUpdate"
      :add-chat-mention="addChatMention"
      :remove-chat-mention="removeChatMention"
      :update-conversation-preferred-api-config-id="updateConversationPreferredApiConfigId"
      :update-plan-mode-enabled="updatePlanModeEnabled"
      :update-wheelchair-mode-enabled="updateWheelchairModeEnabled"
      :dismiss-wheelchair-suggestion="dismissWheelchairSuggestion"
      :set-side-conversation-list-visible="handleSideConversationListVisibleChange"
      :set-tool-review-panel-open="handleToolReviewPanelOpenChange"
      :open-chat-reader-panel="openChatReaderPanel"
      :set-chat-side-panel-widths="handleChatSidePanelWidthsChange"
      :update-conversation-list-tab="updateConversationListTab"
      :update-chat-left-panel-mode="updateChatLeftPanelMode"
      :update-chat-right-panel-mode="updateChatRightPanelMode"
      :update-chat-monitor-panel-mode="updateChatMonitorPanelMode"
      :remove-clipboard-image="removeClipboardImage"
      :remove-clipboard-image-by-source-key="removeClipboardImageBySourceKey"
      :remove-queued-attachment-notice="removeQueuedAttachmentNotice"
      :pick-attachments="pickChatAttachments"
      :queue-image-attachment="queueImageAttachment"
      :send-chat="sendChatFromCurrentWindow"
      :stop-chat="chatFlow.stopChat"
      :clear-chat-error="clearChatError"
      :refresh-conversation-after-storage-repair="refreshConversationAfterStorageRepair"
      :on-jump-to-conversation-bottom="ensureLatestForegroundTailThenScrollToBottom"
      :on-create-conversation-branch-from-turn="handleCreateConversationBranchFromTurn"
      :open-goal-task-dialog="openGoalTaskDialog"
      :start-goal-task-with-objective="startGoalTaskWithObjective"
      :close-goal-task-dialog="closeGoalTaskDialog"
      :save-goal-task="saveGoalTask"
      :stop-goal-task="stopGoalTask"
      :on-reached-chat-bottom="() => undefined"
      :on-recall-turn="handleRecallTurn"
      :on-regenerate-turn="handleRegenerateTurn"
      :request-recall-mode="requestRecallMode"
      :confirm-plan="handleConfirmPlan"
      :on-lock-chat-workspace="openChatWorkspacePicker"
      :on-switch-conversation="switchChatConversation"
      :on-rename-conversation="renameCurrentConversation"
      :on-archive-conversation="archiveConversationFromList"
      :on-delete-conversation="deleteUnarchivedConversationFromArchives"
      :on-rebind-conversation-recipient="rebindConversationRecipient"
      :on-update-draft-conversation="updateDraftConversation"
      :on-create-conversation="openDraftConversationFromEntry"
      :on-branch-conversation-from-selection="branchConversationFromSelection"
      :on-branch-conversation-from-current="branchConversationFromCurrent"
      :on-forward-conversation-from-selection="forwardConversationFromSelection"
      :on-user-async-delegate-from-selection="userAsyncDelegateFromSelection"
      :on-open-skill-panel="openSkillPlaceholderDialog"
      :load-archives="loadArchives"
      :select-archive="selectArchive"
      :select-archive-block="selectArchiveBlock"
      :select-unarchived-conversation="selectUnarchivedConversation"
      :select-unarchived-conversation-block="selectUnarchivedConversationBlock"
      :select-delegate-conversation="selectDelegateConversation"
      :select-delegate-conversation-block="selectDelegateConversationBlock"
      :select-remote-im-contact-conversation="selectRemoteImContactConversation"
      :select-remote-im-contact-conversation-block="selectRemoteImContactConversationBlock"
      :export-archive="exportArchive"
      :import-archive-file="prepareArchiveImport"
      :unarchive-archive="unarchiveArchive"
      :delete-archive="deleteArchive"
      :delete-unarchived-conversation="deleteUnarchivedConversation"
      :delete-delegate-conversation="deleteDelegateConversation"
      :delete-remote-im-contact-conversation="deleteRemoteImContactConversation"
      :close-memory-viewer="closeMemoryViewer"
      :prev-memory-page="() => { memoryPage--; }"
      :next-memory-page="() => { memoryPage++; }"
      :export-memories="exportMemories"
      :trigger-memory-import="triggerMemoryImport"
      :handle-memory-import-file="handleMemoryImportFile"
      :close-prompt-preview="closePromptPreview"
      :checking-update="checkingUpdate"
      :has-available-update="hasAvailableUpdate"
      :check-update="manualCheckGithubUpdate"
      :open-github="openGithubRepository"
      :last-saved-config-json="lastSavedConfigJson"
      @open-code-review="notifySidebarCodeReview"
    />

    <FirstLaunchOnboarding
      v-if="startupDataReady"
      ref="firstLaunchOnboardingRef"
      :config="config"
      :personas="personas"
      :assistant-agent-id="assistantAgentId"
      :user-alias="userAlias"
      :startup-data-ready="startupDataReady"
      :hide-window-header="hideWindowHeader"
      :build-config-payload="buildConfigPayload"
      :load-bootstrap-snapshot="loadBootstrapSnapshot"
      @initialized="openNewConversationAfterOnboarding"
    />

    <ShellDialogsHost
      :update-dialog-open="updateDialogOpen"
      :update-dialog-title="updateDialogTitle"
      :update-dialog-body="updateDialogBody"
      :update-dialog-kind="updateDialogKind"
      :update-dialog-release-url="updateDialogReleaseUrl"
      :update-dialog-primary-action="updateDialogPrimaryAction"
      :update-progress-percent="updateProgressPercent"
      :update-dialog-skip-version-visible="updateDialogSkipVersionVisible"
      :update-dialog-cancel-update-visible="updateDialogCancelUpdateVisible"
      :update-dialog-cancel-pending="updateCancelPending"
      :portable-pending="portablePending"
      :is-portable-pending="!!portablePending"
      :runtime-logs-dialog-open="runtimeLogsDialogOpen"
      :runtime-logs="runtimeLogs"
      :runtime-logs-loading="runtimeLogsLoading"
      :runtime-logs-error="runtimeLogsError"
      :rewind-confirm-dialog-open="rewindConfirmDialogOpen"
      :rewind-confirm-can-undo-patch="rewindConfirmCanUndoPatch"
      :rewind-confirm-undo-hint="rewindConfirmUndoHint"
      :branch-from-message-confirm-dialog-open="branchFromMessageConfirmDialogOpen"
      :config-save-error-dialog-open="configSaveErrorDialogOpen"
      :config-save-error-dialog-title="configSaveErrorDialogTitle"
      :config-save-error-dialog-body="configSaveErrorDialogBody"
      :config-save-error-dialog-kind="configSaveErrorDialogKind"
      :archive-import-preview-dialog-open="archiveImportPreviewDialogOpen"
      :archive-import-preview="archiveImportPreview"
      :archive-import-running="archiveImportRunning"
      :skill-placeholder-dialog-open="skillPlaceholderDialogOpen"
      @close-update-dialog="closeUpdateDialog"
      @confirm-update-dialog-primary="confirmUpdateDialogPrimary"
      @open-update-release="openUpdateRelease"
      @open-update-repository="openGithubRepository"
      @skip-update-version="skipCurrentUpdateVersion"
      @cancel-update="cancelGithubUpdate"
      @open-portable-pending-dir="openPortablePendingDir"
      @retry-portable-pending="retryPortablePending"
      @dismiss-portable-pending="dismissPortablePending"
      @close-runtime-logs-dialog="closeRuntimeLogsDialog"
      @refresh-runtime-logs="refreshRuntimeLogs"
      @clear-runtime-logs="clearRuntimeLogs"
      @confirm-rewind-with-patch="confirmRewindWithPatch"
      @confirm-rewind-message-only="confirmRewindMessageOnly"
      @cancel-rewind-confirm="cancelRewindConfirm"
      @confirm-branch-from-message="confirmBranchFromMessage"
      @cancel-branch-from-message-confirm="cancelBranchFromMessageConfirm"
      @close-settings-save-error-dialog="closeSettingsSaveErrorDialog"
      @close-archive-import-preview-dialog="closeArchiveImportPreviewDialog"
      @confirm-archive-import="confirmArchiveImport"
      @close-skill-placeholder-dialog="closeSkillPlaceholderDialog"
    />
    <Win10ResizeHandles :enabled="resizeHandlesEnabled" />
    <ChatWorkspacePickerDialog
      :open="chatWorkspacePickerOpen"
      :saving="chatWorkspacePickerSaving"
      :workspaces="chatWorkspaceDraftChoices"
      :access-options="chatWorkspaceAccessOptions"
      :show-git-features="chatWorkspaceShowGitFeatures"
      :autonomous-mode="chatWorkspaceDraftAutonomousMode"
      :work-mode="chatWorkspaceDraftWorkMode"
      :selected-branch="chatWorkspaceDraftBranch"
      :worktree-path="chatWorkspaceDraftWorktreePath"
      :worktree-exists="chatWorkspaceWorktreeExists"
      :worktree-available="chatWorkspaceWorktreeAvailable"
      :worktree-check-message="chatWorkspaceWorktreeCheckMessage"
      :validation-message="chatWorkspaceDraftError"
      :sync-workspace-branch="syncChatWorkspaceBranch"
      @close="closeChatWorkspacePicker"
      @add-workspace="addChatWorkspace"
      @add-secondary="addSecondaryPath"
      @remove-secondary="removeSecondaryPath"
      @update-main-path="setMainPath"
      @set-main="setChatWorkspaceAsMain"
      @set-access="setChatWorkspaceAccessLegacy"
      @set-access-unified="setChatWorkspaceAccess"
      @set-branch="setChatWorkspaceBranch"
      @set-worktree-path="setChatWorkspaceWorktreePath"
      @set-autonomous-mode="setChatWorkspaceAutonomousMode"
      @set-work-mode="setChatWorkspaceWorkMode"
      @remove-workspace="removeChatWorkspace"
      @open-dir="openChatWorkspaceDir"
      @save="saveChatWorkspacePicker"
    />
    <StartupOverlay v-if="startupOverlayVisible" />
    <ConfigStatusToast :text="statusToastText" :tone="statusToastTone" />
    <!-- 招募人格时头像生成失败（快速模型不可用）弹在这里；保存人格的那一张在配置窗口。 -->
    <QuickModelUnavailableCard
      v-if="quickModelUnavailableState"
      :open="true"
      :error="quickModelUnavailableState.error"
      :api-providers="config.apiProviders"
      :model-value="quickModelUnavailableModelId"
      @select="selectQuickModelUnavailable"
      @close="closeQuickModelUnavailable"
    />
    <div
      v-if="messageStoreMigration.visible"
      class="fixed inset-0 z-9999 flex items-center justify-center bg-base-300/90 p-6 backdrop-blur"
    >
      <div class="w-full max-w-2xl rounded-box border border-base-content/10 bg-base-100 p-6 shadow-2xl">
        <div class="text-xl font-semibold">{{ t("config.messageStoreMigration.title") }}</div>
        <div class="mt-2 text-sm opacity-70">{{ messageStoreMigration.message }}</div>
        <progress
          v-if="messageStoreMigration.mode === 'migrating' || messageStoreMigration.mode === 'waiting'"
          class="progress progress-primary mt-5 w-full"
          :value="messageStoreMigration.current"
          :max="Math.max(messageStoreMigration.total, 1)"
        />
        <div v-if="messageStoreMigration.mode === 'migrating'" class="mt-2 text-xs opacity-60">
          {{ messageStoreMigration.current }} / {{ messageStoreMigration.total }}
        </div>
        <div v-if="messageStoreMigration.mode === 'completed'" class="mt-2 text-xs opacity-60">
          {{ t("config.messageStoreMigration.migratedCount") }}: {{ messageStoreMigration.migratedCount }}
          · {{ t("config.messageStoreMigration.discardedCount") }}: {{ messageStoreMigration.discardedCount }}
        </div>
        <div v-if="messageStoreMigration.mode === 'completed'" class="mt-5 flex justify-end">
          <button class="btn btn-primary" @click="confirmMessageStoreMigrationSummary">
            {{ t("config.messageStoreMigration.confirm") }}
          </button>
        </div>
        <div v-if="messageStoreMigration.mode === 'error'" class="mt-5 flex justify-end">
          <button class="btn btn-primary" @click="retryMessageStoreMigration">
            {{ t("config.messageStoreMigration.retry") }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<script lang="ts">
import { computed, defineComponent, onBeforeUnmount, shallowRef } from "vue";
import ConfigStatusToast from "./features/config/components/ConfigStatusToast.vue";
import QuickModelUnavailableCard from "./features/config/components/QuickModelUnavailableCard.vue";
import Win10ResizeHandles from "./features/shell/components/Win10ResizeHandles.vue";
import ChatWorkspacePickerDialog from "./features/chat/components/dialogs/ChatWorkspacePickerDialog.vue";
import AppWindowContent from "./features/shell/components/AppWindowContent.vue";
import AppWindowHeader from "./features/shell/components/AppWindowHeader.vue";
import FirstLaunchOnboarding from "./features/onboarding/FirstLaunchOnboarding.vue";
import ShellDialogsHost from "./features/shell/components/ShellDialogsHost.vue";
import StartupOverlay from "./features/shell/components/StartupOverlay.vue";
import { useChatWindowApp } from "./features/chat/composables/use-chat-window-app";
import { isMobileDevice } from "./features/shared/utils/mobile-device";
import { onTransportNotification, onTransportRemoteChatCommand, transportDraftHostWorkspaces } from "./services/tauri-api";
import type { ShellWorkspaceAccess } from "./types/app";

/** iframe 嵌入且非 VSCode 宿主时隐藏窗口栏：远程前端模式下由宿主壳层提供 header。 */
function isEmbeddedWebHost(): boolean {
  if (typeof window === "undefined") return false;
  if (window.self === window.top) return false;
  const bridgeWindow = window as Window & { acquireVsCodeApi?: unknown };
  const isVscodeHost =
    typeof bridgeWindow.acquireVsCodeApi === "function"
    || window.location.protocol === "vscode-webview:";
  return !isVscodeHost;
}

export default defineComponent({
  name: "ChatWindowApp",
  components: {
    Win10ResizeHandles,
    ChatWorkspacePickerDialog,
    AppWindowContent,
    AppWindowHeader,
    FirstLaunchOnboarding,
    ShellDialogsHost,
    StartupOverlay,
    ConfigStatusToast,
    QuickModelUnavailableCard,
  },
  setup() {
    const app = useChatWindowApp();
    const embedded = isEmbeddedWebHost();
    const chatWorkspaceAccessOptions = computed<ShellWorkspaceAccess[]>(() =>
      app.currentConversationIsRemoteContact?.value
        ? ["read_only", "full_access"]
        : ["approval", "full_access"],
    );
    // 远程联系人没有本地仓库可切：面板不渲染工作树/分支，也不查 git。
    const chatWorkspaceShowGitFeatures = computed(() => !app.currentConversationIsRemoteContact?.value);

    // 开发构建标题栏入口：强制打开首次启动向导（仅 dev 按钮会触发）。
    const firstLaunchOnboardingRef = shallowRef<InstanceType<typeof FirstLaunchOnboarding> | null>(null);
    function openFirstLaunchWizard() {
      firstLaunchOnboardingRef.value?.open();
    }

    // 首次启动初始化完成后的新对话：不继承旧会话的人格与工作区，用刚配置好的默认主助理开一份干净草稿，
    // 并把这份草稿的会话首选模型绑定为第 4 步刚保存的默认模型（静默写入，不弹「模型已切换」）。
    async function openNewConversationAfterOnboarding(payload?: { defaultModelId?: string }) {
      const defaultModelId = String(payload?.defaultModelId || "").trim();
      const conversationId = await app.openDraftConversation({});
      if (!conversationId || !defaultModelId) return;
      await app.updateConversationPreferredApiConfig(defaultModelId, { silent: true });
    }

    // 新建草稿继承「当前会话人格」：与工作区同口径，把当前会话的人格直接传给后端。
    // 仅当当前是普通未归档本地会话时继承；系统通知会话、草稿自身、远程联系人会话都返回空串，
    // 由后端回落默认助理人格。人格若已从清单消失（悬空）同样不传，避免锁死新建。
    function resolveDraftInheritedAgentId(): string {
      const currentId = String(app.currentChatConversationId?.value || "").trim();
      if (!currentId) return "";
      const items = app.chatUnarchivedConversationItems?.value || [];
      const item = items.find(
        (it: { conversationId?: string }) => String(it?.conversationId || "").trim() === currentId,
      );
      if (!item) return "";
      if (item.isSystemNotificationConversation || item.isDraft) return "";
      const agentId = String(item.agentId || "").trim();
      if (!agentId) return "";
      const exists = (app.personas?.value || []).some(
        (p: { id?: string }) => String(p?.id || "").trim() === agentId,
      );
      return exists ? agentId : "";
    }

    // 打开草稿会话：从文件夹分节新建时带该文件夹；标题栏/composer 新建时带当前会话工作区
    function openDraftConversationFromEntry(payload?: { workspaceRootPath?: string } | Record<string, unknown>) {
      const agentId = resolveDraftInheritedAgentId();
      const workspaceRootPath = String((payload as { workspaceRootPath?: string } | undefined)?.workspaceRootPath || "").trim();
      if (workspaceRootPath) {
        const name = workspaceRootPath.replace(/\\/g, "/").replace(/\/+$/, "").split("/").pop() || workspaceRootPath;
        void app.openDraftConversation({
          shellWorkspaces: [{
            id: `conversation-workspace-${Math.random().toString(36).slice(2, 8)}`,
            name,
            path: workspaceRootPath,
            level: "main",
            access: "approval",
            builtIn: false,
          }],
          shellWorkMode: "directory",
          shellAutonomousMode: false,
          agentId,
        });
        return;
      }
      // VS Code 侧边栏等 Web 宿主：顶栏新建默认落在宿主打开的工作区，
      // 而非当前会话工作区；桌面端或宿主未注入工作区时维持原语义。
      const hostWorkspaces = transportDraftHostWorkspaces();
      if (hostWorkspaces.length > 0) {
        void app.openDraftConversation({
          shellWorkspaces: hostWorkspaces,
          shellWorkMode: "directory",
          shellAutonomousMode: false,
          agentId,
        });
        return;
      }
      void app.openDraftConversation({
        shellWorkspaces: (app.chatWorkspaceChoices?.value || []).map((item) => ({
          id: item.id,
          name: item.name,
          path: item.path,
          level: item.level,
          access: item.access,
          builtIn: false,
        })),
        shellWorkMode: app.chatWorkspaceWorkMode?.value,
        shellAutonomousMode: app.chatWorkspaceAutonomousMode?.value,
        agentId,
      });
    }

    // 远程前端模式：手机壳层 header 的会话操作（切换对话列表/新建对话）通过
    // postMessage 转发到这里执行，由电脑 PAI 页面在自己的会话状态上完成操作。
    // 监听与安全校验统一收敛在 tauri-api 的 onTransportRemoteChatCommand。
    if (embedded) {
      const stopRemoteCommands = onTransportRemoteChatCommand((method) => {
        if (method === "toggle-conversation-list") {
          void app.toggleSideConversationList();
        } else if (method === "create-conversation") {
          openDraftConversationFromEntry();
        }
      });
      onBeforeUnmount(stopRemoteCommands);
    }

    // 点击系统通知：后端负责把对话窗口叫到前台，这里负责切到通知携带的那个会话。
    // kind 决定切换链路：远端联系人会话要带回 remoteContactId，其余走本地未归档。
    const stopNotificationActivate = onTransportNotification<{
      conversationId?: string;
      kind?: string;
      remoteContactId?: string;
    }>("notification.activateConversation", (payload) => {
      const conversationId = String(payload?.conversationId || "").trim();
      if (!conversationId) return;
      void app.switchChatConversation({
        conversationId,
        kind: payload?.kind === "remote_im_contact" ? "remote_im_contact" : "local_unarchived",
        remoteContactId: String(payload?.remoteContactId || "").trim() || undefined,
      });
    });
    onBeforeUnmount(stopNotificationActivate);

    // 索引修复完成后重读当前会话，避免「报错卡片消失但内容还是旧的」。
    function refreshConversationAfterStorageRepair() {
      const conversationId = String(app.currentChatConversationId?.value || "").trim();
      if (!conversationId) return;
      void app.switchChatConversation({ conversationId });
    }

    // 头像生成失败卡片：拆出顶层 ref，模板里才能直接解包。
    const {
      state: quickModelUnavailableState,
      currentModelId: quickModelUnavailableModelId,
      selectModel: selectQuickModelUnavailable,
      close: closeQuickModelUnavailable,
    } = app.quickModelUnavailable;

    /**
     * 标题栏那条右面板分界线的按下事件：热区在标题栏，缩放逻辑在 ChatView 里，
     * 这里只做转发。用 shallowRef 存，PointerEvent 不能进深层响应式。
     */
    const paneResizeStart = shallowRef<{ side: "left" | "right"; event: PointerEvent } | null>(null);
    function handleStartPaneResize(side: "left" | "right", event: PointerEvent) {
      paneResizeStart.value = { side, event };
    }

    return {
      ...app,
      paneResizeStart,
      handleStartPaneResize,
      // 有待审批工具请求的会话集合：侧边栏指示位用它点灯
      pendingApprovalConversationIds: computed<Set<string>>(() => app.pendingConversationIds?.value ?? new Set<string>()),
      chatWorkspaceAccessOptions,
      chatWorkspaceShowGitFeatures,
      quickModelUnavailableState,
      quickModelUnavailableModelId,
      selectQuickModelUnavailable,
      closeQuickModelUnavailable,
      hideWindowHeader: embedded || isMobileDevice(),
      openDraftConversationFromEntry,
      firstLaunchOnboardingRef,
      openFirstLaunchWizard,
      openNewConversationAfterOnboarding,
      refreshConversationAfterStorageRepair,
    };
  },
});
</script>
