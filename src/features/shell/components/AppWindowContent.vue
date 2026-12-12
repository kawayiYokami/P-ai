<template>
  <div
    class="window-content"
    :class="viewMode === 'chat'
      ? 'flex flex-col min-h-0 overflow-hidden'
      : viewMode === 'config'
        ? 'p-0 min-h-0 overflow-hidden'
        : 'p-0 min-h-0 overflow-hidden'"
  >
    <ConfigView
      v-if="viewMode === 'config'"
      :config="config"
      :config-tab="configTab"
      :ui-language="config.uiLanguage"
      :locale-options="localeOptions"
      :current-theme="currentTheme"
      :theme-mode="themeMode"
      :theme-source="themeSource"
      :preset-light-theme="presetLightTheme"
      :preset-dark-theme="presetDarkTheme"
      :generated-theme-controls="generatedThemeControls"
      :generated-light-tokens="generatedLightTokens"
      :generated-dark-tokens="generatedDarkTokens"
      :ui-size-scale="config.uiSizeScale ?? 100"
      :selected-api-config="selectedApiConfig"
      :base-url-reference="baseUrlReference"
      :refreshing-models="refreshingModels"
      :model-options="selectedModelOptions"
      :model-refresh-ok="modelRefreshOk"
      :model-refresh-error="modelRefreshError"
      :tool-statuses="toolStatuses"
      :personas="personas"
      :persona-avatar-url-map="chatPersonaAvatarUrlMap"
      :assistant-personas="assistantPersonas"
      :user-persona="userPersona"
      :persona-editor-id="personaEditorId"
      :selected-persona="selectedPersonaEditor"
      :tool-persona="selectedPersonaEditor"
      :selected-persona-avatar-url="selectedPersonaEditorAvatarUrl"
      :user-persona-avatar-url="userPersonaAvatarUrl"
      :pdf-read-mode="selectedPdfReadMode"
      :background-voice-screenshot-keywords="backgroundVoiceScreenshotKeywords"
      :background-voice-screenshot-mode="backgroundVoiceScreenshotMode"
      :stt-capable-api-configs="sttCapableApiConfigs"
      :avatar-saving="avatarSaving"
      :avatar-error="avatarError"
      :persona-saving="personaSaving"
      :persona-dirty="personaDirty"
      :config-dirty="configDirty"
      :saving-config="saving"
      :normalize-api-bindings-action="normalizeApiBindingsAction"
      :hotkey-test-recording="hotkeyTestRecording"
      :hotkey-test-recording-ms="hotkeyTestRecordingMs"
      :hotkey-test-audio-ready="!!hotkeyTestAudio"
      :microphone-permission-state="microphonePermissionState"
      :microphone-permission-requesting="microphonePermissionRequesting"
      :checking-update="checkingUpdate"
      :has-available-update="hasAvailableUpdate"
      :save-config-action="saveConfig"
      :update-record-hotkey-action="updateRecordHotkey"
      :update-record-background-wake-enabled-action="updateRecordBackgroundWakeEnabled"
      :restore-config-action="restoreConfig"
      :last-saved-config-json="lastSavedConfigJson"
      :set-status-action="setStatus"
      @update:config-tab="updateConfigTab"
      @update:ui-language="setUiLanguage"
      @update:persona-editor-id="updatePersonaEditorId"
      @update:pdf-read-mode="updateSelectedPdfReadMode"
      @update:background-voice-screenshot-keywords="updateBackgroundVoiceScreenshotKeywords"
      @update:background-voice-screenshot-mode="updateBackgroundVoiceScreenshotMode"
      @patch-conversation-api-settings="patchConversationApiSettings"
      @patch-chat-settings="patchChatSettings"
      @update:ui-size-scale="updateUiSizeScale"
      @update:github-update-method="updateGithubUpdateMethod"
      @set-theme-mode="setThemeMode"
      @set-theme-source="setThemeSource"
      @set-preset-theme="setPresetTheme"
      @update-generated-theme-controls="updateGeneratedThemeControls"
      @reset-generated-theme="resetGeneratedTheme"
      @refresh-models="refreshModels"
      @add-api-config="addApiConfig"
      @add-persona="addPersona"
      @add-subagent="addSubagent"
      @remove-subagent="removeSubagent"
      @remove-selected-persona="removeSelectedPersona"
      @reset-personas="resetPersonas"
      @save-personas="savePersonas"
      @import-persona-memories="importPersonaMemories"
      @open-conversation-list="openConversationList"
      @open-prompt-preview="openPromptPreview"
      @open-system-prompt-preview="openSystemPromptPreview"
      @open-memory-viewer="openMemoryViewer"
      @open-runtime-logs="openRuntimeLogs"
      @start-hotkey-record-test="startHotkeyRecordTest"
      @stop-hotkey-record-test="stopHotkeyRecordTest"
      @play-hotkey-record-test="playHotkeyRecordTest"
      @request-microphone-permission="requestMicrophonePermission"
      @capture-hotkey="captureHotkey"
      @summon-chat-now="summonChatNow"
      @save-agent-avatar="saveAgentAvatar"
      @clear-agent-avatar="clearAgentAvatar"
      @check-update="checkUpdate"
      @open-github="openGithub"
    />

    <div v-else-if="viewMode === 'chat'" class="relative flex-1 min-h-0">
      <ChatView
        ref="chatViewRef"
        composer-scope="main"
        :api-providers="config.apiProviders"
        :chat-usage-percent="chatUsagePercent"
        :user-alias="userAlias"
        :persona-name="selectedPersonaName"
        :user-avatar-url="userAvatarUrl"
        :assistant-avatar-url="selectedPersonaAvatarUrl"
        :persona-name-map="chatPersonaNameMap"
        :persona-avatar-url-map="chatPersonaAvatarUrlMap"
        :mention-entries="chatMentionEntries"
        :selected-mentions="selectedChatMentions"
        :latest-user-text="latestUserText"
        :latest-user-images="latestUserImages"
        :frontend-round-phase="frontendRoundPhase"
        :submit-pending="submitPending"
        :chat-error-text="chatErrorText"
        :clipboard-images="clipboardImages"
        :queued-attachment-notices="queuedAttachmentNotices"
        :chat-input="chatInput"
        :conversation-call-primary-api-config-id="conversationCallPrimaryApiConfigId"
        :preferred-chat-model-id="preferredChatModelId"
        :tool-review-api-config-id="config.toolReviewApiConfigId || ''"
        :tool-review-refresh-tick="toolReviewRefreshTick"
        :terminal-approvals="terminalApprovals"
        :terminal-approval-conversation-ids="terminalApprovalConversationIds"
        :terminal-approval-resolving="terminalApprovalResolving"
        :chat-model-options="textCapableApiConfigs"
        :plan-mode-enabled="planModeEnabled"
        :wheelchair-mode-enabled="wheelchairModeEnabled"
        :wheelchair-suggestion="wheelchairSuggestion"
        :media-drag-active="mediaDragActive"
        :chatting="chatting"
        :trimming="trimming"
        :trimming-conversation-id="trimmingConversationId"
        :compacting-conversation="compactingConversation"
        :compacting-conversation-id="compactingConversationId"
        :conversation-busy="
          isViewLayerBusy({
            trimming,
            trimmingConversationId,
            compactingConversation,
            compactingConversationId,
            activeConversationId: currentChatConversationId,
            organizingContext: false,
          })
        "
        :frozen="branchingConversation || forwardingConversationSelection"
        :message-blocks="visibleMessageBlocks"
        :has-more-history="chatHasMoreHistory"
        :loading-older-history="chatLoadingOlderHistory"
        :latest-own-message-align-request="latestOwnMessageAlignRequest"
        :conversation-scroll-to-bottom-request="conversationScrollToBottomRequest"
        :scroll-to-bottom-behavior="scrollToBottomBehavior"
        :current-workspace-name="currentChatWorkspaceName"
        :current-workspace-display-name="currentChatWorkspaceDisplayName"
        :current-workspace-root-path="currentChatWorkspaceRootPath"
        :current-workspace-autonomous-mode="currentChatWorkspaceAutonomousMode"
        :current-workspace-work-mode="currentChatWorkMode"
        :current-workspace-worktree-path="currentChatWorktreePath"
        :current-workspace-worktree-exists="currentChatWorktreeExists"
        :current-workspace-branch="currentChatWorkBranch || ''"
        :check-branch-before-send="checkBranchBeforeSend"
        :accept-branch-guard-prompt="acceptBranchGuardPrompt"
        :workspaces="currentChatWorkspaces"
        :config-shell-workspaces="config.shellWorkspaces || []"
        :save-draft-workspaces="saveDraftWorkspaces"
        :sync-workspace-branch="syncWorkspaceBranch"
        :draft-workspace-git-root-check="draftWorkspaceGitRootCheck"
        :active-agent-id="currentChatAgentId"
        :external-agent-ids="externalAgentIds"
        :external-agent-specs="externalAgentSpecs"
        :active-conversation-id="currentChatConversationId"
        :current-todos="currentChatTodos"
        :conversation-question-snapshot="currentChatQuestions"
        :goal-active="chatGoalActive"
        :goal-dialog-open="goalDialogOpen"
        :goal-saving="goalSaving"
        :goal-error="goalError"
        :active-goal-task="activeGoalTask"
        :recent-goal-task-history="recentGoalTaskHistory"
        :unarchived-conversation-items="chatUnarchivedConversationItems"
        :remote-im-contact-conversations="remoteImContactConversations"
        :conversation-items="chatConversationItems || chatUnarchivedConversationItems"
        :create-conversation-agent-options="createConversationAgentOptions"
        :recipient-options-ready="recipientOptionsReady"
        :default-create-conversation-agent-id="defaultCreateConversationAgentId"
        :ide-context-groups="[]"
        :current-theme="currentTheme"
        :side-conversation-list-visible="sideConversationListVisible"
        :initial-tool-review-panel-open="initialToolReviewPanelOpen"
        :pane-resize-start="paneResizeStart"
        :conversation-list-tab="conversationListTab"
        :chat-left-panel-mode="chatLeftPanelMode"
        :chat-right-panel-mode="chatRightPanelMode"
        :chat-right-panel-can-go-back="chatRightPanelCanGoBack"
        :chat-monitor-panel-mode="chatMonitorPanelMode"
        :side-chat-tabs="sideChatTabs"
        :team-member-tabs="teamMemberTabs"
        :active-side-conversation-id="sideConversationId || ''"
        :active-side-conversation-read-only="Boolean(activeSideConversation?.readOnly)"
        :side-chat-panel-enabled="true"
        :secretary-tile="secretaryTile"
        :show-attach-action="true"
        :team-visible="teamManageVisible"
        :team-members="teamMemberStatusItems"
        :team-member-avatar-url-map="chatPersonaAvatarUrlMap"
        :team-recruit-busy="teamManageRecruiting"
        :team-recruit-error="teamManageError"
        @open-side-chat-panel="openSideChatPanel"
        @open-secretary-tile="openSecretaryFromHome"
        @open-team-member="openTeamMemberFromHome"
        @open-team-management="openTeamManagement"
        @recruit-team-member="recruitTeamMemberFromToolbar"
        @update:chat-input="updateChatInput"
        @add-mention="addChatMention"
        @remove-mention="removeChatMention"
        @side-conversation-list-visible-change="setSideConversationListVisible"
        @tool-review-panel-open-change="setToolReviewPanelOpen"
        @open-chat-reader-file="openChatReaderFile"
        @open-chat-reader-directory="openChatReaderDirectory"
        @side-panel-widths-change="setChatSidePanelWidths"
        @side-panel-widths-commit="commitChatSidePanelWidths"
        @update:conversation-list-tab="updateConversationListTab"
        @update:chat-left-panel-mode="updateChatLeftPanelMode"
        @update:chat-right-panel-mode="updateChatRightPanelMode"
        @go-back-chat-right-panel="goBackChatRightPanel"
        @update:chat-monitor-panel-mode="updateChatMonitorPanelMode"
        @select-side-conversation-tab="selectSideChatConversation?.($event)"
        @close-side-conversation-tab="closeSideChatTab"
        @close-side-conversation-tabs-scoped="closeScopedSideChatTabs"
        @open-side-chat-new-page="openSideChatNewPage?.()"
        @remove-clipboard-image="removeClipboardImage"
        @remove-clipboard-image-by-source-key="removeClipboardImageBySourceKey"
        @remove-queued-attachment-notice="removeQueuedAttachmentNotice"
        @pick-attachments="pickAttachments"
        @queue-image-attachment="queueImageAttachment"
        @update:conversation-preferred-api-config-id="updateConversationPreferredApiConfigId"
        @update:plan-mode-enabled="updatePlanModeEnabled"
        @update:wheelchair-mode-enabled="updateWheelchairModeEnabled"
        @dismiss-wheelchair-suggestion="dismissWheelchairSuggestion"
        @send-chat="sendChat"
        @stop-chat="stopChat"
        @clear-chat-error="clearChatError"
        @refresh-conversation-after-storage-repair="refreshConversationAfterStorageRepair"
        @load-older-history="onLoadOlderChatHistory"
        @load-older-compaction-segment="onLoadOlderCompactionSegment"
        @load-older-until-message="onLoadOlderUntilMessage"
        @reached-bottom="onReachedChatBottom"
        @jump-to-conversation-bottom="onJumpToConversationBottom"
        @create-conversation-branch-from-turn="onCreateConversationBranchFromTurn"
        @recall-turn="onRecallTurn"
        @regenerate-turn="onRegenerateTurn"
        @confirm-plan="confirmPlan"
        @trim-conversation="trimCompactNow"
        @open-conversation-list="openConversationList"
        @open-settings="openSettingsWindow"
        @selection-action-copy="() => {}"
        @selection-action-copy-error="() => {}"
        @selection-action-branch="onBranchConversationFromSelection($event)"
        @branch-conversation-from-current="onBranchConversationFromCurrent()"
        @selection-action-forward="onForwardConversationFromSelection($event)"
        @selection-action-delegate="handleUserAsyncDelegateFromSelection"
        @selection-action-share="handleSelectionShareAction($event)"
        @attach-tool-review-report="attachToolReviewReport"
        @lock-workspace="onLockChatWorkspace"
        @open-code-review="$emit('open-code-review')"
        @open-goal-task="openGoalTaskDialog"
        @start-goal-task="startGoalTaskWithObjective"
        @close-goal-task="closeGoalTaskDialog"
        @save-goal-task="saveGoalTask"
        @stop-goal-task="stopGoalTask"
        @timer-saved="setStatus(props.t('config.timer.saved'))"
        @refresh-tool-review-message="onRefreshToolReviewMessage"
        @switch-conversation="onSwitchConversation"
        @rename-conversation="onRenameConversation"
        @toggle-pin-conversation="onToggleConversationPin"
        @archive-conversation="onArchiveConversation"
        @export-conversation="exportConversationShare"
        @branch-conversation="onBranchConversationFromCurrent"
        @delete-conversation="onDeleteConversation"
        @rebind-conversation-recipient="onRebindConversationRecipient"
        @update-draft-conversation="onUpdateDraftConversation"
        @create-conversation="onCreateConversation"
        @approve-terminal-approval="approveTerminalApproval"
        @deny-terminal-approval="denyTerminalApproval"
        @approve-terminal-approval-for-session="approveTerminalApprovalForSession"
        @approve-terminal-approval-for-workspace="approveTerminalApprovalForWorkspace"
      >
        <template #side-chat-panel>
          <div class="flex h-full min-h-0 w-full flex-col">
            <ConversationView
              v-if="sideChatPanelConversationId"
              class="ecall-panel-enter min-h-0 flex-1"
              :subscription-slot="sideChatSubscriptionSlot"
              :conversation-id="sideChatPanelConversationId"
              :external-agent-ids="externalAgentIds"
              :external-agent-specs="externalAgentSpecs"
              :api-config-id="conversationCallPrimaryApiConfigId"
              :agent-id="sideChatAgentId"
              :persona-name="sideChatPersonaName"
              :user-alias="userAlias"
              :user-avatar-url="userAvatarUrl"
              :assistant-avatar-url="sideChatPersonaAvatarUrl"
              :persona-name-map="chatPersonaNameMap"
              :persona-avatar-url-map="chatPersonaAvatarUrlMap"
              :chat-model-options="textCapableApiConfigs"
              :config="config"
              :workspace-name="currentChatWorkspaceDisplayName"
              :workspace-root-path="currentChatWorkspaceRootPath"
              :workspaces="currentChatWorkspaces"
              :workspace-access="currentChatSideWorkspaceAccess"
              :current-theme="currentTheme"
              :terminal-approvals="listConversationTerminalApprovals?.(sideChatPanelConversationId) ?? []"
              :terminal-approval-resolving="terminalApprovalResolving"
              :approve-terminal-approval="(requestId: string, reason?: string) => approveTerminalApproval(requestId, reason)"
              :deny-terminal-approval="(requestId: string, reason?: string) => denyTerminalApproval(requestId, reason)"
              :approve-terminal-approval-for-session="(requestId) => approveTerminalApprovalForSession(requestId)"
              :approve-terminal-approval-for-workspace="(requestId) => approveTerminalApprovalForWorkspace(requestId)"
              :request-recall-mode="requestRecallMode"
              :read-only="Boolean(activeSideConversation?.readOnly)"
              :create-conversation-branch-from-turn="(payload) => createSideConversationBranchFromTurn?.({ ...payload, sourceConversationId: sideChatPanelConversationId })"
              @open-chat-reader-file="openChatReaderFile"
              @open-chat-reader-directory="openChatReaderDirectory"
            />
            <div v-else class="relative flex min-h-0 flex-1 flex-col items-center justify-center gap-5 overflow-hidden px-6">
              <div class="relative flex w-full max-w-80 flex-col items-center gap-5">
                <div v-if="!sideChatTabs.length" class="relative z-10 w-full text-center text-sm font-medium text-base-content/80">
                  {{ t('chat.sideChat.emptyTitle') }}
                </div>
                <!-- 按钮身后的主题色辉光：替代原先三团散在四角的写死光斑 -->
                <div
                  class="pointer-events-none absolute left-1/2 top-1/2 h-56 w-[420px] max-w-[85vw] -translate-x-1/2 -translate-y-1/2 rounded-[100%] bg-primary/10 blur-3xl"
                  aria-hidden="true"
                ></div>
                <button
                  type="button"
                  class="btn btn-lg btn-primary z-10 h-16 w-full max-w-80 rounded-2xl text-base shadow-lg"
                  @click="createSideChatConversation?.(true)"
                >
                  {{ t('chat.sideChat.newPageInContext', { persona: selectedPersonaName }) }}
                </button>
                <button
                  type="button"
                  class="btn btn-lg z-10 h-16 w-full max-w-80 rounded-2xl border-base-300 bg-base-100 text-base shadow-lg hover:bg-base-200"
                  @click="createSideChatConversation?.(false)"
                >
                  {{ t('chat.sideChat.newPageBlank', { persona: selectedPersonaName }) }}
                </button>
              </div>
            </div>
          </div>
        </template>
        <template #team-member-panel>
          <div class="flex h-full min-h-0 w-full flex-col">
            <ConversationView
              v-if="teamMemberPanelConversationId"
              class="ecall-panel-enter min-h-0 flex-1"
              :subscription-slot="teamMemberSubscriptionSlot"
              :conversation-id="teamMemberPanelConversationId"
              :external-agent-ids="externalAgentIds"
              :external-agent-specs="externalAgentSpecs"
              :api-config-id="conversationCallPrimaryApiConfigId"
              :agent-id="sideChatAgentId"
              :persona-name="sideChatPersonaName"
              :user-alias="userAlias"
              :user-avatar-url="userAvatarUrl"
              :assistant-avatar-url="sideChatPersonaAvatarUrl"
              :persona-name-map="chatPersonaNameMap"
              :persona-avatar-url-map="chatPersonaAvatarUrlMap"
              :chat-model-options="textCapableApiConfigs"
              :config="config"
              :workspace-name="currentChatWorkspaceDisplayName"
              :workspace-root-path="currentChatWorkspaceRootPath"
              :workspaces="currentChatWorkspaces"
              :workspace-access="currentChatSideWorkspaceAccess"
              :current-theme="currentTheme"
              :terminal-approvals="listConversationTerminalApprovals?.(teamMemberPanelConversationId) ?? []"
              :terminal-approval-resolving="terminalApprovalResolving"
              :approve-terminal-approval="(requestId: string, reason?: string) => approveTerminalApproval(requestId, reason)"
              :deny-terminal-approval="(requestId: string, reason?: string) => denyTerminalApproval(requestId, reason)"
              :approve-terminal-approval-for-session="(requestId) => approveTerminalApprovalForSession(requestId)"
              :approve-terminal-approval-for-workspace="(requestId) => approveTerminalApprovalForWorkspace(requestId)"
              :request-recall-mode="requestRecallMode"
              :create-conversation-branch-from-turn="(payload) => createSideConversationBranchFromTurn?.({ ...payload, sourceConversationId: teamMemberPanelConversationId })"
              @open-chat-reader-file="openChatReaderFile"
              @open-chat-reader-directory="openChatReaderDirectory"
            />
            <div v-else class="flex min-h-0 flex-1 items-center justify-center px-6 text-center">
              <div class="text-sm text-base-content/60">{{ t('chat.teamMember.empty') }}</div>
            </div>
          </div>
        </template>
      </ChatView>
      <TeamManagementDialog
        :open="teamManageOpen"
        :members="teamManageMembers"
        :agent-options="createConversationAgentOptions"
        :current-agent-id="currentChatAgentId"
        :avatar-url-map="chatPersonaAvatarUrlMap"
        :recruiting="teamManageRecruiting"
        :error-message="teamManageError"
        @close="closeTeamManagement"
        @recruit="handleTeamManageRecruit"
      />
      <div
        v-if="chatBusyOverlay"
        class="absolute inset-0 z-20 flex items-center justify-center bg-base-100/60 backdrop-blur-[1px]"
      >
        <div class="rounded-box border border-base-300 bg-base-100 px-4 py-3 shadow-sm flex flex-col items-center gap-1">
          <span class="loading loading-spinner loading-sm"></span>
          <div class="text-sm">{{ chatBusyOverlay.title }}</div>
          <div class="text-sm opacity-70">{{ chatBusyOverlay.detail }}</div>
        </div>
      </div>
    </div>

    <ArchivesView
      v-else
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
      :user-alias="userAlias"
      :persona-name-map="chatPersonaNameMap"
      :current-theme="currentTheme"
      @load-archives="loadArchives"
      @select-archive="selectArchive"
      @select-archive-block="selectArchiveBlock"
      @select-unarchived-conversation="selectUnarchivedConversation"
      @select-unarchived-block="selectUnarchivedConversationBlock"
      @select-delegate-conversation="selectDelegateConversation"
      @select-delegate-block="selectDelegateConversationBlock"
      @select-remote-im-contact-conversation="selectRemoteImContactConversation"
      @select-remote-im-contact-block="selectRemoteImContactConversationBlock"
      @export-archive="exportArchive"
      @import-archive-file="importArchiveFile"
      @unarchive-archive="unarchiveArchive"
      @delete-archive="deleteArchive"
      @delete-unarchived-conversation="deleteUnarchivedConversation"
      @delete-delegate-conversation="deleteDelegateConversation"
      @delete-remote-im-contact-conversation="deleteRemoteImContactConversation"
    />
    <dialog :ref="memoryDialogVNodeRef" class="modal">
      <MemoryDialog
        :title="t('memory.title')"
        :empty-text="t('memory.empty')"
        :page-text="t('memory.page', { page: memoryPage, total: memoryPageCount })"
        :prev-page-text="t('memory.prevPage')"
        :next-page-text="t('memory.nextPage')"
        :export-text="t('memory.export')"
        :import-text="t('memory.import')"
        :close-text="t('common.close')"
        :memory-list="memoryList"
        :paged-memories="pagedMemories"
        :memory-page="memoryPage"
        :memory-page-count="memoryPageCount"
        @close="closeMemoryViewer"
        @prev-page="prevMemoryPage"
        @next-page="nextMemoryPage"
        @export-memories="exportMemories"
        @trigger-import="triggerMemoryImport"
        @import-file="handleMemoryImportFile"
      />
    </dialog>
    <dialog :ref="promptPreviewDialogVNodeRef" class="modal" @close="markPromptPreviewDialogClosed">
      <PromptPreviewDialog
        v-if="promptPreviewDialogOpen"
        :mode="promptPreviewMode"
        :conversation-scope="promptPreviewConversationScope"
        :loading="promptPreviewLoading"
        :title="promptPreviewMode === 'system' ? t('prompt.systemPreview') : t('prompt.requestPreview')"
        :loading-text="t('common.loading')"
        :empty-hint="t('prompt.emptyHint')"
        :chat-text="t('prompt.chat')"
        :compaction-text="t('prompt.compaction')"
        :archive-text="t('prompt.archive')"
        :local-scope-text="t('prompt.local')"
        :remote-scope-text="t('prompt.remote')"
        :delegate-scope-text="t('prompt.delegate')"
        :conversation-text="t('prompt.conversation')"
        :selected-conversation-id="promptPreviewConversationId"
        :conversation-options="promptPreviewConversationOptions"
        :latest-input-length-text="t('prompt.latestInputLength')"
        :images-text="t('prompt.images')"
        :audios-text="t('prompt.audios')"
        :close-text="t('common.close')"
        :latest-user-text="promptPreviewLatestUserText"
        :latest-images="promptPreviewLatestImages"
        :latest-audios="promptPreviewLatestAudios"
        :text="promptPreviewText"
        @select-mode="loadPromptPreview"
        @select-scope="selectPromptPreviewConversationScope"
        @select-conversation="selectPromptPreviewConversation"
        @close="closePromptPreview"
      />
    </dialog>
    <SelectionShareDialog
      :open="selectionShareDialogOpen"
      :loading="selectionShareDialogLoading"
      :title-text="t('chat.shareDialogTitle')"
      :message-text="t('chat.shareDialogMessage', { count: selectionSharePayload?.count || 0 })"
      :hint-text="selectionShareDialogLoading ? t('common.loading') : t('chat.shareDialogHint')"
      :image-text="t('chat.shareAsImage')"
      :html-text="t('chat.shareAsHtml')"
      :cancel-text="t('common.cancel')"
      @close="closeSelectionShareDialog"
      @export-image="exportSelectionAsImage"
      @export-html="exportSelectionAsHtml"
    />
  </div>
</template>

<script setup lang="ts">
/**
 * 主视图按运行时 viewMode 二选一（见模板 v-if/v-else-if）。静态 import 会让
 * 两个视图同时进每个窗口的首屏：聊天窗口拖着整套配置界面，配置窗口拖着整套
 * 聊天界面。改成按需加载后，每个窗口只拉自己当前要显示的那一个。
 */
import ChatView from "../../chat/views/ChatView.vue";
const ConfigView = defineAsyncComponent(() => import("../../config/views/ConfigView.vue"));
import ConversationView from "../../chat/views/ConversationView.vue";
import { resolveConversationDisplayTitle } from "../../chat/utils/conversation-title";
import { conversationRuntimeBusy } from "../../chat/utils/conversation-item-display";
import type { TerminalApprovalConversationItem } from "../composables/use-terminal-approval";
import type { BranchGuardCheck } from "../../chat/composables/use-chat-branch-guard";
import ArchivesView from "../../archive/views/ArchivesView.vue";
import { FileReaderMissingFileError } from "../../file-reader/file-reader-errors";
import MemoryDialog from "../../memory/components/dialogs/MemoryDialog.vue";
import TeamManagementDialog, { type TeamManageMember } from "../../chat/components/dialogs/TeamManagementDialog.vue";
import { resolveSideConversationPanel, resolveSideConversationTabsToClose } from "../../chat/composables/side-conversation-panel";
import PromptPreviewDialog from "../../chat/components/dialogs/PromptPreviewDialog.vue";
import SelectionShareDialog from "../../chat/components/dialogs/SelectionShareDialog.vue";
import { computed, defineAsyncComponent, ref, type VNodeRef } from "vue";
import type {
  ApiConfigItem,
  ApiProviderConfigItem,
  AppConfig,
  ArchiveSummary,
  ChatConversationOverviewItem,
  ChatMentionEntry,
  ChatMentionTarget,
  ChatMessage,
  ChatMessageBlock,
  ChatTodoItem,
  ChildConversationSummary,
  DelegateConversationSummary,
  RemoteImContactConversationSummary,
  PersonaProfile,
  ShellWorkMode,
  ShellWorkspace,
  ToolLoadStatus,
  UnarchivedConversationSummary,
} from "../../../types/app";
import type { GeneratedThemeControls, GeneratedThemeTokens, ThemeMode, ThemeModeKind, ThemeSourceKind } from "../../shell/theme/theme-types";
import type { AgentPersonaOption } from "../../shared/agent-persona-options";
import type { ChatMonitorPanelMode, ChatRightPanelMode } from "../../chat/composables/chat-ui-layout-storage";
import {
  useChatRightPanelHistory,
  type ChatRightPanelTab,
} from "../../chat/composables/use-chat-right-panel-history";
import type { ConversationQuestionView } from "../../chat/utils/conversation-question";
import { createExclusiveChatViewSubscriptionSlot } from "../../chat/composables/exclusive-chat-view-subscription-slot";
import { isViewLayerBusy } from "../../chat/composables/chat-view-busy";
import {
  buildShareExportFileName,
  generateShareFromBlocks,
} from "../../chat/utils/share-generator";
import {
  invokeTauri,
  saveTransportFileDialog,
  writeTransportBase64File,
  writeTransportClipboardImage,
  writeTransportUtf8TextFile,
} from "../../../services/tauri-api";

type MemoryItem = {
  id: string;
  memoryType: "knowledge" | "skill" | "emotion" | "event";
  judgment: string;
  reasoning: string;
  tags: string[];
  ownerAgentId?: string;
};

type SelectionSharePayload = {
  count: number;
  messageIds: string[];
  blocks: ChatMessageBlock[];
  conversationId?: string;
  exportFormat?: "html" | "png" | "copyPng";
};

const props = defineProps<{
  t: (key: string, params?: Record<string, unknown>) => string;
  viewMode: "chat" | "archives" | "config";
  sideConversationListVisible: boolean;
  initialToolReviewPanelOpen: boolean;
  conversationListTab: "local" | "contact" | "timer";
  chatLeftPanelMode: "local" | "contact" | "timer";
  chatRightPanelMode: ChatRightPanelMode;
  chatMonitorPanelMode: ChatMonitorPanelMode;
  config: AppConfig;
  configTab: "welcome" | "hotkey" | "api" | "mcp" | "skill" | "catalog" | "persona" | "subagent" | "chatSettings" | "notification" | "networkAccess" | "remoteIm" | "usage" | "memory" | "timer" | "logs" | "appearance" | "migration" | "about";
  localeOptions: Array<{ value: "zh-CN" | "en-US" | "zh-TW"; label: string }>;
  currentTheme: string;
  themeMode: ThemeModeKind;
  themeSource: ThemeSourceKind;
  presetLightTheme: string;
  presetDarkTheme: string;
  generatedThemeControls: GeneratedThemeControls;
  generatedLightTokens: GeneratedThemeTokens;
  generatedDarkTokens: GeneratedThemeTokens;
  selectedApiConfig: ApiConfigItem | null;
  baseUrlReference: string;
  refreshingModels: boolean;
  selectedModelOptions: string[];
  modelRefreshOk: boolean;
  modelRefreshError: string;
  toolStatuses: ToolLoadStatus[];
  personas: PersonaProfile[];
  assistantPersonas: PersonaProfile[];
  userPersona: PersonaProfile | null;
  personaEditorId: string;
  selectedPersonaEditor: PersonaProfile | null;
  toolPersona: PersonaProfile | null;
  selectedPersonaEditorAvatarUrl: string;
  userPersonaAvatarUrl: string;
  selectedPdfReadMode: "text" | "image";
  backgroundVoiceScreenshotKeywords: string;
  backgroundVoiceScreenshotMode: "desktop" | "focused_window";
  /** 文本对话模型（扁平，供 :chat-model-options 使用；模型选择器自己读 apiProviders） */
  textCapableApiConfigs: ApiConfigItem[];
  /** 标题栏那条右面板分界线按下：只做转发，真正的缩放逻辑在 ChatView 的面板 composable 里 */
  paneResizeStart?: { side: "left" | "right"; event: PointerEvent } | null;
  sttCapableApiConfigs: ApiConfigItem[];
  avatarSaving: boolean;
  avatarError: string;
  personaSaving: boolean;
  personaDirty: boolean;
  configDirty: boolean;
  saving: boolean;
  normalizeApiBindingsAction: () => void;
  hotkeyTestRecording: boolean;
  hotkeyTestRecordingMs: number;
  hotkeyTestAudio: unknown;
  microphonePermissionState: "granted" | "denied" | "prompt" | "unsupported" | "unknown";
  microphonePermissionRequesting: boolean;
  checkingUpdate: boolean;
  hasAvailableUpdate: boolean;
  setStatus: (text: string) => void;
  attachToolReviewReport: (reportText: string) => void;
  userAlias: string;
  selectedPersonaName: string;
  userAvatarUrl: string;
  selectedPersonaAvatarUrl: string;
  chatPersonaNameMap: Record<string, string>;
  chatPersonaAvatarUrlMap: Record<string, string>;
  chatMentionEntries: ChatMentionEntry[];
  selectedChatMentions: ChatMentionTarget[];
  latestUserText: string;
  latestUserImages: Array<{ mime: string; bytesBase64: string }>;
  frontendRoundPhase: "idle" | "queued" | "waiting" | "streaming";
  submitPending?: boolean;
  chatErrorText: string;
  clipboardImages: Array<{ mime: string; bytesBase64: string; browserSourceKey?: string }>;
  queuedAttachmentNotices: Array<{ id: string; fileName: string; path: string; mime: string; pending?: boolean; browserSourceKey?: string }>;
  chatInput: string;
  conversationCallPrimaryApiConfigId: string;
  preferredChatModelId?: string;
  toolReviewRefreshTick: number;
  terminalApprovals?: TerminalApprovalConversationItem[];
  terminalApprovalConversationIds?: Set<string>;
  /** 按会话取审批请求：侧边/追问面板必须用它取自己会话的，不能复用主会话那份 */
  listConversationTerminalApprovals?: (conversationId: string) => TerminalApprovalConversationItem[];
  terminalApprovalResolving?: boolean;
  approveTerminalApproval: (requestId?: string, reason?: string) => void;
  denyTerminalApproval: (requestId?: string, reason?: string) => void;
  approveTerminalApprovalForSession: (requestId?: string) => void;
  approveTerminalApprovalForWorkspace: (requestId?: string) => void;
  planModeEnabled: boolean;
  wheelchairModeEnabled?: boolean;
  wheelchairSuggestion?: { type: "suggest" | "options"; text: string; options: string[] } | null;
  /** 上下文占用百分比：继续往 ChatView → 输入面板传，标题栏不再需要 */
  chatUsagePercent: number;
  mediaDragActive: boolean;
  chatting: boolean;
  trimming: boolean;
  trimmingConversationId?: string;
  compactingConversation: boolean;
  compactingConversationId?: string;
  branchingConversation: boolean;
  forwardingConversationSelection: boolean;
  visibleMessageBlocks: ChatMessageBlock[];
  chatHasMoreHistory: boolean;
  chatLoadingOlderHistory: boolean;
  latestOwnMessageAlignRequest: number;
  conversationScrollToBottomRequest: number;
  scrollToBottomBehavior: "auto" | "smooth" | "own_top" | "manual" | "follow";
  currentChatWorkspaceName: string;
  currentChatWorkspaceDisplayName: string;
  currentChatWorkspaceRootPath: string;
  currentChatWorkspaceAutonomousMode: boolean;
  currentChatWorkspaces: ShellWorkspace[];
  currentChatWorkMode?: ShellWorkMode;
  currentChatWorkBranch?: string;
  currentChatWorktreePath?: string;
  currentChatWorktreeExists?: boolean;
  checkBranchBeforeSend?: () => Promise<BranchGuardCheck>;
  acceptBranchGuardPrompt?: () => void;
  saveDraftWorkspaces?: (items: ShellWorkspace[], autonomousMode: boolean, workMode: ShellWorkMode, shellWorkBranch?: string, shellWorktreePath?: string) => Promise<void>;
  /** 会话内自己切分支成功后按工作目录同步「本会话工作分支」记录 */
  syncWorkspaceBranch?: (workspacePath: string) => Promise<void>;
  draftWorkspaceGitRootCheck?: (path: string) => Promise<boolean>;
  currentChatAgentId: string;
  currentChatConversationId: string;
  sideConversations?: ChildConversationSummary[];
  sideConversationId?: string;
  sideConversationRuntimeMap?: Record<string, string>;
  sideConversationUnreadMap?: Record<string, number>;
  sideConversationBadgeMap?: Record<string, string>;
  createSideChatConversation?: (withContext?: boolean) => Promise<string> | string;
  openSideChatNewPage?: () => void;
  selectSideChatConversation?: (conversationId: string) => void;
  createSideConversationBranchFromTurn?: (payload: { turnId: string; sourceConversationId?: string }) => Promise<void> | void;
  closeSideChatConversations?: (conversationIds: string[]) => Promise<void> | void;
  currentChatTodos: ChatTodoItem[];
  /** 当前会话的待答题目快照：来源是会话 meta 的 `questions_json` 列 */
  currentChatQuestions?: ConversationQuestionView[];
  chatGoalActive: boolean;
  goalDialogOpen: boolean;
  goalSaving: boolean;
  goalError: string;
  activeGoalTask: {
    taskId: string;
    goal: string;
    why: string;
    todo: string;
    endAtLocal: string;
    remainingHours: number;
  } | null;
  recentGoalTaskHistory: Array<{
    goal: string;
    why: string;
    todo: string;
    durationHours: number;
  }>;
  chatUnarchivedConversationItems: ChatConversationOverviewItem[];
  chatConversationItems?: ChatConversationOverviewItem[];
  createConversationAgentOptions: AgentPersonaOption[];
  recipientOptionsReady?: boolean;
  defaultCreateConversationAgentId: string;
  archives: ArchiveSummary[];
  selectedArchiveId: string;
  archiveBlocks: import("../../../types/app").ConversationBlockSummary[];
  selectedArchiveBlockId?: number | null;
  archiveHasPrevBlock?: boolean;
  archiveHasNextBlock?: boolean;
  archiveMessages: ChatMessage[];
  unarchivedConversations: UnarchivedConversationSummary[];
  unarchivedBlocks: import("../../../types/app").ConversationBlockSummary[];
  selectedUnarchivedConversationId: string;
  selectedUnarchivedBlockId?: number | null;
  unarchivedHasPrevBlock?: boolean;
  unarchivedHasNextBlock?: boolean;
  unarchivedMessages: ChatMessage[];
  delegateConversations: DelegateConversationSummary[];
  delegateBlocks: import("../../../types/app").ConversationBlockSummary[];
  selectedDelegateConversationId: string;
  selectedDelegateBlockId?: number | null;
  delegateHasPrevBlock?: boolean;
  delegateHasNextBlock?: boolean;
  delegateMessages: ChatMessage[];
  remoteImContactConversations: RemoteImContactConversationSummary[];
  remoteImContactBlocks: import("../../../types/app").ConversationBlockSummary[];
  selectedRemoteImContactId: string;
  selectedRemoteImContactBlockId?: number | null;
  remoteImHasPrevBlock?: boolean;
  remoteImHasNextBlock?: boolean;
  remoteImContactMessages: ChatMessage[];
  messageText: (message: ChatMessage) => string;
  extractMessageImages: (message?: ChatMessage) => Array<{ mime: string; bytesBase64?: string; mediaRef?: string }>;
  memoryList: MemoryItem[];
  memoryPage: number;
  memoryPageCount: number;
  pagedMemories: MemoryItem[];
  promptPreviewMode: "chat" | "compaction" | "archive" | "system" | null;
  promptPreviewLoading: boolean;
  promptPreviewText: string;
  promptPreviewLatestUserText: string;
  promptPreviewLatestImages: number;
  promptPreviewLatestAudios: number;
  promptPreviewConversationScope: "local" | "remote" | "delegate";
  promptPreviewConversationId: string;
  promptPreviewConversationOptions: Array<{ conversationId: string; title: string }>;
  loadPromptPreview: (mode: "chat" | "compaction" | "archive") => void;
  selectPromptPreviewConversationScope: (scope: "local" | "remote" | "delegate") => void;
  selectPromptPreviewConversation: (conversationId: string) => void;
  setMemoryDialogRef: (el: Element | null) => void;
  setPromptPreviewDialogRef: (el: Element | null) => void;
  promptPreviewDialogOpen: boolean;
  markPromptPreviewDialogClosed: () => void;
  updateConfigTab: (value: "hotkey" | "api" | "mcp" | "skill" | "catalog" | "persona" | "subagent" | "chatSettings" | "notification" | "networkAccess" | "remoteIm" | "memory" | "timer" | "logs" | "appearance" | "about") => void;
  setUiLanguage: (value: string) => void;
  updatePersonaEditorId: (value: string) => void;
  updateSelectedPdfReadMode: (value: "text" | "image") => void;
  updateBackgroundVoiceScreenshotKeywords: (value: string) => void;
  updateBackgroundVoiceScreenshotMode: (value: "desktop" | "focused_window") => void;
  patchConversationApiSettings: (value: import("../../../types/app").ConversationApiSettingsPatch) => void;
  patchChatSettings: (value: import("../../../types/app").ChatSettingsPatch) => void;
  updateUiSizeScale: (value: number) => void;
  updateGithubUpdateMethod: (value: import("../../../types/app").GithubUpdateMethod) => void;
  setThemeMode: (value: ThemeModeKind) => void;
  setThemeSource: (value: ThemeSourceKind) => void;
  setPresetTheme: (side: ThemeMode, value: string) => void;
  updateGeneratedThemeControls: (patch: Partial<GeneratedThemeControls>) => void;
  resetGeneratedTheme: () => void;
  refreshModels: (provider?: ApiProviderConfigItem | null, options?: { silent?: boolean }) => void;
  saveConfig: () => Promise<boolean> | boolean;
  updateRecordHotkey: (value: string) => Promise<boolean> | boolean;
  updateRecordBackgroundWakeEnabled: (value: boolean) => Promise<boolean> | boolean;
  restoreConfig: () => boolean;
  lastSavedConfigJson: string;
  onToolsChanged: () => void;
  addApiConfig: () => void;
  addPersona: () => void;
  addSubagent: () => void;
  removeSubagent: (agentId: string) => void;
  removeSelectedPersona: () => void;
  resetPersonas: () => Promise<unknown> | unknown;
  savePersonas: () => Promise<boolean> | boolean;
  importPersonaMemories: (payload: { agentId: string; file: File }) => void;
  openConversationList: () => void;
  openConversationSummary: (conversationId: string) => void;
  trimCompactNow: () => Promise<void>;
  openSettingsWindow: () => void;
  openPromptPreview: () => void;
  openSystemPromptPreview: () => void;
  openMemoryViewer: () => void;
  openRuntimeLogs: () => void;
  startHotkeyRecordTest: () => void;
  stopHotkeyRecordTest: () => void;
  playHotkeyRecordTest: () => void;
  requestMicrophonePermission: () => Promise<boolean> | boolean;
  captureHotkey: (value: string) => void;
  summonChatNow: () => void;
  saveAgentAvatar: (input: { agentId: string; mime: string; bytesBase64: string }) => void;
  clearAgentAvatar: (input: { agentId: string }) => void;
  updateChatInput: (value: string) => void;
  addChatMention: (value: ChatMentionTarget) => void;
  removeChatMention: (value: string | { agentId?: string }) => void;
  updateConversationPreferredApiConfigId: (value: string) => void;
  updatePlanModeEnabled: (value: boolean) => void;
  updateWheelchairModeEnabled: (value: boolean) => void;
  dismissWheelchairSuggestion: () => void;
  setSideConversationListVisible: (value: boolean) => void;
  setToolReviewPanelOpen: (value: boolean) => void;
  openChatReaderPanel: () => Promise<void>;
  setChatSidePanelWidths: (value: { leftWidth: number; rightWidth: number }, options?: { syncWindow?: boolean; commit?: boolean }) => void;
  updateConversationListTab: (value: "local" | "contact" | "timer") => void;
  updateChatLeftPanelMode: (value: "local" | "contact" | "timer") => void;
  updateChatRightPanelMode: (value: ChatRightPanelMode) => void;
  updateChatMonitorPanelMode: (value: ChatMonitorPanelMode) => void;
  removeClipboardImage: (index: number) => void;
  removeQueuedAttachmentNotice: (index: number) => void;
  pickAttachments: (kind?: "image" | "file") => void;
  /** 右面板合成的标注图直接入附件队列（与 pickAttachments 同一队列，只是文件由面板画出来） */
  queueImageAttachment: (file: File, browserSourceKey?: string) => Promise<boolean>;
  /** 按浏览器来源键删附件：面板反选/撤销/清空时同步删附件区对应那条 */
  removeClipboardImageBySourceKey: (sourceKey: string) => void;
  sendChat: (overrides?: { text?: string; extraTextBlocks?: string[] }) => void;
  stopChat: () => void;
  clearChatError: () => void;
  refreshConversationAfterStorageRepair: () => void;
  onLoadOlderChatHistory: () => void;
  onLoadOlderCompactionSegment: () => void;
  onLoadOlderUntilMessage: (targetMessageId: string) => void;
  onReachedChatBottom: () => void;
  onJumpToConversationBottom: () => void;
  onCreateConversationBranchFromTurn: (payload: { turnId: string }) => void;
  onRecallTurn: (payload: { turnId: string }) => void;
  onRegenerateTurn: (payload: { turnId: string }) => void;
  requestRecallMode: (payload: {
    turnId: string;
    targetUserMessageId: string;
    conversationId?: string;
  }) => Promise<"with_patch" | "message_only" | "cancel">;
  confirmPlan: (payload: { messageId: string }) => void;
  onLockChatWorkspace: () => void;
  openGoalTaskDialog: () => void;
  startGoalTaskWithObjective: (objective: string) => void;
  closeGoalTaskDialog: () => void;
  saveGoalTask: (payload: { durationHours: number; goal: string; why: string; todo: string }) => void;
  stopGoalTask: () => void;
  onRefreshToolReviewMessage: (payload: { conversationId: string; messageId: string }) => void;
  onSwitchConversation: (payload: { conversationId: string; kind?: "local_unarchived" | "remote_im_contact" | "acp_session"; remoteContactId?: string }) => void;
  onRenameConversation: (payload: { conversationId: string; title: string }) => void;
  onToggleConversationPin: (conversationId: string) => void;
  onArchiveConversation: (conversationId: string) => void;
  onDeleteConversation: (conversationId: string) => void;
  onRebindConversationRecipient: (payload: { conversationId: string; agentId: string }) => void;
  onUpdateDraftConversation: (payload: { conversationId: string; agentId?: string; preferredApiConfigId?: string | null; title?: string | null }) => void;
  onCreateConversation: (input?: { title?: string; agentId?: string; copyCurrent?: boolean; importPath?: string; shellWorkspaces?: ShellWorkspace[]; shellAutonomousMode?: boolean }) => void;
  onBranchConversationFromSelection: (payload: { count: number; messageIds: string[] }) => void;
  onBranchConversationFromCurrent: (sourceConversationId?: string) => void;
  onForwardConversationFromSelection: (payload: { count: number; messageIds: string[]; target: { kind: "local_unarchived" | "remote_im_contact"; conversationId: string; remoteContactId?: string } }) => void;
  onUserAsyncDelegateFromSelection: (payload: { count: number; messageIds: string[]; agentId: string; presetId: string; why: string; goal: string; todo: string; apiConfigId?: string }) => Promise<boolean> | boolean;
  loadArchives: () => void;
  selectArchive: (id: string) => void;
  selectArchiveBlock: (blockId?: number | null) => void;
  selectUnarchivedConversation: (id: string) => void;
  selectUnarchivedConversationBlock: (blockId?: number | null) => void;
  selectDelegateConversation: (id: string) => void;
  selectDelegateConversationBlock: (blockId?: number | null) => void;
  selectRemoteImContactConversation: (id: string) => void;
  selectRemoteImContactConversationBlock: (blockId?: number | null) => void;
  exportArchive: (payload: { format: "markdown" | "json" }) => void;
  importArchiveFile: (file: File) => void;
  unarchiveArchive: (id: string) => void;
  deleteArchive: (id: string) => void;
  deleteUnarchivedConversation: (id: string) => void;
  deleteDelegateConversation: (id: string) => void;
  deleteRemoteImContactConversation: (id: string) => void;
  closeMemoryViewer: () => void;
  prevMemoryPage: () => void;
  nextMemoryPage: () => void;
  exportMemories: () => void;
  triggerMemoryImport: () => void;
  handleMemoryImportFile: (event: Event) => void;
  closePromptPreview: () => void;
  checkUpdate: () => void;
  openGithub: () => void;
}>();
const sideChatSubscriptionSlot = createExclusiveChatViewSubscriptionSlot();
// 队员面板是独立面板，需要自己的独占订阅槽；与追问面板共用会互相顶掉
const teamMemberSubscriptionSlot = createExclusiveChatViewSubscriptionSlot();
/**
 * 外部智能体执行者的智能体 id 集合。
 * 这些智能体的会话由外部智能体执行，模型与档位由它决定，输入区不摆内部模型选择器。
 */
const externalAgentIds = computed(() =>
  (props.personas || [])
    .filter((persona) => !!persona?.external)
    .map((persona) => String(persona.id || "").trim())
    .filter(Boolean),
);
/**
 * 外部智能体配置，按智能体 id 索引。
 *
 * 输入区要摆「这个外部智能体自己的模型清单」，清单就存在这份配置里（`external.models`），
 * 不必每次开会话再起一次外部智能体去问。
 */
const externalAgentSpecs = computed(() => {
  const specs: Record<string, NonNullable<PersonaProfile["external"]>> = {};
  for (const persona of props.personas || []) {
    const id = String(persona?.id || "").trim();
    if (!id || !persona?.external) continue;
    specs[id] = persona.external;
  }
  return specs;
});
const memoryDialogVNodeRef: VNodeRef = (el) => {
  props.setMemoryDialogRef((el as Element | null) ?? null);
};

const promptPreviewDialogVNodeRef: VNodeRef = (el) => {
  props.setPromptPreviewDialogRef((el as Element | null) ?? null);
};

const chatViewRef = ref<{
  exitMessageSelectionMode: () => void;
  finishLaunchDelegate?: (ok: boolean) => void;
  showTransientNotice: (text: string, tone?: "default" | "error" | "info") => void;
  openFileInReader: (path: string, line?: number) => Promise<void>;
  openDirectoryInReader: (path: string) => Promise<boolean>;
  /** 文件阅读器当前激活的文件路径；右面板历史靠它把「哪个文件」记成标签标识。 */
  activePath?: string;
} | null>(null);

/** 当前打开的追问会话记录；侧边面板的人格、头像与发送人格都以它为准。 */
const activeSideConversation = computed(() => {
  const id = String(props.sideConversationId || "").trim();
  if (!id) return null;
  return (props.sideConversations || []).find(
    (conversation) => String(conversation.conversationId || "").trim() === id,
  ) || null;
});

/** 追问会话自己的执行人格；拿不到时退回主会话人格，保持旧行为。 */
const sideChatAgentId = computed(() => {
  const ownAgentId = String(activeSideConversation.value?.agentId || "").trim();
  return ownAgentId || String(props.currentChatAgentId || "").trim();
});

const sideChatPersonaName = computed(() => {
  const agentId = sideChatAgentId.value;
  const ownName = agentId ? String(props.chatPersonaNameMap?.[agentId] || "").trim() : "";
  return ownName || props.selectedPersonaName;
});

const sideChatPersonaAvatarUrl = computed(() => {
  const agentId = sideChatAgentId.value;
  const ownAvatar = agentId ? String(props.chatPersonaAvatarUrlMap?.[agentId] || "").trim() : "";
  return ownAvatar || props.selectedPersonaAvatarUrl;
});

/** 一个侧会话该长什么标签：追问与队员共用同一套派生，只在最后按归属分给两个面板。 */
function buildSideConversationTab(conversation: ChildConversationSummary) {
  const teamName = String(conversation.teamName || "").trim();
  // 归属只看角色名有没有值：编号已经不下发，也不再拿它当判据。
  // 队员标签不挂胶囊；普通追问保持对话图标。
  const panel = resolveSideConversationPanel(teamName);
  const isTeamMember = panel === "teamMember";
  const isSecretary = !isTeamMember && Boolean(conversation.readOnly);
  // 所有追问都优先用会话自己的人格头像；没头像时队员退回队员图标、普通追问保持对话图标。
  const teamAgentId = String(conversation.agentId || "").trim();
  // 队员名用后端算好的名册显示名（teamName，如「莫娜 #1」）；人格名只是兜底，
  // 一旦优先取人格名就会把多实例编号覆盖掉。会话标题已改为自动生成的内容标题，不再承载名字。
  const teamPersonaName = teamAgentId
    ? String(props.chatPersonaNameMap?.[teamAgentId] || "").trim()
    : "";
  const teamDisplayName = teamName || teamPersonaName;
  let teamAgentAvatarUrl = teamAgentId
    ? String(props.chatPersonaAvatarUrlMap?.[teamAgentId] || "").trim()
    : "";
  // agentId缺失或头像尚未缓存时，按队员名反查人格头像兜底，避免磁贴长期挂默认图标。
  if (!teamAgentAvatarUrl && teamName) {
    const nameMap = props.chatPersonaNameMap || {};
    const avatarMap = props.chatPersonaAvatarUrlMap || {};
    for (const [pid, pname] of Object.entries(nameMap)) {
      if (String(pname || "").trim() === teamName) {
        const url = String(avatarMap[pid] || "").trim();
        if (url) {
          teamAgentAvatarUrl = url;
          break;
        }
      }
    }
  }
  return {
    key: String(conversation.conversationId || "").trim(),
    // 标题统一走降级链（标题 → 摘要标题 → 时间 → 人格名），不在调用侧自己拼。
    // 队员会话例外：标签上写的是「这是谁的会话」，名字优先用名册显示名，
    // 会话标题留给自动生成的内容标题，不拿来当队员名。
    label: isTeamMember && teamDisplayName
      ? teamDisplayName
      : resolveConversationDisplayTitle(conversation, {
          untitledLabel: props.t("chat.untitledConversation"),
        }),
    // 降级链要用的原始字段：磁贴那边还要再算一次，不能拿已兜底过的 label 当标题
    rawTitle: String(conversation.title || "").trim(),
    summaryTitle: String((conversation as { summaryTitle?: string }).summaryTitle || "").trim(),
    updatedAt: String(conversation.updatedAt || "").trim(),
    lastMessageAt: String((conversation as { lastMessageAt?: string }).lastMessageAt || "").trim(),
    // 队员的卡片头标直接写队员名（优先名册显示名），不再统一叫「追问」；普通追问保持原样。
    cardLabel: teamName ? teamDisplayName || teamName : props.t("chat.sideChat.title"),
    // 队员会话的归属人格：首页队员磁贴按它取头像
    agentId: teamAgentId,
    runtimeState: String(conversation.runtimeState || "").trim(),
    // 队员手上在办的那条议题，以及他自己的运行时状态：磁贴有议题时显示议题状态，
    // 没有时退回后者。两个都由后端算好，这里不做角色名匹配。
    activeIssue: conversation.activeIssue,
    memberState: String(conversation.memberState || "").trim(),
    // 忙碌态转圈只看会话调度：运行态在跑就转，其余一律不转。
    // 不用 memberState——那份是父概览快照里的值，子会话（追问与队员同属 side_chat）
    // 不进概览广播，跑完了它也不会回落，转圈会一直挂着。
    busy: conversationRuntimeBusy(conversation.runtimeState as Parameters<typeof conversationRuntimeBusy>[0]),
    icon: isSecretary
      ? ("scroll-text" as const)
      : teamAgentAvatarUrl
        ? undefined
        : isTeamMember
          ? ("user-round" as const)
          : ("message-square-more" as const),
    iconSrc: isSecretary ? undefined : teamAgentAvatarUrl || undefined,
    // 溢出卡片里放的是最近两条消息；这一页是谁在跑由图标表达，不再单独占一行文字。
    previewMessages: conversation.previewMessages || [],
    // 溢出卡片上的标题：会话有真标题就用它，没有就写「未命名会话」。
    // 不用 label——label 的降级链在没标题时会退到时间，卡片上不该出现时间。
    cardTitle: isTeamMember
      ? teamDisplayName || teamName || ""
      : String(conversation.title || "").trim() || props.t("chat.untitledConversation"),
    // 队员与秘书标签不给关闭入口
    closeable: !isTeamMember && !isSecretary,
    // 归属判据只有一条：角色名有没有值。两个面板各自按它过滤，不再共用一个列表。
    panel,
  };
}

/** 追问与队员的完整标签集，仅供下面两个面板各自过滤，不直接喂任何面板 */
const sideConversationTabs = computed(() => (props.sideConversations || []).map(buildSideConversationTab));

/** 追问面板：只留普通追问。队员会话从这里移出去，避免两个面板共用一个列表。 */
const sideChatTabs = computed(() => sideConversationTabs.value.filter((tab) => tab.panel === "sideChat"));

/** 队员面板：只留队员会话 */
const teamMemberTabs = computed(() => sideConversationTabs.value.filter((tab) => tab.panel === "teamMember"));

/**
 * 两个面板共用同一个激活会话 id，各有各的会话范围。
 * 渲染前必须判断「激活会话是否属于本面板」，否则追问面板里会显示着某个队员的会话。
 */
const activeSideConversationPanel = computed(() =>
  resolveSideConversationPanel(activeSideConversation.value?.teamName),
);

/** 追问面板该显示的会话：激活的是队员时本面板没有可显示会话，落到自己的空态 */
const sideChatPanelConversationId = computed(() =>
  activeSideConversationPanel.value === "sideChat" ? String(props.sideConversationId || "").trim() : "",
);

/** 队员面板该显示的会话：只有激活的是队员时才显示 */
const teamMemberPanelConversationId = computed(() =>
  activeSideConversationPanel.value === "teamMember" ? String(props.sideConversationId || "").trim() : "",
);

/**
 * 首页队员状态表数据：按队员磁贴的字段形状映射。
 * 头像不在这里查——磁贴自己按 agentId 去 avatarUrlMap 里取，无人格头像时用名字首字兜底。
 */
const teamMemberStatusItems = computed(() => {
  const tabs = teamMemberTabs.value;
  if (tabs.length > 0) {
    return tabs.map((tab) => ({
      conversationId: String(tab.key || "").trim(),
      // 传原始标题与降级链需要的字段，标题由磁贴统一算，不在这里预先兜底成「追问」
      title: String(tab.rawTitle || "").trim(),
      summaryTitle: String(tab.summaryTitle || "").trim(),
      updatedAt: String(tab.updatedAt || "").trim(),
      lastMessageAt: String(tab.lastMessageAt || "").trim(),
      teamName: String(tab.cardLabel || "").trim(),
      agentId: String(tab.agentId || "").trim(),
      agentName: tab.agentId ? String(props.chatPersonaNameMap?.[tab.agentId] || "").trim() : "",
      runtimeState: String(tab.runtimeState || "").trim(),
      // 在办议题与运行时三态：有议题时磁贴显示议题状态，没有才显示后者
      activeIssue: tab.activeIssue,
      memberState: String(tab.memberState || "").trim(),
    }));
  }
  // 远程私聊队长：名册随联系人会话摘要下发，没有会话级状态字段
  return teamManageMembers.value.map((member: TeamManageMember) => ({
    conversationId: member.conversationId,
    title: member.title,
    teamName: member.teamName,
    agentId: String(member.agentId || "").trim(),
    agentName: String(member.agentName || "").trim(),
  }));
});

/** 首页「追问」入口磁贴：只切面板，新建入口留在追问面板里（右上角 ＋ 与空态两个按钮） */
function openSideChatPanel() {
  props.updateChatRightPanelMode("sideChat");
}

const currentRemoteContactConversation = computed(() =>
  (props.remoteImContactConversations || []).find(
    (item) => String(item?.conversationId || "").trim() === String(props.currentChatConversationId || "").trim(),
  ) || null,
);

// 侧聊/组员面板的输入区只承载本地权限档；远程只读在工作区面板单独展示，这里不引入第三档。
const currentChatSideWorkspaceAccess = computed<"approval" | "full_access">(() =>
  (props.currentChatWorkspaces || []).find((item) => item.level === "main")?.access === "full_access"
    ? "full_access"
    : "approval",
);

const isGroupChatConversation = computed(() =>
  String(
    currentRemoteContactConversation.value?.remoteContactType
    || (currentOverviewItem.value as any)?.remoteContactType
    || "",
  ).trim().toLowerCase() === "group",
);

const secretarySideConversation = computed(() =>
  (props.sideConversations || []).find(
    (item) => !String(item.teamName || "").trim() && Boolean(item.readOnly),
  ) || null,
);

const secretaryTile = computed(() => {
  const sec = secretarySideConversation.value;
  if (!isGroupChatConversation.value && !sec) return null;
  const contactName = String(
    currentRemoteContactConversation.value?.contactDisplayName
    || currentRemoteContactConversation.value?.title
    || "",
  ).trim();
  const title = String(sec?.title || "").trim() || (contactName ? `秘书 · ${contactName}` : "秘书");
  return {
    conversationId: String(sec?.conversationId || "").trim(),
    label: title,
    unreadCount: Number(sec?.unreadCount || 0) || 0,
    busy: conversationRuntimeBusy(sec?.runtimeState as Parameters<typeof conversationRuntimeBusy>[0]),
  };
});

/** 首页「秘书」磁贴：切到追问面板并直接激活秘书会话 */
function openSecretaryFromHome() {
  props.updateChatRightPanelMode("sideChat");
  const id = String(secretarySideConversation.value?.conversationId || "").trim();
  if (id) {
    props.selectSideChatConversation?.(id);
  }
}

/** 首页队员状态表点某一格：切到队员面板并激活该队员会话（列会话、点会话、开会话） */
function openTeamMemberFromHome(conversationId: string) {
  const id = String(conversationId || "").trim();
  if (!id) return;
  props.updateChatRightPanelMode("teamMember");
  props.selectSideChatConversation?.(id);
}

/** 队伍管理：名册直接读追问列表里的队员标记（teamName 非空），招募开关走工作区状态 */
const currentOverviewItem = computed(() =>
  (props.chatUnarchivedConversationItems || []).find(
    (item) => String(item.conversationId || "").trim() === String(props.currentChatConversationId || "").trim(),
  ) || null,
);

/** 与后端 conversation_meta_can_own_team_roster 同语义：chat 或远程私聊可拥有队伍名册；追问/delegate/群聊不。 */
const conversationCanOwnTeamRoster = (item: any): boolean => {
  if (!item) return false;
  if (item.isDraft) return false;
  if (String(item.parentConversationId || "").trim()) return false;
  if (String(item.kind || "") === "remote_im_contact") {
    return String(item.remoteContactType || "").trim().toLowerCase() === "private";
  }
  return String(item.conversationKind || "chat").trim() === "chat";
};

const teamManageVisible = computed(() => {
  const id = String(props.currentChatConversationId || "").trim();
  if (!id) return false;
  return conversationCanOwnTeamRoster(currentOverviewItem.value);
});

const teamManageMembers = computed(() => {
  const overviewItem = currentOverviewItem.value as any;
  // 远程私聊队长：队员名单随联系人会话摘要下发。
  if (overviewItem && String(overviewItem.kind || "") === "remote_im_contact") {
    return (Array.isArray(overviewItem.teamMembers) ? overviewItem.teamMembers : [])
      .map((member: any) => {
        const name = String(member.name || "").trim();
        return {
          conversationId: String(member.conversationId || "").trim(),
          title: name,
          teamName: name,
          agentId: "",
          // 远程摘要没有 agent_id，角色名就是人格名，招募列表按它挡重复角色。
          agentName: name,
        };
      })
      .filter((member: { conversationId: string; teamName: string }) => member.conversationId && member.teamName !== "");
  }
  // 名册顺序就是招募顺序：后端的 childConversationIds 与成员数组都按建立次序排列，不再按编号排序。
  return (props.sideConversations || [])
    .filter((item) => String(item.teamName || "").trim() !== "")
    .map((item) => {
      const agentId = String(item.agentId || "").trim();
      return {
        conversationId: String(item.conversationId || "").trim(),
        title: String(item.title || "").trim(),
        teamName: String(item.teamName || "").trim(),
        agentId,
        agentName: agentId ? String(props.chatPersonaNameMap?.[agentId] || "").trim() : "",
      };
    });
});

const teamManageOpen = ref(false);
const teamManageRecruiting = ref(false);
const teamManageError = ref("");

/**
 * 队伍页入口。首页的「队伍」磁贴已按要求删除，界面现在没有任何地方调用它，
 * 因此队伍管理弹窗在界面上打不开：招募与请离只剩 LLM 的 team_recruit 工具这一条路。
 * 链路本身保留不删，将来要恢复入口时接回去就是一行调用。
 */
/**
 * 首页队员状态表右上角「更多」：进右栏的队员面板，看队员会话。
 * 队伍管理弹窗已废弃，界面不再从任何入口打开它；队员会话在右栏直接读。
 */
function openTeamManagement() {
  props.updateChatRightPanelMode("teamMember");
  // 面板按「激活会话属于本面板」决定显示哪个会话：还没激活时就落第一个队员会话，
  // 否则切过去只会看到一排空 tab。
  if (!teamMemberPanelConversationId.value) {
    const firstTab = teamMemberTabs.value[0];
    const firstKey = String(firstTab?.key || "").trim();
    if (firstKey) props.selectSideChatConversation?.(firstKey);
  }
}

function closeTeamManagement() {
  if (teamManageRecruiting.value) return;
  teamManageOpen.value = false;
}

/**
 * 用户主动招募：逐个招募，失败即停并报错。
 * 返回成功建出的队员会话 id（界面招募靠它切到新会话；工具入口不传时不关心返回值）。
 */
async function handleTeamManageRecruit(agentIds: string[] | string): Promise<string[]> {
  const conversationId = String(props.currentChatConversationId || "").trim();
  const targets = (Array.isArray(agentIds) ? agentIds : [agentIds])
    .map((id) => String(id || "").trim())
    .filter(Boolean);
  if (!conversationId || targets.length === 0) return [];
  if (teamManageRecruiting.value) return [];
  teamManageRecruiting.value = true;
  teamManageError.value = "";
  const createdConversationIds: string[] = [];
  try {
    // 用户招募不受招募开关限制，逐个招募，失败即停并报错
    for (const agentId of targets) {
      const output = await invokeTauri<{ conversationId?: string }>("conversation.teamRecruit", { conversationId, agentId });
      const createdId = String(output?.conversationId || "").trim();
      if (createdId) createdConversationIds.push(createdId);
    }
  } catch (error) {
    teamManageError.value = error instanceof Error ? error.message : String(error);
  } finally {
    teamManageRecruiting.value = false;
  }
  return createdConversationIds;
}

/**
 * 队员栏加号下拉里选中某个智能体：走同一条招募命令，建好就直接切到那名队员的会话。
 * 失败的可见反馈只有一处——原因经 teamManageError 原样摊在下拉里，面板不收起，原地可重试。
 * 拿不到新会话 id 时刷新名册就留在列表（后端已广播名册变更），不猜目标会话。
 */
async function recruitTeamMemberFromToolbar(agentId: string) {
  if (teamManageRecruiting.value) return;
  const createdConversationIds = await handleTeamManageRecruit([agentId]);
  const createdConversationId = String(createdConversationIds[0] || "").trim();
  if (createdConversationId) {
    openTeamMemberFromHome(createdConversationId);
    return;
  }
  // 没建出会话、后端也没留下原因（比如当前会话还没激活）：不能静默收场，
  // 补一条泛化提示，下拉保持打开，用户看得见也点得动重试。
  if (!String(teamManageError.value || "").trim()) {
    teamManageError.value = props.t("chat.teamMember.recruitFailedGeneric");
  }
}

function closeSideChatTab(conversationId: string) {
  return props.closeSideChatConversations?.([conversationId]);
}

/**
 * 关闭类操作（左侧全部、右侧全部、关闭其他）只在被点击标签所属的面板里生效。
 * 拆分之后两个面板各有一组标签，若跨面板关闭，用户会在看不见的那一栏里丢东西。
 */
function closeScopedSideChatTabs(conversationId: string, scope: "left" | "right" | "others") {
  const ids = resolveSideConversationTabsToClose(sideConversationTabs.value, conversationId, scope);
  if (ids.length === 0) return;
  return props.closeSideChatConversations?.(ids);
}

function closeSideChatTabsToLeft(conversationId: string) {
  return closeScopedSideChatTabs(conversationId, "left");
}

function closeSideChatTabsToRight(conversationId: string) {
  return closeScopedSideChatTabs(conversationId, "right");
}

function closeOtherSideChatTabs(conversationId: string) {
  return closeScopedSideChatTabs(conversationId, "others");
}

function showChatNotice(text: string, tone: "default" | "error" | "info" = "info") {
  chatViewRef.value?.showTransientNotice?.(text, tone);
}

/**
 * 正在把阅读器切到某个文件的过程中。
 *
 * 打开文件是异步的：先把右面板切成 reader，阅读器的 activePath 却还是上一次那个文件，
 * 历史 watcher 会在这一瞬间把「旧文件」记成一次浏览，栈里就多出一条用户没看过的页
 * （从队员会话点文档、后退却落到上一个文档就是它）。切的过程中一律不记账，
 * 等阅读器真的落到目标文件再记。
 */
const readerOpenPendingCount = ref(0);
const readerOpenPending = computed(() => readerOpenPendingCount.value > 0);
let readerOpenRequestToken = 0;

async function openChatReaderFile(path: string, line?: number) {
  const requestToken = ++readerOpenRequestToken;
  readerOpenPendingCount.value += 1;
  try {
    await props.openChatReaderPanel();
    if (requestToken !== readerOpenRequestToken) return;
    const chatView = chatViewRef.value;
    if (!chatView) throw new Error("文件阅读面板尚未就绪");
    await chatView.openFileInReader(path, line);
  } catch (error) {
    if (requestToken !== readerOpenRequestToken) return;
    // 目标已经不在：给一条会自己消失的 info，不摆成事故。
    if (error instanceof FileReaderMissingFileError) {
      const normalized = String(path || "").replace(/\\/g, "/");
      const name = normalized.slice(normalized.lastIndexOf("/") + 1) || normalized;
      showChatNotice(props.t("status.openLinkMissing", { name }), "info");
    } else {
      showChatNotice(props.t("status.openLinkFailed", { err: String(error) }), "error");
    }
  } finally {
    readerOpenPendingCount.value = Math.max(0, readerOpenPendingCount.value - 1);
  }
}

async function openChatReaderDirectory(path: string, line?: number) {
  const requestToken = ++readerOpenRequestToken;
  readerOpenPendingCount.value += 1;
  try {
    await props.openChatReaderPanel();
    if (requestToken !== readerOpenRequestToken) return;
    const chatView = chatViewRef.value;
    if (!chatView) throw new Error("文件阅读面板尚未就绪");
    const openedAsDirectory = await chatView.openDirectoryInReader(path);
    if (requestToken !== readerOpenRequestToken) return;
    if (!openedAsDirectory) {
      // 无扩展名但不是目录（如 Makefile）：回退按文件打开
      await chatView.openFileInReader(path, line);
    }
  } catch (error) {
    if (requestToken !== readerOpenRequestToken) return;
    if (error instanceof FileReaderMissingFileError) {
      const normalized = String(path || "").replace(/\\/g, "/");
      const name = normalized.slice(normalized.lastIndexOf("/") + 1) || normalized;
      showChatNotice(props.t("status.openLinkMissing", { name }), "info");
    } else {
      showChatNotice(props.t("status.openLinkFailed", { err: String(error) }), "error");
    }
  } finally {
    readerOpenPendingCount.value = Math.max(0, readerOpenPendingCount.value - 1);
  }
}

// ==================== 右面板浏览历史 ====================

/**
 * 当前标签：种类 + 标识。
 *
 * 文件看文件阅读器激活的那个文件，追问/队员会话各自看本面板激活的会话 id，
 * 首页、工具审查、看板、内置浏览器这类页没有标识。文件面板还没挂载或还没恢复完时 id 为空，
 * 那一次不算浏览，避免把尚未落定的空状态记成上一页。
 */
function currentChatRightPanelTab(): ChatRightPanelTab {
  const mode = props.chatRightPanelMode;
  if (mode === "reader") {
    return { kind: "file", id: String(chatViewRef.value?.activePath || "").trim() };
  }
  if (mode === "sideChat") {
    return { kind: "sideChat", id: sideChatPanelConversationId.value };
  }
  if (mode === "teamMember") {
    return { kind: "teamMember", id: teamMemberPanelConversationId.value };
  }
  if (mode === "monitor") return { kind: "monitor", id: "" };
  if (mode === "kanban") return { kind: "kanban", id: "" };
  if (mode === "browser") return { kind: "browser", id: "" };
  return { kind: "home", id: "" };
}

/** 打开某个标签；返回 false 表示这一页已经打不开（会话被删一类），清掉该返回目标。 */
function openChatRightPanelTab(tab: ChatRightPanelTab): boolean {
  if (tab.kind === "file") {
    if (!tab.id) return false;
    // 打开失败会在聊天区提示，返回状态仍按已切换收口，不把用户卡在原地
    void openChatReaderFile(tab.id);
    return true;
  }
  if (tab.kind === "sideChat" || tab.kind === "teamMember") {
    const id = String(tab.id || "").trim();
    if (!id) return false;
    const alive = (props.sideConversations || []).some(
      (item) => String(item?.conversationId || "").trim() === id,
    );
    if (!alive) return false;
    readerOpenRequestToken += 1;
    props.selectSideChatConversation?.(id);
    props.updateChatRightPanelMode(tab.kind);
    return true;
  }
  readerOpenRequestToken += 1;
  props.updateChatRightPanelMode(
    tab.kind === "monitor" || tab.kind === "kanban" || tab.kind === "browser" ? tab.kind : "home",
  );
  return true;
}

const {
  canGoBack: chatRightPanelCanGoBack,
  goBack: goBackChatRightPanel,
} = useChatRightPanelHistory({
  // 按父会话分片：每个会话各记 30 页，切会话换分片，不把上个会话的页面带过去
  scope: () => String(props.currentChatConversationId || "").trim(),
  currentTab: currentChatRightPanelTab,
  openTab: openChatRightPanelTab,
  // 打开文件是异步的，途中 activePath 还停在上一份文件上，那一瞬不能记账
  isSettling: () => readerOpenPending.value,
});

function commitChatSidePanelWidths(value: { leftWidth: number; rightWidth: number }) {
  props.setChatSidePanelWidths(value, { commit: true });
}

const selectionShareDialogOpen = ref(false);
const selectionShareDialogLoading = ref(false);
const selectionSharePayload = ref<SelectionSharePayload | null>(null);

async function exportConversationShare(conversationId: string) {
  const id = String(conversationId || "").trim();
  if (!id) return;
  try {
    const result = await invokeTauri<{ fileName: string; payloadJson: string }>("conversation.exportShare", {
      input: { conversationId: id },
    });
    const path = await saveTransportFileDialog({
      filters: [{ name: "JSON", extensions: ["json"] }],
      defaultPath: String(result?.fileName || "conversation.json").trim() || "conversation.json",
    });
    if (!path) return;
    await writeTransportUtf8TextFile(path, String(result?.payloadJson || ""));
    showChatNotice(props.t("chat.conversationShareExported", { path }), "info");
  } catch (error) {
    showChatNotice(props.t("chat.conversationShareExportFailed", { err: String(error) }), "error");
  }
}

async function handleUserAsyncDelegateFromSelection(payload: {
  count: number;
  messageIds: string[];
  agentId: string;
  presetId: string;
  why: string;
  goal: string;
  todo: string;
  apiConfigId?: string;
}) {
  const ok = await props.onUserAsyncDelegateFromSelection(payload);
  if (ok) chatViewRef.value?.exitMessageSelectionMode();
  // 卡片的自定义委托分支由它收口：成功才关，失败在卡片内报错
  chatViewRef.value?.finishLaunchDelegate?.(!!ok);
}

const chatBusyOverlay = computed(() => {
  if (props.branchingConversation) {
    return {
      title: props.t("chat.branchingConversation"),
      detail: props.t("chat.branchingConversationDetail"),
    };
  }
  if (props.forwardingConversationSelection) {
    return {
      title: props.t("chat.forwardingConversationSelection"),
      detail: props.t("chat.forwardingConversationSelectionDetail"),
    };
  }
  return null;
});

function openSelectionShareDialog(payload: SelectionSharePayload) {
  if (!payload || payload.count <= 0 || !Array.isArray(payload.blocks) || payload.blocks.length === 0) {
    return;
  }
  selectionSharePayload.value = payload;
  selectionShareDialogOpen.value = true;
}

function handleSelectionShareAction(payload: SelectionSharePayload) {
  if (!payload || payload.count <= 0 || !Array.isArray(payload.blocks) || payload.blocks.length === 0) {
    return;
  }
  selectionSharePayload.value = payload;
  if (payload.exportFormat === "html") {
    void exportSelectionAsHtml();
    return;
  }
  if (payload.exportFormat === "png") {
    void exportSelectionAsImage();
    return;
  }
  if (payload.exportFormat === "copyPng") {
    void copySelectionAsImage();
    return;
  }
  selectionShareDialogOpen.value = true;
}

function closeSelectionShareDialog() {
  if (selectionShareDialogLoading.value) return;
  selectionShareDialogOpen.value = false;
}

function resolveShareConversationId(payload: SelectionSharePayload): string {
  return String(
    payload.conversationId
    || props.currentChatConversationId
    || "",
  ).trim();
}

function resolveShareMessageIds(payload: SelectionSharePayload): string[] {
  const fromPayload = (payload.messageIds || []).map((id) => String(id || "").trim()).filter(Boolean);
  if (fromPayload.length > 0) return fromPayload;
  return (payload.blocks || [])
    .map((block) => String(block.sourceMessageId || block.id || "").trim())
    .filter(Boolean);
}

async function exportSelectionAsHtml() {
  const payload = selectionSharePayload.value;
  if (!payload || payload.count <= 0) return;
  const blocks = payload.blocks || [];
  if (blocks.length === 0) return;
  selectionShareDialogLoading.value = true;
  try {
    const path = await saveTransportFileDialog({
      filters: [{ name: "HTML", extensions: ["html"] }],
      defaultPath: buildShareExportFileName("html"),
    });
    if (!path) return;
    const generated = await generateShareFromBlocks({
      blocks,
      formats: ["html"],
      title: props.t("chat.shareDocumentTitle"),
      subtitle: props.t("chat.shareDocumentSubtitle", { count: blocks.length }),
      userAlias: props.userAlias,
      userAvatarUrl: props.userAvatarUrl,
      personaNameMap: props.chatPersonaNameMap,
      personaAvatarUrlMap: props.chatPersonaAvatarUrlMap,
      trigger: "selection_share_html",
    });
    if (!generated.html) {
      throw new Error(props.t("chat.shareExportFailed", { err: "empty html" }));
    }
    await writeTransportUtf8TextFile(path, generated.html);
    showChatNotice(props.t("chat.shareHtmlExported", { path }), "info");
    selectionShareDialogOpen.value = false;
  } catch (error) {
    showChatNotice(props.t("chat.shareExportFailed", { err: String(error) }), "error");
  } finally {
    selectionShareDialogLoading.value = false;
  }
}

async function generateSelectionSharePng(payload: SelectionSharePayload, trigger: string) {
  const blocks = payload.blocks || [];
  if (blocks.length === 0) {
    console.warn("[分享导出] 图片生成跳过：没有消息块", {
      conversationId: resolveShareConversationId(payload),
      blockCount: 0,
    });
    throw new Error("blocks empty");
  }
  const generated = await generateShareFromBlocks({
    blocks,
    formats: ["png"],
    title: props.t("chat.shareDocumentTitle"),
    subtitle: props.t("chat.shareDocumentSubtitle", { count: blocks.length }),
    userAlias: props.userAlias,
    userAvatarUrl: props.userAvatarUrl,
    personaNameMap: props.chatPersonaNameMap,
    personaAvatarUrlMap: props.chatPersonaAvatarUrlMap,
    trigger,
  });
  const dataUrl = String(generated.pngDataUrl || "");
  const bytesBase64 = dataUrl.includes(",") ? dataUrl.split(",")[1] : "";
  console.info("[分享导出] 图片数据已生成", {
    trigger,
    dataUrlLength: dataUrl.length,
    base64Length: bytesBase64.length,
    usedCount: generated.usedMessageIds.length,
    skippedCount: generated.skippedMessageIds.length,
  });
  if (!dataUrl || !bytesBase64) {
    throw new Error(props.t("chat.shareImageGenerationFailed"));
  }
  return { dataUrl, bytesBase64 };
}

async function copySelectionAsImage() {
  const payload = selectionSharePayload.value;
  if (!payload || payload.count <= 0) {
    console.warn("[分享导出] 图片复制跳过：未找到选择载荷");
    return;
  }
  selectionShareDialogLoading.value = true;
  console.info("[分享导出] 图片复制开始", {
    messageIdCount: resolveShareMessageIds(payload).length,
  });
  try {
    showChatNotice(props.t("chat.shareImageGenerating"), "info");
    const { dataUrl } = await generateSelectionSharePng(payload, "selection_share_copy_image");
    const copied = await writeTransportClipboardImage({ base64: dataUrl, mime: "image/png" });
    if (!copied) {
      throw new Error(props.t("chat.copyFailed"));
    }
    showChatNotice(props.t("chat.shareImageCopied"), "info");
    selectionShareDialogOpen.value = false;
  } catch (error) {
    console.error("[分享导出] 图片复制失败", error);
    showChatNotice(props.t("chat.shareExportFailed", { err: String(error) }), "error");
  } finally {
    selectionShareDialogLoading.value = false;
  }
}

async function exportSelectionAsImage() {
  const payload = selectionSharePayload.value;
  if (!payload || payload.count <= 0) {
    console.warn("[分享导出] 图片导出跳过：未找到选择载荷");
    return;
  }
  const conversationId = resolveShareConversationId(payload);
  const messageIds = resolveShareMessageIds(payload);
  if (!conversationId || messageIds.length === 0) {
    console.warn("[分享导出] 图片导出跳过：会话或消息为空", {
      conversationId,
      messageIdCount: messageIds.length,
    });
    showChatNotice(props.t("chat.shareExportFailed", { err: "conversationId/messageIds empty" }), "error");
    return;
  }
  selectionShareDialogLoading.value = true;
  console.info("[分享导出] 图片导出开始", {
    conversationId,
    messageIdCount: messageIds.length,
  });
  try {
    const path = await saveTransportFileDialog({
      filters: [{ name: "PNG", extensions: ["png"] }],
      defaultPath: buildShareExportFileName("png"),
    });
    if (!path) {
      console.info("[分享导出] 图片导出取消：未选择保存路径");
      return;
    }
    showChatNotice(props.t("chat.shareImageGenerating"), "info");
    console.info("[分享导出] 图片保存路径已选择", { path });
    const { bytesBase64 } = await generateSelectionSharePng(payload, "selection_share_image");
    showChatNotice(props.t("chat.shareImageWriting"), "info");
    await writeTransportBase64File(path, bytesBase64);
    showChatNotice(props.t("chat.shareImageExported", { path }), "info");
    selectionShareDialogOpen.value = false;
  } catch (error) {
    console.error("[分享导出] 图片导出失败", error);
    showChatNotice(props.t("chat.shareExportFailed", { err: String(error) }), "error");
  } finally {
    selectionShareDialogLoading.value = false;
  }
}
</script>
