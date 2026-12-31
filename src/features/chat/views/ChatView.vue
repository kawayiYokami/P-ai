<template>
  <div
    ref="chatLayoutRoot" data-zone="chat"
    class="relative flex h-full min-h-0 flex-row overflow-hidden"
  >
    <Transition
      name="chat-pane-left"
      :css="leftPaneTransitionCssEnabled || mobileView"
      :appear="false"
      @before-enter="handleLeftPaneBeforeTransition"
      @after-enter="handleLeftPaneAfterTransition"
      @before-leave="handleLeftPaneBeforeTransition"
      @after-leave="handleLeftPaneAfterTransition"
    >
      <div
        v-if="showSideConversationList"
        :class="leftPaneLayoutSnapshot ? 'relative flex h-full min-h-0 shrink-0 overflow-hidden' : 'absolute bottom-0 left-0 top-0 z-50 flex h-full min-h-0 shadow-2xl overflow-hidden pai-frost-solid'"
        :style="{ width: mobileView ? '100%' : `${leftPaneVisibleWidth}px`, paddingTop: mobileView ? 'env(safe-area-inset-top)' : undefined }"
      >
        <ChatConversationSidebar
          class="min-w-0 flex-1"
          :items="conversationItems || unarchivedConversationItems"
          :active-conversation-id="activeConversationId"
          :user-alias="userAlias"
          :user-avatar-url="userAvatarUrl"
          :persona-name-map="personaNameMap"
          :persona-avatar-url-map="personaAvatarUrlMap"
          :active-tab="chatLeftPanelMode"
          :chat-model-options="chatModelOptions"
          :api-providers="apiProviders"
          :tool-review-api-config-id="toolReviewApiConfigId"
          :current-workspace-root-path="currentProjectWorkspaceRoot"
          :pending-approval-conversation-ids="terminalApprovalConversationIds"
          @update:active-tab="$emit('update:conversation-list-tab', $event)"
          @select="handleConversationListSelect"
          @rename="handleConversationRename"
          @archive-conversation="handleConversationArchive"
          @export-conversation="handleConversationExport"
          @branch-conversation="handleConversationBranch"
          @delete-conversation="handleConversationDelete"
          @batch-archive-completed="handleBatchArchiveCompleted"
          @open-settings="$emit('openSettings')"
          @open-conversation-search="openConversationSearch"
        >
          <template #top-actions>
            <button
              v-if="mobileView"
              type="button"
              class="btn btn-ghost btn-md btn-square shrink-0"
              :title="t('common.collapse')"
              :aria-label="t('common.collapse')"
              @click="emit('sideConversationListVisibleChange', false)"
            >
              <AppIcon name="close" class="h-4 w-4" />
            </button>
          </template>
        </ChatConversationSidebar>
        <div
          v-if="!mobileView"
          class="pai-pane-splitter absolute bottom-0 top-0 right-0 z-10 w-1 cursor-col-resize"
          :class="{ 'pai-pane-splitter-active': activePaneResizeSide === 'left' }"
          role="separator"
          tabindex="0"
          aria-orientation="vertical"
          :aria-valuemin="PANE_WIDTH_LIMITS.left.min"
          :aria-valuemax="PANE_WIDTH_LIMITS.left.max"
          :aria-valuenow="leftPaneVisibleWidth"
          @pointerdown="startPaneResize('left', $event)"
          @keydown.left.prevent="adjustPaneWidthByKeyboard('left', -24)"
          @keydown.right.prevent="adjustPaneWidthByKeyboard('left', 24)"
        ></div>
      </div>
    </Transition>

    <div
      class="pai-chat-surface flex min-h-0 min-w-0 flex-1 overflow-hidden"
      :class="{
        'rounded-tl-2xl': !mobileView && leftPaneLayoutSnapshot,
        'border border-base-300': composerScope === 'main' && !mobileView,
      }"
      :data-bubble-background="assistantBubbleBackgroundEnabled ? 'on' : 'off'"
    >
      <!--
        标题栏右侧的快捷入口（打开目标 + 下拉 / 文件夹管理器 / 队伍）。
        三颗都是右面板自己的视图入口，右面板没展开时整组不渲染，免得标题栏里出现点不动的按钮。
        有标题栏宿主时挂到标题栏；无宿主（Web / 移动端 / 嵌入）时由右面板内部顶栏渲染同一组入口。
      -->
      <Teleport
        v-if="titlebarQuickActionsTarget && effectiveToolReviewPanelOpen"
        to="#chat-titlebar-quick-actions"
      >
        <ChatTitlebarQuickActions
          :workspace-root-path="currentWorkspaceRootPath"
          :show-team="Boolean(props.teamVisible)"
          :files-panel-active="chatRightPanelMode === 'reader'"
          :team-panel-active="chatRightPanelMode === 'teamMember'"
          :browser-panel-active="chatRightPanelMode === 'browser'"
          @open-files="selectChatRightPanelMode('reader')"
          @open-team="emit('openTeamManagement')"
          @open-browser="selectChatRightPanelMode('browser')"
        />
      </Teleport>
      <div
        data-chat-center-pane="true"
        class="relative flex min-h-0 min-w-0 flex-1 flex-col"
      >
        <div
          v-if="mediaDragActive && !chatting && !frozen && !conversationInteractionBusy"
          class="pointer-events-none absolute inset-0 z-40 flex items-center justify-center bg-base-100/70 backdrop-blur-[1px]"
        >
          <div class="rounded-box border border-primary/40 bg-base-100 px-4 py-2 text-sm font-medium text-primary">
            {{ t("chat.dropImageOrPdf") }}
          </div>
        </div>

        <PaiConversationSearchPanel
          :open="conversationSearchOpen"
          :conversations="conversationSearchConversations"
          :agent-options="conversationSearchAgentOptions"
          :workspace-options="conversationSearchWorkspaceOptions"
          :notice="conversationSearchNotice"
          @close="closeConversationSearch"
          @select="handleConversationSearchSelect"
        />

        <!-- 手机端透明顶栏：融入聊天底色，随滚动下滑隐藏、上滑出现 -->
        <div
          v-if="mobileView && !mobilePaneOpen"
          class="pointer-events-none absolute inset-x-0 top-0 z-40 transition-all duration-200 ease-out"
          :class="mobileActionsVisible ? 'translate-y-0 opacity-100' : '-translate-y-full opacity-0'"
          :inert="!mobileActionsVisible || undefined"
          :aria-hidden="!mobileActionsVisible ? 'true' : undefined"
          :style="{ paddingTop: 'env(safe-area-inset-top)' }"
          data-mobile-chat-actions
        >
          <div class="relative flex h-11 items-center justify-between gap-0.5 bg-gradient-to-b from-base-200 via-base-200/70 to-transparent px-2">
            <div class="flex items-center gap-0.5">
              <button
                type="button"
                class="btn btn-sm btn-square shrink-0 border-0 bg-base-200 text-base-content shadow-none touch-manipulation hover:bg-base-300"
                :class="mobileActionsVisible ? 'pointer-events-auto' : 'pointer-events-none'"
                :title="t('chat.conversationList')"
                :aria-label="t('chat.conversationList')"
                @click="openMobileConversationDrawer"
              >
                <AppIcon name="menu-09" class="h-5 w-5" />
              </button>
              <button
                type="button"
                class="btn btn-sm btn-square shrink-0 border-0 bg-base-200 text-base-content shadow-none touch-manipulation hover:bg-base-300"
                :class="mobileActionsVisible ? 'pointer-events-auto' : 'pointer-events-none'"
                :title="t('chat.newConversation')"
                :aria-label="t('chat.newConversation')"
                @click="createMobileConversation"
              >
                <AppIcon name="square-pen" class="h-5 w-5" />
              </button>
            </div>
            <div class="pointer-events-none absolute left-1/2 top-1/2 max-w-[calc(100%-6.5rem)] -translate-x-1/2 -translate-y-1/2 truncate text-sm font-medium text-base-content/80">
              {{ mobileHeaderTitle }}
            </div>
            <button
              type="button"
              class="btn btn-sm btn-square shrink-0 border-0 bg-base-200 text-base-content shadow-none touch-manipulation hover:bg-base-300"
              :class="mobileActionsVisible ? 'pointer-events-auto' : 'pointer-events-none'"
              :title="t('chat.mobileChat.tilesList')"
              :aria-label="t('chat.mobileChat.tilesList')"
              @click="openMobileTilesDrawer"
            >
              <AppIcon name="layout-grid" class="h-5 w-5" />
            </button>
          </div>
        </div>

        <PaiQqMessageTracks
          v-if="qqHistoryContactId" v-model:anchor="qqHistoryAnchor"
          :contact-id="qqHistoryContactId" :guild="qqLocalGuild"
          :class="qqHistoryOpen ? 'flex-1' : 'shrink-0'"
          :style="mobileView ? { paddingTop: 'calc(env(safe-area-inset-top) + 2.75rem)' } : undefined"
        />
        <!-- 历史不替换主管理会话的数据源，保留虚拟列表、流式状态和输入草稿。 -->
        <div v-show="!qqHistoryOpen" class="relative flex min-h-0 flex-1 overflow-hidden">
          <div class="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden" @mouseenter="chatScrollbarRef?.reveal()" @mouseleave="chatScrollbarRef?.hide()">
          <div
            ref="scrollContainer"
            class="pai-chat-scroll-container relative flex flex-1 min-h-0 flex-col overflow-x-hidden overflow-y-auto px-0"
            :class="[
              chatting || frozen || conversationInteractionBusy ? 'pointer-events-auto' : '',
              conversationRevealHidden
                ? 'opacity-0'
                : conversationRevealPhase === 1
                  ? 'pai-conversation-reveal-a'
                  : 'pai-conversation-reveal-b',
            ]"
            :data-chat-interaction-locked="chatting || frozen || conversationInteractionBusy ? 'true' : undefined"
            data-chat-scroll-pane="true"
            @scroll="handleConversationScroll"
            @wheel="handleConversationWheelInput"
            @touchstart.passive="noteTouchScrollIntent"
            @touchmove.passive="noteTouchScrollIntent"
            @pointerdown="beginPointerScrollIntent"
            @keydown="handleConversationKeydownInput"
          >
          <div
            ref="chatContentRoot"
            class="flex min-w-0 shrink-0 flex-col"
            :class="mobileView ? 'pb-3' : 'py-3'"
            :style="mobileView && !qqHistoryContactId ? { paddingTop: 'calc(max(0.5rem, env(safe-area-inset-top)) + 4.5rem)' } : undefined"
          >
          <DraftRecipientCard
            class="h-draft-stage"
            v-if="activeConversationIsDraft"
            :options="props.createConversationAgentOptions"
            :recent-options="draftRecentRecipientOptions"
            :selected-agent-id="draftSelectedAgentId"
            :avatar-url-map="props.personaAvatarUrlMap"
            :title="draftConversationTitle"
            :workspace-options="draftWorkspaceOptions"
            :workspace-root-path="stripExtendedPathPrefix(currentWorkspaceRootPath)"
            :workspace-access="currentWorkspaceAccess"
            :workspace-work-mode="props.currentWorkspaceWorkMode || 'directory'"
            :workspace-branch="props.currentWorkspaceBranch || ''"
            :workspace-worktree-path="props.currentWorkspaceWorktreePath || ''"
            :workspaces="props.workspaces"
            :workspace-autonomous-mode="Boolean(props.currentWorkspaceAutonomousMode)"
            :save-workspace="props.saveDraftWorkspaces ? handleDraftWorkspaceSaveLegacy : undefined"
            :save-workspaces="props.saveDraftWorkspaces ? handleDraftWorkspaceSave : undefined"
            :git-root-check="props.draftWorkspaceGitRootCheck"
            :sync-workspace-branch="props.syncWorkspaceBranch"
            @change="handleDraftPersonaChange($event)"
            @update:title="handleDraftTitleChange($event)"
          />
          <div ref="chatHistoryAnchor" class="pai-chat-history-flow flex min-w-0 shrink-0 flex-col" :class="mobileView ? 'pai-chat-history-flow-mobile' : ''">
            <Virtualizer
              v-if="scrollContainer"
              :data="turnContainers"
              :shift="virtuaShift"
              :start-margin="virtualStartMargin"
              ref="virtuaRef"
              :key="virtuaKey"
              :scroll-ref="(scrollContainer as unknown as HTMLElement)"
              class="min-w-0 w-full shrink-0"
            >
              <template #default="{ item: turn }">
                <div
                  :key="turn.id"
                  :data-turn-id="turn.id"
                  class="pai-turn-container flex min-w-0 w-full shrink-0 flex-col"
                  :style="{
                    minHeight: turn.isLatest && turnViewportMinHeight > 0 ? `${turnViewportMinHeight}px` : undefined,
                  }"
                >
                  <div
                    v-for="item in turn.items"
                    :key="item.id"
                    :data-render-item-id="item.id"
                    class="w-full pai-chat-virtual-item"
                  >
                    <div
                      v-if="item.kind === 'compaction'"
                      class="pai-chat-divider"
                    >
                      <span
                        v-if="isPlanExecutionCompactionBlock(item.block)"
                        class="pai-chat-divider-pill"
                      >{{ t("chat.planExecutionCompactionDivider") }}</span>
                      <button
                        type="button"
                        class="pai-chat-divider-action"
                        :title="t('chat.viewSummary')"
                        @click="openConversationSummary(item.block, $event)"
                        @contextmenu.prevent.stop="openCompactionSummaryContextMenu(item.block, $event)"
                      >
                        <AppIcon name="history" class="pai-chat-divider-icon h-3 w-3 shrink-0" />
                        <span>{{ t("chat.viewSummary") }}</span>
                      </button>
                    </div>
                    <div v-else-if="item.kind === 'plan_started'" class="pai-chat-divider">
                      <span class="pai-chat-divider-pill">{{ t("chat.planStartedDivider") }}</span>
                    </div>
                    <div
                      v-else-if="item.kind === 'chapter_divider'"
                      class="pai-chat-divider"
                    >
                      <span
                        class="pai-chat-divider-label"
                        :title="item.chapter.summary || item.chapter.title"
                      >
                        <AppIcon name="route" class="pai-chat-divider-icon h-3 w-3 shrink-0" aria-hidden="true" />
                        <span class="truncate">{{ item.chapter.title }}</span>
                      </span>
                    </div>
                    <PaiQqDelegateResult
                      v-else-if="item.kind === 'system_notice' && item.block.providerMeta?.messageKind === 'qq_delegate_result'"
                      :block="item.block" :can-locate="!!qqHistoryContactId"
                      @locate="qqHistoryAnchor = $event"
                    />
                    <ChatSystemNoticeItem
                      v-else-if="item.kind === 'system_notice'"
                      :notice-id="item.renderId"
                      :block="item.block"
                      :expanded="expandedSystemNoticeIds.has(item.renderId)"
                      :markdown-is-dark="markdownIsDark"
                      :current-workspace-root-path="currentWorkspaceRootPath"
                      :mobile-view="mobileView"
                      @toggle="toggleSystemNotice"
                      @open-image-preview="openChatMessageImagePreview"
                      @assistant-link-click="handleAssistantLinkClick"
                    />
                    <div v-else-if="item.kind === 'message'"
                      v-memo="[...messageMemoKey(item.block, item.renderId, item.blockIndex, item.compactWithPrevious), agentNameMapSignature, item.id === lastMessageRenderItemId, item.id === lastMessageRenderItemId ? normalizedConversationTodos : EMPTY_TODOS]">
                      <div class="pai-elastic-item-shell">
                        <ChatMessageItem
                          :active-conversation-id="activeConversationId" :block="item.block"
                          :selection-key="item.renderId" :selection-mode-enabled="messageSelectionModeEnabled"
                          :selected="selectedMessageRenderIdSet.has(item.renderId)"
                          :chatting="chatting" :busy="conversationInteractionBusy" :frozen="frozen || qqRemoteOnly"
                          :user-alias="userAlias" :user-avatar-url="userAvatarUrl"
                          :persona-name-map="personaNameMap" :persona-avatar-url-map="personaAvatarUrlMap"
                          :agent-name-map="agentNameMap"
                          :markdown-is-dark="markdownIsDark"
                          :playing-audio-id="playingAudioId" :active-turn-user="false"
                          :mobile-view="mobileView"
                          :compact-with-previous="item.compactWithPrevious"
                          :can-regenerate="!qqRemoteOnly && showConversationActions && canRegenerateBlock(item.block, item.blockIndex)"
                          :can-confirm-plan="!qqRemoteOnly && canConfirmPlan(item.block)"
                          :current-workspace-root-path="currentWorkspaceRootPath"
                          :current-theme="currentTheme"
                          :disable-recall-and-branch-actions="activeConversationIsSystemNotification || qqRemoteOnly"
                          :conversation-todos="item.id === lastMessageRenderItemId ? normalizedConversationTodos : EMPTY_TODOS"
                          @create-conversation-branch-from-turn="$emit('createConversationBranchFromTurn', $event)"
                          @recall-turn="$emit('recallTurn', $event)" @regenerate-turn="$emit('regenerateTurn', $event)"
                          @confirm-plan="$emit('confirmPlan', $event)"
                          @wrap-up-action="handleWrapUpAction"
                          @enter-selection-mode="handleEnterMessageSelectionMode"
                          @toggle-message-selected="toggleMessageSelected"
                          @copy-message="handleCopyMessage"
                          @copy-message-image-done="handleCopyMessageImageDone"
                          @copy-message-image-failed="handleCopyMessageImageFailed"
                          @open-image-preview="openChatMessageImagePreview"
                          @toggle-audio-playback="toggleAudioPlayback($event.id, $event.audio)"
                          @assistant-link-click="handleAssistantLinkClick"
                        />
                      </div>
                    </div>
                  </div>
                </div>
              </template>
            </Virtualizer>
            <!-- 滚动区底部固定留白：输入区与悬浮操作区都是 absolute 覆盖层，压在滚动视口下沿，
                 不占布局高度。留出「输入区实测高度 + 操作区」这段空间，让它盖在空白上，而不是盖住最后一条消息 -->
            <div
              class="shrink-0"
              :style="{ height: `${composerReservedHeight + CHAT_SCROLL_BOTTOM_RESERVE_PX}px` }"
              aria-hidden="true"
              data-chat-scroll-bottom-reserve="true"
            ></div>
          </div>
          </div>
          </div>
          <FloatingScrollbar ref="chatScrollbarRef" :target="scrollContainer" />
          </div>
        </div>
        <!-- 底部栈：报错条、会话悬浮操作区、输入区同处一条正常流的纵向栈，谁在上面由布局排定，
             不再各自绝对定位抢层或互相测高让位。悬浮操作区与输入区各自隔离成层叠上下文，
             靠文档顺序定先后（输入区在后），操作区内部的高 z-index 弹层不会泄漏出来盖住输入区。 -->
        <div
          v-show="!qqHistoryOpen"
          data-chat-bottom-stack="true"
          class="pointer-events-none absolute inset-x-0 bottom-0 z-30 flex flex-col"
        >
        <Transition name="chat-status-banner">
          <div
            v-if="chatStatusBanner"
            class="pointer-events-none flex justify-center px-2 pb-2"
          >
            <div
              class="alert pointer-events-auto w-fit max-w-full px-4 py-2 text-sm shadow-sm"
              :class="chatStatusBanner.tone === 'error'
                ? 'alert-error alert-soft'
                : chatStatusBanner.tone === 'success'
                  ? 'alert-success alert-soft'
                : chatStatusBanner.tone === 'info' || chatStatusBanner.text === t('chat.statusCompactingContext')
                  ? 'alert-info alert-soft'
                  : 'bg-base-200 text-base-content'"
            >
              <div class="flex w-full min-w-0 flex-col gap-2">
                <div v-if="chatStatusBanner.tone === 'error'" class="flex items-center justify-between gap-2">
                  <span class="font-bold">{{ requestErrorTitle }}</span>
                  <div class="flex shrink-0 items-center gap-1">
                    <button
                      v-if="chatStorageRepairAvailable"
                      type="button"
                      class="btn btn-ghost btn-md gap-1 text-error hover:bg-error/15"
                      :disabled="chatStorageRepairing"
                      @click="void repairChatStorage()"
                    >
                      <AppIcon name="wrench" class="h-3.5 w-3.5" />
                      <span>{{ chatStorageRepairing ? t("chat.storageRepairing") : t("chat.storageRepair") }}</span>
                    </button>
                    <button
                      type="button"
                      class="btn btn-ghost btn-md gap-1 text-error hover:bg-error/15"
                      @click="void copyStatusText(chatStatusBanner.text)"
                    >
                      <AppIcon name="copy" class="h-3.5 w-3.5" />
                      <span>{{ t("common.copy") }}</span>
                    </button>
                    <button
                      type="button"
                      class="btn btn-ghost btn-md gap-1 text-error hover:bg-error/15"
                      @click="dismissChatErrorBanner"
                    >
                      <AppIcon name="close" class="h-3.5 w-3.5" />
                      <span>{{ t("common.close") }}</span>
                    </button>
                  </div>
                </div>
                <span
                  class="block max-h-32 min-w-0 overflow-y-auto whitespace-pre-wrap break-words text-center leading-5"
                  :class="chatStatusBanner.quiet
                    ? ''
                    : chatStatusBanner.tone === 'error' || chatStatusBanner.tone === 'success'
                      ? ''
                      : 'text-base-content/80 pai-shimmer-text pai-reasoning-shimmer'"
                  :data-shimmer-text="chatStatusBanner.quiet || chatStatusBanner.tone === 'error' || chatStatusBanner.tone === 'success' ? '' : chatStatusBanner.text"
                >{{ chatStatusBanner.text }}</span>
              </div>
            </div>
          </div>
        </Transition>
        <!-- 会话悬浮操作区：下排工作区 bar（贴底时出现），上排时间线按钮（离底时出现），两排共占同一格互斥淡入淡出。
             用 grid 同格叠放让浮区有真实高度，报错条按正常流排在它上方，不再互相压层。
             isolate 把操作区内部层级收在本层，整层永远是输入区下面的背景层。 -->
        <div
          data-session-float-dock="true"
          class="pointer-events-none relative inset-x-0 isolate mb-2 grid"
        >
        <div
          v-if="supportsFloatingSessionToolbar"
          ref="toolbarContainer"
          class="col-start-1 row-start-1 z-20 self-end transition-opacity duration-150 ease-out"
          :class="sessionToolbarRowVisible
            ? 'pointer-events-auto opacity-100'
            : 'pointer-events-none opacity-0'"
          :aria-hidden="sessionToolbarRowVisible ? undefined : 'true'"
        >
          <div class="pai-chat-toolbar-shell w-full px-4">
            <ChatWorkspaceToolbar
                  :chatting="chatting" :frozen="frozen" :conversation-busy="conversationInteractionBusy"
                  :workspace-button-label="t('chat.allowedWorkspaceButton')" :workspace-button-name="currentWorkspaceName"
                  :workspace-button-disabled="!activeConversationId"
                  :workspace-work-mode="currentWorkspaceWorkMode || 'directory'"
                  :workspace-permission-kind="currentWorkspacePermissionKind"
                  :auto-push-active="!!String(activeConversationSummary?.autoPushRemoteContactId || '').trim()"
                  :hide-menu-button="activeConversationSummary?.kind === 'remote_im_contact'"
                  :hide-workspace-button="hideWorkspaceButton"
              :show-timer-create-menu-item="showConversationActions && !activeConversationIsRemoteContact && !activeConversationIsSystemNotification"
              :show-forward-menu-item="showConversationActions"
              :show-auto-push-menu-item="showConversationActions && !activeConversationIsRemoteContact && !activeConversationIsSystemNotification"
              :show-share-menu-item="showConversationActions"
              :show-open-in-browser-button="showOpenInBrowserButton && !activeConversationIsSystemNotification"
              :open-in-browser-disabled="!activeConversationId || activeConversationIsSystemNotification"
              :side-chat-enabled="sideChatPanelEnabled"
              :delegate-statuses="delegateStatuses"
              :running-timer-count="runningTimerCount"
              :running-shell-count="runningShellCount"
              :mention-entries="mentionEntries"
              :selected-mentions="selectedMentions"
              :show-timeline-slot="canShowTimeline"
              :team-members="teamMembers"
              :team-member-avatar-url-map="props.personaAvatarUrlMap"
              @open-branch-selection="openBranchSelectionMenu"
              @open-timer-create="openTimerCreateDialog"
              @open-delegate-selection="openDelegateSelectionMenu" @open-forward-selection="openForwardSelectionMenu"
              @open-auto-push="openAutoPushCard"
              @open-share-selection="openShareSelectionMenu"
              @open-browser-preview="selectChatRightPanelMode('browser')"
              @open-conversation-in-browser="openActiveConversationInBrowser"
              @open-run-summary="openRunSummaryPanel"
              @open-branch-from-current="openBranchFromCurrentMessage"
              @open-side-chat="selectChatRightPanelMode('sideChat')"
              @select-team-member="$emit('openTeamMember', $event)"
              @add-mention="$emit('addMention', $event)"
              @remove-mention="$emit('removeMention', $event)"
            >
              <!-- 工作区上拉面板：统一使用 WorkspaceConfigCard 固定组件 -->
              <template #workspace-panel>
                <div class="w-max max-w-[calc(100vw-1.5rem)] p-2.5">
                  <WorkspaceConfigCard
                    :main-path="workspacePanelMainPath"
                    :secondary-paths="workspacePanelSecondaryPaths"
                    :access="currentWorkspaceAccess"
                    :access-options="activeConversationIsRemoteContact ? ['read_only', 'full_access'] : ['approval', 'full_access']"
                    :show-autonomous-tier="!activeConversationIsRemoteContact"
                    :autonomous-mode="Boolean(props.currentWorkspaceAutonomousMode)"
                    :work-mode="workspacePanelWorkMode"
                    :selected-branch="workspacePanelBranch"
                    :selected-worktree-path="workspacePanelWorktreePath"
                    :available-workspaces="draftWorkspaceOptions"
                    :show-git-features="!activeConversationIsRemoteContact"
                    :busy="workspacePanelSaving"
                    :sync-workspace-branch="props.syncWorkspaceBranch"
                    :git-root-check="props.draftWorkspaceGitRootCheck"
                    @update:main-path="handleWorkspacePanelMainPath"
                    @update:access="handleWorkspacePanelAccessChange"
                    @update:autonomous-mode="handleWorkspacePanelAutonomousChange"
                    @update:work-mode="handleWorkspacePanelWorkMode"
                    @update:branch="handleWorkspacePanelBranch"
                    @update:worktree-path="handleWorkspacePanelWorktreePath"
                    @add-secondary="handleWorkspacePanelAddSecondary"
                    @remove-secondary="handleWorkspacePanelRemoveSecondary"
                  />
                </div>
              </template>
            </ChatWorkspaceToolbar>
          </div>
        </div>
        <!-- 上排：离底时出现（回到底部 + 时间线按钮）。它压在操作条之上（DOM 顺序在后，同 z 即胜出）：
             时间线按钮两排共用一个，贴底时它仍要能点到，不能被操作条盖住 -->
        <div
          class="pointer-events-none col-start-1 row-start-1 z-20 self-end"
        >
        <div class="flex w-full items-end justify-end gap-2 px-4">
          <!-- 右侧竖列：上=回到底部，下=时间线按钮。整体位移使时间线按钮与下排操作条里的那个重合 -->
          <div
            ref="sessionTopColumnRef"
            class="flex shrink-0 flex-col items-end gap-2"
            :style="sessionTopColumnOffsetStyle"
          >
            <button
              v-if="jumpToBottomButtonVisible"
              type="button"
              :class="[SESSION_FLOAT_FROST_CIRCLE, 'pointer-events-auto']"
              :aria-label="t('chat.jumpToBottom')"
              @click="handleJumpToBottomWithFollow"
            >
              <AppIcon name="arrow-down-to-line" class="h-4 w-4 shrink-0" :stroke-width="2.5" />
            </button>
            <!-- 时间线按钮：两排共用一个，常驻在这里，只随排切换底座、不随排重建。
                 只在点击时展开：点一下钉住蛇形时间线，概览由展开后卡片里的按钮点开 -->
            <div ref="sessionTopTimelineBoxRef" class="relative flex h-10 shrink-0 items-center">
              <TimelineSnakeBoard
                ref="timelineSnakeBoardRef"
                :visible="timelineFloatPanelVisible"
                :anchors="timelineAnchors"
                :active-index="activeTimelineIndex"
                :hovered-index="hoveredTimelineIndex"
                :anchor-el="timelineFloatButtonRef"
                :preview-enabled="true"
                :preview-label="t('chat.timelinePreviewButtonLabel')"
                @hover="hoveredTimelineIndex = $event"
                @jump="handleTimelineJump"
                @preview="openTimelinePanel"
              />
              <button
                v-if="timelineEntryButtonVisible"
                ref="timelineFloatButtonRef"
                type="button"
                :class="[timelineEntryButtonClass, timelineFloatPanelVisible ? 'invisible' : 'pointer-events-auto']"
                :aria-label="t('chat.timelineButtonAria')"
                :aria-expanded="timelineFloatPanelVisible ? 'true' : 'false'"
                @click="handleTimelineEntryButtonClick"
              >
                <AppIcon name="route" class="size-4 shrink-0" />
              </button>
            </div>
          </div>
        </div>
        </div>
        </div>

        <!-- 会话时间线：覆盖整个窗口的弹层（Teleport 到 body），背景压黑，卡片居中且宽度上限 max-w-3xl -->
        <Teleport to="body">
        <Transition
          enter-active-class="transition duration-150 ease-out"
          enter-from-class="opacity-0"
          leave-active-class="transition duration-100 ease-in"
          leave-to-class="opacity-0"
        >
          <div
            v-if="timelinePanelOpen"
            class="fixed inset-0 z-[1000] flex items-center justify-center"
          >
            <!-- 遮罩：压黑 + 毛玻璃，背后聊天内容变暗且模糊；点它关闭面板 -->
            <div
              class="absolute inset-0 bg-black/45 backdrop-blur-md backdrop-saturate-150"
              @click="closeTimelinePanel"
            ></div>
            <!-- 卡片：不透明 base-100 底（遮罩已在后面做压黑与模糊，卡片自身不再叠一层），宽度限死上限，高度占 92%，居中 -->
            <div
              class="relative flex h-[92%] w-[92%] max-w-3xl flex-col overflow-hidden rounded-box border border-base-300 bg-base-100 shadow-xl"
              @click.stop
            >
              <OverlayScrollArea ref="timelineScrollerRef" class="min-h-0 flex-1" scroller-class="h-full px-4 py-4">
              <ul v-if="hasChapterMarks" class="timeline timeline-snap-icon max-md:timeline-compact timeline-vertical">
                <li v-for="(node, nodeIdx) in hybridOverviewEntries" :key="node.key">
                  <hr v-if="nodeIdx > 0" class="bg-base-300" />
                  <div class="timeline-middle">
                    <span
                      v-if="node.kind === 'chapter'"
                      class="flex h-6 w-6 items-center justify-center rounded-md border transition-shadow"
                      :class="node.anchorIndex === activeTimelineIndex
                        ? 'border-primary bg-primary/15 text-primary ring-2 ring-primary'
                        : 'border-base-300 bg-base-200 text-base-content/65'"
                    >
                      <AppIcon name="route" class="h-3.5 w-3.5" aria-hidden="true" />
                    </span>
                    <img
                      v-else-if="node.entry.avatarUrl"
                      :src="node.entry.avatarUrl"
                      alt=""
                      class="h-6 w-6 rounded-full object-cover transition-shadow"
                      :class="node.anchorIndex != null && node.anchorIndex === activeTimelineIndex ? 'ring-2 ring-primary' : ''"
                    />
                    <span
                      v-else
                      class="block h-6 w-6 rounded-full bg-base-300 transition-shadow"
                      :class="node.anchorIndex != null && node.anchorIndex === activeTimelineIndex ? 'ring-2 ring-primary' : ''"
                    ></span>
                  </div>
                  <button
                    v-if="node.kind === 'chapter'"
                    type="button"
                    class="cursor-pointer rounded-box px-2 py-1 transition-colors hover:bg-base-200/70 hover:text-primary"
                    :class="nodeIdx % 2 === 1 ? 'timeline-end text-start md:mb-10' : 'timeline-start mb-10 text-start md:text-end'"
                    @click="handleChapterEntryJump(node.chapter)"
                  >
                    <time v-if="formatTimelineTime(node.chapter.createdAt)" class="font-mono text-xs italic opacity-50">{{ formatTimelineTime(node.chapter.createdAt) }}</time>
                    <div class="text-sm font-medium text-base-content">{{ node.chapter.title }}</div>
                    <div v-if="node.chapter.summary" class="mt-0.5 text-xs text-base-content/65">{{ node.chapter.summary }}</div>
                  </button>
                  <button
                    v-else
                    type="button"
                    class="cursor-pointer rounded-box px-2 py-1 transition-colors hover:bg-base-200/70 hover:text-primary"
                    :class="node.entry.isOwn ? 'timeline-end text-start md:mb-10' : 'timeline-start mb-10 text-start md:text-end'"
                    @click="handleTimelineEntryJump(node.entry)"
                  >
                    <time v-if="node.entry.time" class="font-mono text-xs italic opacity-50">{{ node.entry.time }}</time>
                    <div class="text-sm text-base-content/70">{{ node.entry.speaker }}</div>
                    <div class="text-xs">
                      <InlineMarkdownText
                        :text="node.entry.text"
                        :limit="TIMELINE_TEXT_LIMIT"
                        :head-ratio="TIMELINE_TEXT_HEAD_RATIO"
                      />
                    </div>
                  </button>
                  <hr v-if="nodeIdx < hybridOverviewEntries.length - 1" class="bg-base-300" />
                </li>
              </ul>
              <ul v-else class="timeline timeline-snap-icon max-md:timeline-compact timeline-vertical">
                <li v-for="(entry, index) in visibleTimelineEntries" :key="entry.id">
                  <hr v-if="index > 0" class="bg-base-300" />
                  <div class="timeline-middle">
                    <img
                      v-if="entry.avatarUrl"
                      :src="entry.avatarUrl"
                      alt=""
                      class="h-6 w-6 rounded-full object-cover transition-shadow"
                      :class="entry.index === activeTimelineIndex ? 'ring-2 ring-primary' : ''"
                    />
                    <span
                      v-else
                      class="block h-6 w-6 rounded-full bg-base-300 transition-shadow"
                      :class="entry.index === activeTimelineIndex ? 'ring-2 ring-primary' : ''"
                    ></span>
                  </div>
                  <button
                    type="button"
                    class="cursor-pointer rounded-box px-2 py-1 transition-colors hover:bg-base-200/70 hover:text-primary"
                    :class="entry.isOwn ? 'timeline-end text-start md:mb-10' : 'timeline-start mb-10 text-start md:text-end'"
                    @click="handleTimelineEntryJump(entry)"
                  >
                    <time v-if="entry.time" class="font-mono text-xs italic opacity-50">{{ entry.time }}</time>
                    <div class="text-sm text-base-content/70">{{ entry.speaker }}</div>
                    <div class="text-xs">
                      <InlineMarkdownText
                        :text="entry.text"
                        :limit="TIMELINE_TEXT_LIMIT"
                        :head-ratio="TIMELINE_TEXT_HEAD_RATIO"
                      />
                    </div>
                  </button>
                  <hr v-if="index < visibleTimelineEntries.length - 1" class="bg-base-300" />
                </li>
              </ul>
              </OverlayScrollArea>
              <!-- 底栏：说明 + 返回 -->
              <div class="flex shrink-0 items-center justify-between gap-2 px-3 py-2">
                <span class="flex items-center gap-1 text-xs text-base-content/60">
                  <AppIcon name="circle-alert" class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  {{ t("chat.timelineJumpHint") }}
                </span>
                <button type="button" class="btn btn-md gap-1" @click="closeTimelinePanel">
                  <AppIcon name="arrow-left" class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  {{ t("chat.timelinePanelBack") }}
                </button>
              </div>
            </div>
          </div>
        </Transition>
        </Teleport>
        <Teleport to="body">
        <ul
          v-if="compactionSummaryContextMenu"
          class="menu fixed z-[1200] w-44 rounded-box border border-base-300 bg-base-100 p-1 text-base-content shadow-xl"
          :style="{ left: `${compactionSummaryContextMenu.x}px`, top: `${compactionSummaryContextMenu.y}px` }"
          @contextmenu.prevent.stop
          @pointerdown.stop
        >
          <li>
            <button type="button" class="text-error" @click="recallCompactionSummaryFromContextMenu">
              <AppIcon name="undo" class="h-4 w-4" />
              <span>{{ t("chat.recall") }}</span>
            </button>
          </li>
        </ul>
        </Teleport>
        <ConversationAutoPushCard
          :open="autoPushCardOpen"
          :saving="autoPushSaving"
          :enabled="autoPushEnabled"
          :selected-contact-id="autoPushSelectedContactId"
          :options="autoPushContactOptions"
          @close="closeAutoPushCard"
          @save="saveAutoPushCard"
          @update:enabled="autoPushEnabled = $event"
          @update:selected-contact-id="autoPushSelectedContactId = $event"
        />
        <!-- 输入区整层压在悬浮操作区之上：isolate 把输入区所有弹层收在本层，
             再用文档顺序（它在操作区之后）整体胜过操作区；不靠更大的 z-index 抢层。 -->
        <div
          ref="composerContainer"
          class="pointer-events-none relative inset-x-0 isolate p-0"
        >
          <div class="pointer-events-auto w-full">
          <div
            v-if="remoteImContactDashboardContactId"
            class="absolute bottom-full left-1/2 z-20 mb-3 -translate-x-1/2"
          >
            <RemoteImContactEnergyDashboard :snapshot="remoteImContactDashboardSnapshot" />
          </div>
          <!-- 提问内容由输入卡内部承载（右下角问题图标切换）；这里不再额外渲染独立面板。 -->
          <div
            v-if="activeConversationRecipientMissing"
            class="m-4 rounded-box border border-warning/30 bg-warning/10 p-4 text-sm"
          >
            <div class="flex flex-col gap-4">
              <!-- 信息区：图标锚点 + 标题 + 说明，独立成块不被操作区挤压 -->
              <div class="flex items-start gap-3">
                <div
                  class="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-warning/15 text-warning"
                >
                  <AppIcon name="circle-alert" class="h-5 w-5" />
                </div>
                <div class="min-w-0">
                  <div class="font-semibold">{{ t("chat.recipientMissingTitle") }}</div>
                  <div class="mt-1 text-xs leading-relaxed opacity-70">
                    {{ t("chat.recipientMissingHint") }}
                  </div>
                </div>
              </div>
              <!-- 操作区：选择器占剩余宽度，按钮组固定 -->
              <div class="flex flex-col gap-2 sm:flex-row sm:items-center">
                <div class="min-w-0 flex-1">
                  <AgentPersonaSelect
                    v-model:agent-id="repairRecipientAgentId"
                    :options="repairRecipientOptions"
                    :api-providers="props.apiProviders"
                    :persona-avatar-url-map="props.personaAvatarUrlMap"
                    :show-model="false"
                    :auto-select-first="true"
                    :preserve-current="false"
                  />
                </div>
                <div class="flex shrink-0 items-center justify-between gap-2 sm:justify-end">
                  <button
                    type="button"
                    class="btn btn-md btn-primary gap-2"
                    :disabled="conversationInteractionBusy || !repairRecipientSelectedOption"
                    @click="handleRebindConversationRecipient"
                  >
                    <AppIcon name="check" class="h-3.5 w-3.5" />
                    <span>{{ t("chat.recipientMissingApply") }}</span>
                  </button>
                  <button
                    type="button"
                    class="btn btn-md btn-error btn-outline gap-2"
                    :disabled="conversationInteractionBusy"
                    @click="handleConversationDelete(activeConversationId)"
                  >
                    <AppIcon name="trash" class="h-3.5 w-3.5" />
                    <span>{{ t("common.delete") }}</span>
                  </button>
                </div>
              </div>
            </div>
          </div>
          <p v-else-if="qqRemoteOnly" role="status" class="px-4 py-3 text-center text-sm text-base-content/65">
            {{ t("chat.qqRemoteOnly") }}
          </p>
          <ChatComposerPanel
            v-else-if="!props.readOnly" ref="composerPanelRef" :selection-mode-enabled="messageSelectionModeEnabled"
            :composer-scope="composerScope"
            :question-active="hasPendingQuestion"
            :question-pending-count="pendingQuestionCount"
            :question-expanded="questionExpanded"
            @toggle-question="handleToggleQuestionExpanded"
            :selected-message-count="selectedMessageBlocks.length"
            :chat-input="chatInput"
            :slash-commands="slashCommandOptions" :attached-slash-commands="attachedSlashCommands" :mention-entries="mentionEntries"
            :selected-mentions="selectedMentions"
            :clipboard-images="clipboardImages" :queued-attachment-notices="queuedAttachmentNotices"
            :conversation-call-primary-api-config-id="conversationCallPrimaryApiConfigId"
            :external-agent-active="currentSessionIsExternalAgent"
            :external-model-options="currentSessionExternalModels"
            :external-model-value="currentSessionExternalModel"
            @update:external-model="commitExternalModel"
            :preferred-chat-model-id="preferredChatModelId"
            :chat-model-options="chatModelOptions"
            :api-providers="apiProviders"
            :plan-mode-enabled="planModeEnabled"
            :wheelchair-mode-enabled="wheelchairModeEnabled"
            :wheelchair-suggestion="wheelchairSuggestion"
            :workspace-access="workspaceAccess"
            :frontend-round-phase="frontendRoundPhase"
            :chatting="chatting" :busy="conversationInteractionBusy"
            :submit-pending="submitPending"
            :frozen="frozen"
            :goal-active="goalActive"
            :goal-objective="activeGoalTask?.goal || ''"
            :goal-disabled="activeConversationSummary?.kind === 'remote_im_contact'"
            :system-notification-mode="activeConversationIsSystemNotification"
            :remote-contact-mode="activeConversationIsRemoteContact && !qqLocalGuild"
            :show-side-conversation-list="showSideConversationList"
            :active-conversation-id="activeConversationId" :unarchived-conversation-items="unarchivedConversationItems"
            :remote-im-contact-conversations="proactiveContactOptions"
            :user-alias="userAlias" :user-avatar-url="userAvatarUrl"
            :persona-name="personaName" :persona-name-map="personaNameMap"
            :default-create-conversation-agent-id="defaultCreateConversationAgentId"
            :ide-context-groups="mergedVisibleIdeContextGroups" :attached-ide-context-references="attachedIdeContextReferences"
            :kanban-issues="kanbanIssues" :attached-issue-references="kanbanIssueReferences"
            :current-theme="currentTheme"
            :show-conversation-actions="showConversationActions"
            :show-attach-action="props.showAttachAction"
            :read-only="Boolean(props.readOnly) || qqHistoryOpen"
            @update:chat-input="forwardUpdateChatInput" @add-mention="forwardAddMention"
            @remove-mention="forwardRemoveMention" @remove-clipboard-image="forwardRemoveClipboardImage"
            @preview-attachment-image="openComposerAttachmentImagePreview"
            @remove-queued-attachment-notice="forwardRemoveQueuedAttachmentNotice"
            @pick-attachments="forwardPickAttachments"
            @update:conversation-preferred-api-config-id="forwardUpdatePreferredApiConfigId"
            @update:workspace-access="forwardUpdateWorkspaceAccess"
            @update:plan-mode-enabled="forwardUpdatePlanModeEnabled"
            @update:wheelchair-mode-enabled="forwardUpdateWheelchairModeEnabled"
            @dismiss-wheelchair-suggestion="forwardDismissWheelchairSuggestion"
            @attach-ide-context-reference="handleAttachIdeContextReference"
            @remove-ide-context-reference="handleRemoveIdeContextReference"
            @attach-kanban-issue-reference="attachKanbanIssueReference"
            @remove-kanban-issue-reference="removeKanbanIssueReference"
            @attach-slash-command="attachSlashCommand"
            @remove-slash-command="removeSlashCommand"
            @request-slash-commands="ensureSlashSkillsLoaded"
            @send-chat="handleSendChat" @stop-chat="forwardStopChat"
            @open-delegate-selection="openDelegateSelectionMenu"
            @open-timer-create="openTimerCreateDialog"
            @open-goal-task="forwardOpenGoalTask"
            @start-goal-task="forwardStartGoalTask"
            @stop-goal-task="forwardStopGoalTask"
            @exit-selection-mode="handleExitMessageSelectionMode"
            @selection-action-copy="copySelectedMessages"
            @selection-action-branch="handleSelectionActionBranch"
            @selection-action-forward="handleSelectionActionForward"
            @selection-action-share="handleSelectionActionShare"
            @trim-conversation="forwardTrimConversation" @open-conversation-list="forwardOpenConversationList" @open-settings="forwardOpenSettings"
            @create-conversation="forwardCreateConversation"
          >
            <!-- 提问卡是输入卡容器内的一种内容形态：外框仍是同一个 InputPanelDock。 -->
            <template #question>
              <ChatQuestionPanel
                v-if="questionPanelMode === 'conversation'"
                :key="conversationQuestionKey"
                :items="conversationQuestionItems"
                v-model="conversationQuestionAnswers"
                :submitting="conversationQuestionSubmitting"
                submit-mode="manual"
                @submit="handleConversationQuestionSubmit"
                @reject="handleConversationQuestionReject"
                @collapse="questionExpanded = false"
              />
              <ChatQuestionPanel
                v-else-if="questionPanelMode === 'terminal_approval'"
                :key="activeConversationTerminalApprovals.map((a) => a.requestId).join(',')"
                :items="approvalQuestionItems"
                v-model="approvalQuestionAnswers"
                :submitting="!!terminalApprovalResolving"
                @submit="handleApprovalQuestionSubmit"
                @approve-for-workspace="handleApprovalQuestionWorkspaceRemember"
                @collapse="questionExpanded = false"
              />
            </template>
          </ChatComposerPanel>
          </div>
        </div>
        </div>

        <CompactionSummaryCard
          :visible="conversationSummaryCard.visible"
          :text="conversationSummaryCard.text"
          :is-dark="markdownIsDark"
          :message-id="conversationSummaryCard.messageId"
          @close="closeConversationSummaryCard"
        />

        <ChatImagePreviewDialog
          :open="imagePreviewOpen" :data-url="imagePreviewDataUrl" :zoom="imagePreviewZoom"
          :min-zoom="IMAGE_PREVIEW_MIN_ZOOM" :max-zoom="IMAGE_PREVIEW_MAX_ZOOM"
          :offset-x="previewOffsetX" :offset-y="previewOffsetY" :dragging="previewDragging" :rotation="imagePreviewRotation"
          :local-path="imagePreviewLocalPath"
          :copy-status="imagePreviewCopyStatus as any"
          :save-status="imagePreviewSaveStatus as any"
          @close="closeImagePreview" @zoom-in="zoomInPreview" @zoom-out="zoomOutPreview"
          @reset="resetPreviewZoom" @wheel="onPreviewWheel" @pointer-down="onPreviewPointerDown"
          @pointer-move="onPreviewPointerMove" @pointer-up="onPreviewPointerUp"
          @rotate="rotatePreviewClockwise"
          @copy-image="handleCopyLocalImage" @save-image="handleSaveLocalImage"
          @open-in-right-panel="openPreviewImageInRightPanel"
        />

        <ChatGoalTaskDialog
          :open="goalDialogOpen" :saving="goalSaving" :error-text="goalError"
          :active-task="activeGoalTask" :recent-history="recentGoalTaskHistory"
          @close="$emit('closeGoalTask')" @save="$emit('saveGoalTask', $event)"
          @stop="$emit('stopGoalTask')"
        />
        <ChatBranchGuardDialog
          :open="!!branchGuardPrompt"
          :repo-branch="branchGuardPrompt?.repoBranch || ''"
          :recorded-branch="branchGuardPrompt?.recordedBranch || ''"
          @confirm="handleBranchGuardConfirm"
          @cancel="handleBranchGuardCancel"
        />
        <ToolReviewTargetDialog
          v-if="showConversationActions"
          ref="launchDialogRef"
          :open="codeReviewDialogOpen"
          :initial-panel="launchPanel"
          :submitting="!!toolReviewSubmittingBatchKey"
          :delegating="launchDelegating"
          :error-text="codeReviewErrorText"
          :current-agent-id="props.activeAgentId"
          :current-api-config-id="launchDialogDefaultApiConfigId"
          :agent-options="props.createConversationAgentOptions"
          :api-providers="props.apiProviders"
          :persona-avatar-url-map="props.personaAvatarUrlMap"
          :commit-options="commitOptions"
          :commit-options-loading="commitOptionsLoading"
          :commit-total="commitTotal"
          :commit-page="commitPage"
          :commit-page-size="commitPageSize"
          :commit-source-key="codeReviewCommitSourceKey"
          @close="closeCodeReviewDialog"
          @panel-change="writeLaunchPanel"
          @pick-commit-review="loadCodeReviewCommitOptions"
          @review-code="handleSubmitCodeReview"
          @delegate="handleLaunchDelegate"
        />
        <TimerCreateCard
          v-if="showConversationActions"
          :open="timerDialogOpen"
          :mode="timerDialogMode"
          :timer="timerDialogTimer"
          :default-conversation-id="props.activeConversationId"
          @close="closeTimerDialog"
          @saved="handleTimerSaved"
          @enabled-change="handleTimerEnabledChange"
          @deleted="handleTimerSaved"
        />
      </div>

    <div
      v-if="leftPaneOverlay || rightPaneOverlay"
      class="absolute inset-0 z-40 bg-base-300/20 backdrop-blur-[1px]"
      @click="closeOverlayPanes"
    ></div>

    <div
      v-if="collapsePreviewSide === 'left'"
      class="pointer-events-none absolute bottom-0 left-0 top-0 z-58 flex items-center justify-center border-r border-error/20 bg-error/12 backdrop-blur-[1px]"
      :style="{ width: `${collapsePreviewWidth}px` }"
    >
      <div class="rounded-full border border-error/25 bg-base-100/90 px-3 py-1.5 text-sm font-semibold text-error shadow-sm">
        {{ t("common.collapse") }}
      </div>
    </div>

    <div
      v-if="collapsePreviewSide === 'right'"
      class="pointer-events-none absolute bottom-0 right-0 top-0 z-58 flex items-center justify-center border-l border-error/20 bg-error/12 backdrop-blur-[1px]"
      :style="{ width: `${collapsePreviewWidth}px` }"
    >
      <div class="rounded-full border border-error/25 bg-base-100/90 px-3 py-1.5 text-sm font-semibold text-error shadow-sm">
        {{ t("common.collapse") }}
      </div>
    </div>

      <Transition
        name="chat-pane-right"
        :css="rightPaneTransitionCssEnabled || mobileView"
        :appear="false"
        @before-enter="handleRightPaneBeforeTransition"
        @after-enter="handleRightPaneAfterTransition"
        @before-leave="handleRightPaneBeforeTransition"
        @after-leave="handleRightPaneAfterTransition"
      >
        <div v-if="effectiveToolReviewPanelOpen"
          :class="rightPaneLayoutSnapshot ? 'relative flex h-full min-h-0 shrink-0 border-l border-base-300 bg-base-100 overflow-hidden' : 'absolute bottom-0 right-0 top-0 z-50 flex h-full min-h-0 border-l border-base-300 bg-base-100 shadow-2xl overflow-hidden'"
          :style="{ width: mobileView ? '100%' : `${rightPaneVisibleWidth}px`, paddingTop: mobileView ? 'env(safe-area-inset-top)' : undefined }">
          <div
            v-if="!mobileView"
            class="pai-pane-splitter absolute bottom-0 top-0 left-0 z-10 w-1 cursor-col-resize"
          :class="{ 'pai-pane-splitter-active': activePaneResizeSide === 'right' }"
          role="separator"
          tabindex="0"
          aria-orientation="vertical"
          :aria-valuemin="PANE_WIDTH_LIMITS.right.min"
          :aria-valuemax="PANE_WIDTH_LIMITS.right.max"
          :aria-valuenow="rightPaneVisibleWidth"
          @pointerdown="startPaneResize('right', $event)"
          @keydown.left.prevent="adjustPaneWidthByKeyboard('right', 24)"
          @keydown.right.prevent="adjustPaneWidthByKeyboard('right', -24)"
        ></div>
        <div class="flex h-full min-h-0 w-full flex-col overflow-hidden">
          <!--
            右面板的导航按钮（后退 / 回到主页 + 样式下拉）挂在窗口标题栏里，
            不在面板自己身上再起一条——面板里只留标签栏这一条。
            标题栏不存在的宿主（嵌入模式 / Web / 移动端）退回面板内渲染，
            并在同一条顶栏右侧补上快捷入口；标题栏宿主存在时仍走上面的 Teleport，这里不重复渲染。
          -->
          <Teleport
            v-if="rightPanelNavTeleportTarget && effectiveToolReviewPanelOpen"
            to="#chat-titlebar-right-tools"
          >
            <ChatRightPanelNav
              :can-go-back="chatRightPanelCanGoBack"
              @go-back="emit('goBackChatRightPanel')"
              @select-home="selectChatRightPanelMode('home')"
            />
          </Teleport>
          <div v-else class="flex shrink-0 items-center gap-1 overflow-hidden border-b border-base-300 bg-base-200 px-1 py-1">
            <button
              v-if="mobileView"
              type="button"
              class="btn btn-ghost btn-md btn-square shrink-0"
              :title="t('common.collapse')"
              :aria-label="t('common.collapse')"
              @click="emit('toolReviewPanelOpenChange', false)"
            >
              <AppIcon name="close" class="h-4 w-4" />
            </button>
            <ChatRightPanelNav
              :can-go-back="chatRightPanelCanGoBack"
              @go-back="emit('goBackChatRightPanel')"
              @select-home="selectChatRightPanelMode('home')"
            />
            <!--
              无标题栏宿主时快捷入口的落点。外层 min-w-0 + overflow-hidden 防止窄屏挤出横向滚动；
              组件自身仍按能力决定是否显示桌面打开目标，这里不改它的造型与条件。
            -->
            <div
              v-if="!titlebarQuickActionsTarget"
              class="ml-auto flex min-w-0 items-center justify-end overflow-hidden"
            >
              <ChatTitlebarQuickActions
                :workspace-root-path="currentWorkspaceRootPath"
                :show-team="Boolean(props.teamVisible)"
                :files-panel-active="chatRightPanelMode === 'reader'"
                :team-panel-active="chatRightPanelMode === 'teamMember'"
                :browser-panel-active="chatRightPanelMode === 'browser'"
                @open-files="selectChatRightPanelMode('reader')"
                @open-team="emit('openTeamManagement')"
                @open-browser="selectChatRightPanelMode('browser')"
              />
            </div>
          </div>
          <!--
            右面板第二层：标签条。只在真有标签时渲染——主页态、文件页没开文件时整条不存在，
            不留空白高度，也不会出现只剩一排按钮的空条。标签数据按当前页面从各自来源取：
            文件页读阅读器、工具审查读本组件的 monitorPanelTabs、会话读上层传进来的列表。
          -->
          <PanelTabStrip
            v-if="rightPanelHeaderTabs.length > 0"
            :tabs="rightPanelHeaderTabs"
            :active-key="rightPanelHeaderActiveKey"
            :variant="rightPanelHeaderVariant"
            :aria-label="rightPanelHeaderAriaLabel"
            :open-more-on-hover="chatRightPanelMode !== 'teamMember'"
            :persistent-more-count="chatRightPanelMode === 'teamMember' ? activeTeamMemberCount : undefined"
            :close-title="t('fileReader.close')"
            :close-left-title="t('fileReader.closeLeft')"
            :close-right-title="t('fileReader.closeRight')"
            :close-others-title="t('fileReader.closeOthers')"
            :context-menu-items="rightPanelHeaderContextMenu"
            :overflow-panel-class="chatRightPanelMode === 'teamMember' ? 'overflow-menu-panel w-80 max-w-[calc(100vw-1rem)]' : undefined"
            @select-tab="handleRightPanelHeaderSelect"
            @close-tab="handleRightPanelHeaderClose"
            @close-tabs-to-left="(key) => handleRightPanelHeaderCloseScoped(key, 'left')"
            @close-tabs-to-right="(key) => handleRightPanelHeaderCloseScoped(key, 'right')"
            @close-other-tabs="(key) => handleRightPanelHeaderCloseScoped(key, 'others')"
          >
            <template v-if="chatRightPanelMode === 'teamMember'" #overflowContent="{ closePanel }">
              <div class="px-1">
                <TeamMemberTileGrid
                  :members="orderedTeamMembers"
                  :avatar-url-map="props.personaAvatarUrlMap"
                  collapse-finished
                  @select-member="handleTeamMemberOverflowSelect(closePanel, $event)"
                />
              </div>
            </template>
            <template v-if="(chatRightPanelMode === 'sideChat' || chatRightPanelMode === 'teamMember') && !activeSideConversationReadOnly" #tabTrailing>
              <!-- 队员栏的加号是招募：点开列出可招募的智能体（队长已排掉），选中即建新队员会话；
                   追问栏的加号仍是新建空白会话，两个面板各管各的 -->
              <TeamRecruitMenu
                v-if="chatRightPanelMode === 'teamMember'"
                :options="props.createConversationAgentOptions"
                :leader-agent-id="String(props.activeAgentId || '')"
                :avatar-url-map="props.personaAvatarUrlMap"
                :busy="Boolean(props.teamRecruitBusy)"
                :error-text="String(props.teamRecruitError || '')"
                @recruit="$emit('recruitTeamMember', $event)"
              />
              <button
                v-else
                type="button"
                class="btn btn-ghost btn-md btn-circle"
                :title="t('chat.sideChat.create')"
                @click="emit('openSideChatNewPage')"
              >
                <AppIcon name="plus" class="size-4" />
              </button>
            </template>
            <template v-if="chatRightPanelMode === 'reader'" #actions>
              <button
                type="button"
                class="btn btn-md btn-square shrink-0"
                :class="readerFilesPanelOpen ? 'bg-base-300 text-primary border-base-300 shadow-sm' : 'btn-ghost'"
                :disabled="!readerDirectoryTreeRoot && !readerDirectoryToggleTargetPath"
                :title="t('fileReader.filesTab')"
                @click="chatReaderPanelRef?.toggleFilesPanel?.()"
              >
                <AppIcon name="folders" class="size-4" />
              </button>
              <button
                type="button"
                class="btn btn-md btn-square shrink-0"
                :class="readerGitPanelOpen ? 'bg-base-300 text-primary border-base-300 shadow-sm' : 'btn-ghost'"
                :disabled="!readerDirectoryTreeRoot && !readerDirectoryToggleTargetPath && !readerGitPanelWorkspacePath"
                :title="t('fileReader.gitTab')"
                @click="chatReaderPanelRef?.toggleGitPanel?.()"
              >
                <AppIcon name="folder-git" class="size-4" />
              </button>
            </template>
            <template v-else-if="chatRightPanelMode === 'kanban'" #actions>
              <span class="shrink-0 px-1 text-xs tabular-nums text-base-content/45">
                {{ t("chat.kanban.issueCount", { count: kanbanIssues.length }) }}
              </span>
              <button
                type="button"
                class="btn btn-ghost btn-md btn-square shrink-0"
                :title="t('chat.kanban.refresh')"
                :aria-label="t('chat.kanban.refresh')"
                :disabled="kanbanLoading"
                @click="reloadKanbanBoard"
              >
                <AppIcon name="refresh-cw" class="size-4" :class="kanbanLoading ? 'animate-spin' : ''" />
              </button>
            </template>
          </PanelTabStrip>
          <div class="min-h-0 flex-1 overflow-hidden">
          <ChatHomePanel
            v-if="chatRightPanelMode === 'home'"
            class="h-full w-full"
            :conversation-id="activeConversationId"
          :latest-plan="latestHomePlan"
          :workspace-root-path="currentWorkspaceRootPath"
          :worktree-path="props.currentWorkspaceWorktreePath"
          :worktree-branch="props.currentWorkspaceBranch"
          :work-mode="props.currentWorkspaceWorkMode"
          :git-repo-root="homeGitRepoRoot"
          :branch="homeGitBranch"
          :change-count="homeGitChangeCount"
          :recent-commits="homeGitRecentCommits"
          :env-loading="homeGitLoading"
          :open-files="homeFilePreview.openFiles"
          :side-chat-enabled="Boolean(sideChatPanelEnabled)"
          :secretary-tile="secretaryTile"
          :team-visible="Boolean(props.teamVisible)"
          :team-members="teamMembers"
          :team-member-avatar-url-map="props.personaAvatarUrlMap"
          :leader-name="personaName"
          :leader-avatar-url="props.personaAvatarUrlMap?.[props.activeAgentId] || ''"
          :persona-name-map="props.personaNameMap"
          :persona-avatar-url-map="props.personaAvatarUrlMap"
          :delegates="delegateStatuses"
          :running-timers="homePanelRunningTimers"
          :shells="backgroundShells"
          :automations="homeAutomationTasks"
          :tool-batches="homeToolBatches"
          :kanban-visible="kanbanVisible"
          :kanban-issues="kanbanIssues"
          :kanban-approving-number="kanbanApprovingNumber"
          @open-kanban="openKanbanBoard"
          @approve-kanban="approveKanbanIssue"
          @reference-kanban-issue="attachKanbanIssueReference"
          @select-panel="selectChatRightPanelMode"
          @open-file="openHomeFile"
          @close-file="closeHomeFile"
          @open-side-chat-panel="emit('openSideChatPanel')"
          @open-browser="selectChatRightPanelMode('browser')"
          @open-secretary-tile="emit('openSecretaryTile')"
          @open-team-member="emit('openTeamMember', $event)"
          @open-team-management="emit('openTeamManagement')"
          @open-workspace="openHomeWorkspaceDirectory"
          @open-git-changes="openHomeGitChanges"
          @open-git-commits="openHomeGitCommits"
          @branch-switched="(path) => props.syncWorkspaceBranch?.(path)"
          @git-error="showHomeTileError"
          @shell-open-failed="showHomeTileError"
          @open-monitor-tab="openMonitorTabFromHome"
          @interrupt-shell="interruptShell"
          />
        <FileReaderPanel
          v-else-if="chatRightPanelMode === 'reader'"
          ref="chatReaderPanelRef"
          class="h-full w-full"
          :show-tabs="false"
          :narrow-overlay="rightPaneOverlay"
          :initial-root-path="effectiveSessionRootPath"
          :session-root-path="effectiveSessionRootPath"
          :session-key="chatFileReaderSessionKey"
          :legacy-session-key="legacyChatFileReaderSessionKey"
          :enable-global-drop="false"
          :show-pick-file-button="false"
          bare-html-preview
          :show-tab-local-file-actions="true"
          :markdown-is-dark="markdownIsDark"
          custom-markstream-id="chat-file-reader-markstream"
          :sync-workspace-branch="props.syncWorkspaceBranch"
          @capture-context-reference="handleCaptureFileReaderContextReference"
          @add-context-reference="handleAddFileReaderContextReference"
          @clear-selection-context-reference="handleClearFileReaderSelectionContextReference"
          @clear-context-references="clearFileReaderContextReferences"
        >
          <template #empty>
            <div class="space-y-2 px-5 text-center">
              <div class="font-medium text-base-content/70">{{ t("fileReader.emptyTitle") }}</div>
              <div class="text-xs leading-relaxed text-base-content/50">{{ t("fileReader.emptyDescription") }}</div>
            </div>
          </template>
        </FileReaderPanel>
        <div v-else-if="chatRightPanelMode === 'sideChat'" class="flex h-full min-h-0 w-full flex-col bg-base-200">
          <slot name="side-chat-panel" />
        </div>
        <div v-else-if="chatRightPanelMode === 'teamMember'" class="flex h-full min-h-0 w-full flex-col bg-base-200">
          <slot name="team-member-panel" />
        </div>
        <div v-else-if="chatRightPanelMode === 'kanban'" class="pai-panel-enter flex h-full min-h-0 w-full flex-col bg-base-200">
          <KanbanBoardPanel
            :issues="kanbanIssues"
            :loading="kanbanLoading"
            :error-text="kanbanErrorText"
            :approving-number="kanbanApprovingNumber"
            :leader-name="personaName"
            :leader-avatar-url="assistantAvatarUrl"
            :persona-avatar-url-map="personaAvatarUrlMap"
            :persona-name-map="personaNameMap"
            :team-members="teamMembers"
            @approve="approveKanbanIssue"
            @open-plan="openHomeFile"
            @reference="attachKanbanIssueReference"
          />
        </div>
        <div v-else-if="chatRightPanelMode === 'browser'" class="pai-panel-enter flex h-full min-h-0 w-full flex-col bg-base-200">
          <BrowserPreviewPanel
            class="min-h-0 flex-1"
            :conversation-id="activeConversationId"
            :attached-source-keys="browserAttachedSourceKeys"
            :server-urls="browserServerUrls"
            @insert-to-chat="handleBrowserPreviewInsert"
            @remove-attachment="handleBrowserPreviewRemoveAttachment"
          />
        </div>
        <div v-else-if="chatRightPanelMode === 'monitor'" class="flex h-full min-h-0 w-full flex-col bg-base-200">
          <ToolReviewSidebar class="pai-panel-enter min-h-0 flex-1"
            :active-tab="toolReviewSidebarActiveTab"
            :batches="toolReviewBatches" :current-batch-key="toolReviewCurrentBatchKey"
            :detail-map="toolReviewDetailMap" :segment-map="toolReviewSegmentMap"
            :detail-loading-call-id="toolReviewDetailLoadingCallId"
            :reviewing-call-id="toolReviewReviewingCallId" :batch-reviewing-key="toolReviewBatchReviewingKey"
            :error-text="toolReviewErrorText"
            :markdown-is-dark="markdownIsDark"
            :active-conversation-id="activeConversationId"
            :current-workspace-name="currentWorkspaceName" :current-workspace-root-path="currentWorkspaceRootPath"
            :workspaces="workspaces"
            :agent-options="toolReviewAgentOptions"
            :delegate-statuses="delegateStatuses"
            :delegate-statuses-error-text="delegateStatusesErrorText"
            @select-batch="setToolReviewCurrentBatchKey" @load-item-detail="loadToolReviewItemDetail"
            @review-item="runToolReviewForCall" @review-batch="runToolReviewForBatch"
            @open-delegate-detail="openDelegateArchiveDetail"
            @abort-delegate="abortDelegate"
            @assistant-link-click="handleAssistantLinkClick"
            @open-file="openHomeFile"
            @timer-saved="refreshRunningTimerCount"
          />
        </div>
          </div>
        </div>
        </div>
      </Transition>
    </div>

    <FileLinkContextMenu
      :state="fileLinkMenuState"
      @open-in-sidebar="handleFileLinkOpenInSidebar"
      @close="closeFileLinkMenu"
    />

  </div>
</template>

<script setup lang="ts">
import "../../../themes/scholar/chat-stage.css";
import { computed, nextTick, onBeforeUnmount, onMounted, provide, reactive, ref, shallowRef, toRef, watch, type Ref } from "vue";
import { useI18n } from "vue-i18n";
import { alertDialog } from "../../shared/services/confirm-dialog";
import { isDarkAppTheme, isVscodeHost } from "../../shell/composables/use-app-theme";
import {
  useChatComposerAppearance,
  visibleChatComposerContextGroups,
} from "../../shell/composables/use-chat-composer-appearance";
import { useChatMessageAppearance } from "../../shell/composables/use-chat-message-appearance";
import AppIcon from "../../shared/components/AppIcon.vue";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";
import { isMobileDevice } from "../../shared/utils/mobile-device";
import {
  copyTransportChatImageToClipboard,
  getTransportHostContext,
  invokeTauri,
  onTransportNotification,
  onTransportRecovered,
  openTransportExternalUrl,
  openTransportLocalDirectory,
  openTransportLocalFileReference,
  readTransportChatImage,
  resolveLocalFileUrl,
  saveTransportChatImageAs,
  setConversationExternalModel,
  writeTransportClipboardText,
} from "../../../services/tauri-api";
import type { ApiConfigItem, ApiProviderConfigItem, ChatConversationOverviewItem, ChatMentionEntry, ChatMentionTarget, ChatMessageBlock, ChatPersonaPresenceChip, ChatTodoItem, ConversationDelegateStatusSummary, ConversationForwardTarget, IdeContextReferenceItem, IdeContextWorkspaceGroup, RemoteImContactConversationOption, ShellWorkMode, ShellWorkspace } from "../../../types/app";
import ChatMessageItem from "../components/ChatMessageItem.vue";
import ChatSystemNoticeItem from "../components/ChatSystemNoticeItem.vue";
import PaiQqMessageTracks from "../components/PaiQqMessageTracks.vue";
import PaiQqDelegateResult from "../components/PaiQqDelegateResult.vue";
import { useQqMessageTracks } from "../composables/use-qq-message-tracks";
import ChatQuestionPanel from "../components/ChatQuestionPanel.vue";
import ChatBranchGuardDialog from "../components/dialogs/ChatBranchGuardDialog.vue";
import type { BranchGuardCheck } from "../composables/use-chat-branch-guard";
import ChatComposerPanel from "../components/ChatComposerPanel.vue";
import TimelineSnakeBoard from "../components/TimelineSnakeBoard.vue";
import { SESSION_FLOAT_FROST_CIRCLE, SESSION_GHOST_CIRCLE, SESSION_TIMELINE_CIRCLE } from "../components/session-float-styles";
import RemoteImContactEnergyDashboard from "../components/RemoteImContactEnergyDashboard.vue";
import AgentPersonaSelect from "../../shared/components/AgentPersonaSelect.vue";
import FileLinkContextMenu from "../../shared/components/FileLinkContextMenu.vue";
import { useFileLinkContextMenu } from "../../shared/composables/use-file-link-context-menu";
import DraftRecipientCard from "../components/DraftRecipientCard.vue";
import FloatingScrollbar from "../../shell/components/FloatingScrollbar.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import ChatConversationSidebar from "../components/ChatConversationSidebar.vue";
import ChatWorkspaceToolbar from "../components/ChatWorkspaceToolbar.vue";
import WorkspaceConfigCard from "../../shared/components/WorkspaceConfigCard.vue";
import TeamRecruitMenu from "../components/TeamRecruitMenu.vue";
import TeamMemberTileGrid from "../components/TeamMemberTileGrid.vue";
import { isTeamMemberFinished, teamMemberWorkRank, type TeamMemberTileItem } from "../components/team-member-tile";
import ToolReviewSidebar from "../components/ToolReviewSidebar.vue";
import ChatHomePanel from "../components/ChatHomePanel.vue";
import BrowserPreviewPanel from "../components/preview/BrowserPreviewPanel.vue";
import type { LatestPlanSummary } from "../components/chat-home/HomePlanCard.vue";
import ChatRightPanelNav from "../components/ChatRightPanelNav.vue";
import ChatTitlebarQuickActions from "../components/ChatTitlebarQuickActions.vue";
import ToolReviewTargetDialog from "../components/ToolReviewTargetDialog.vue";
import FileReaderPanel from "../../file-reader/components/FileReaderPanel.vue";
import { useHomeWorkspaceGit } from "../composables/use-home-workspace-git";
import {
  listSessionFilePaths,
  readFileReaderSessionState,
  removeFilePathFromSessionState,
  writeFileReaderSessionState,
} from "../../file-reader/file-reader-session";
import { normalizePath } from "../../file-reader/utils";
import PanelTabStrip from "../../shared/components/PanelTabStrip.vue";
import {
  EMPTY_PANEL_CONTEXT_MENU,
  EMPTY_PANEL_TABS,
  type PanelTabStripContextMenuItem,
  type PanelTabStripItem,
  type PanelTabStripVariant,
} from "../../shared/components/panel-tab-strip.types";
import ChatImagePreviewDialog from "../components/dialogs/ChatImagePreviewDialog.vue";
import ChatGoalTaskDialog from "../components/dialogs/ChatGoalTaskDialog.vue";
import TimerCreateCard from "../components/dialogs/TimerCreateCard.vue";
import type { NormalizedTodo } from "../components/ConversationTodoDropdown.vue";
import CompactionSummaryCard from "../components/CompactionSummaryCard.vue";
import ConversationAutoPushCard from "../components/ConversationAutoPushCard.vue";
import { useChatImagePreview } from "../composables/use-chat-image-preview";
import { useHomeAutomation } from "../composables/use-home-automation";
import { useChatMessageActions } from "../composables/use-chat-message-actions";
import { useChatScrollLayout } from "../composables/use-chat-scroll-layout";
import { useChatVirtualStartMargin } from "../composables/use-chat-virtual-start-margin";
import { probeChatScroll } from "../composables/chat-scroll-probe";
import type { TerminalApprovalConversationItem } from "../../shell/composables/use-terminal-approval";
import { isAbsoluteLocalPath, isAssistantSpacePath, normalizeLocalLinkHref, parseLocalFileReference } from "../utils/local-link";
import { buildConversationSections, buildWorkspaceConversationSections, canonicalWorkspaceRootForComparison, type ConversationSection } from "../utils/conversation-sections";
import { defaultWorkspaceNameFromPath, normalizeWorkspacePathKey, stripExtendedPathPrefix } from "../../../utils/shell-workspaces";
import { pushRecentWorkspacePath, recentWorkspacePaths } from "../../../utils/recent-workspaces";
import { type ChatRenderItem, isRightAlignedMessage, isCompactionBlock, isPlanExecutionCompactionBlock, canOpenInFileReader, fileExtensionFromPath } from "../utils/chat-render";
import { FileReaderMissingFileError } from "../../file-reader/file-reader-errors";
import { CHAT_USAGE_PERCENT_KEY } from "../components/input-panel/chat-context-usage-key";
import {
  isSessionPersonaBlock as isSessionPersonaBlockShared,
  isUserBlock,
  buildTimelineAnchors,
  mergeAndSortChapterMarks,
  findLastLoadedChapterBlockIndex,
  type TimelineAnchor,
} from "../utils/timeline-anchors";
import { isSystemSpeakerId } from "../../shared/builtin-persona-ids";
import { isExternalAgentSession } from "../utils/external-agent-session";
import { resolveExternalModelDisplay } from "../utils/external-agent-model-display";
import { computeTimelineSegmentStarts, resolveTimelineVisibleStartIndex } from "../utils/timeline-segments";
import { computeSessionTopColumnOffset, isSessionTopColumnOffsetSettled } from "../utils/session-top-column-offset";
import { isSessionToolbarBehindElasticSpace } from "../utils/session-toolbar-visibility";
import InlineMarkdownText from "../markdown/InlineMarkdownText.vue";
import { clearFileReaderContextCandidates } from "../utils/file-reader-context-tags";
import {
  buildConversationQuestionAnswerPayload,
  buildConversationQuestionAnswerText,
  buildConversationQuestionItems,
  pruneConversationQuestionAnswers,
  type ConversationQuestionAnswerMap,
  type ConversationQuestionView,
} from "../utils/conversation-question";
import { useIdeContext } from "../composables/use-ide-context";
import { useDelegateStatus } from "../composables/use-delegate-status";
import { useBackgroundShell } from "../composables/use-background-shell";
import { useRemoteImContactDashboard } from "../composables/use-remote-im-contact-dashboard";
import { useChatVirtualList } from "../composables/use-chat-virtual-list";
import { Virtualizer } from "virtua/vue";
import { useChatPanes, PANE_WIDTH_LIMITS, type UseChatPanesOptions } from "../composables/use-chat-panes";
import { useChatSelection } from "../composables/use-chat-selection";
import { useChatConversationCtx, type ChatStatusBanner, type ChatStatusBannerTone } from "../composables/use-chat-conversation-ctx";
import { useChatScrollOrchestration } from "../composables/use-chat-scroll-orchestration";
import { useChatToolReviewHandlers } from "../composables/use-chat-tool-review-handlers";
import type { ToolReviewCodeReviewScope, ToolReviewCommitOption } from "../composables/use-chat-tool-review";
import type { ChatMonitorPanelMode, ChatRightPanelMode } from "../composables/chat-ui-layout-storage";
import { useChatBlockTracking } from "../composables/use-chat-block-tracking";
import type { TimerEntry } from "../utils/timer-entry";
import { applyTimerActivePush } from "../composables/use-timer-active-cache";
import type { AgentPersonaOption } from "../../shared/agent-persona-options";
import type { AppIconName } from "../../shared/icons/icon-map";
import { clearNativeTextSelection } from "../../../utils/native-selection";
import { registerShortcutHandlers } from "../../shortcuts/shortcut-store";
import PaiConversationSearchPanel from "../components/PaiConversationSearchPanel.vue";
import { resolveConversationSearchTarget, type ConversationSearchSelection, type ConversationSearchNavigationTarget } from "../composables/use-conversation-search";
import KanbanBoardPanel from "../components/kanban/KanbanBoardPanel.vue";
import { useKanbanBoard } from "../composables/use-kanban-board";
import { useKanbanIssueReferences } from "../composables/use-kanban-issue-references";
import { useChatSlashCommands } from "../composables/use-chat-slash-commands";

// ==================== props / emits ====================

const props = defineProps<{
  composerScope?: "main" | "side";
  userAlias: string; personaName: string; userAvatarUrl: string; assistantAvatarUrl: string;
  personaNameMap: Record<string, string>; personaAvatarUrlMap: Record<string, string>;
  mentionEntries: ChatMentionEntry[]; selectedMentions: ChatMentionTarget[];
  latestUserText: string; latestUserImages: Array<{ mime: string; bytesBase64: string }>;
  frontendRoundPhase: "idle" | "queued" | "waiting" | "streaming";
  submitPending?: boolean;
  chatErrorText: string; clipboardImages: Array<{ mime: string; bytesBase64: string; previewDataUrl?: string; browserSourceKey?: string }>;
  queuedAttachmentNotices: Array<{ id: string; fileName: string; path: string; mime: string; pending?: boolean; browserSourceKey?: string }>;
  chatInput: string;
  conversationCallPrimaryApiConfigId: string; preferredChatModelId?: string; toolReviewApiConfigId?: string; toolReviewRefreshTick: number; chatModelOptions: ApiConfigItem[];
  /** 模型选择器读的嵌套配置：供应商可以直接给，模型按能力口径在组件内筛 */
  apiProviders: ApiProviderConfigItem[];
  planModeEnabled: boolean; chatUsagePercent: number;
  wheelchairModeEnabled?: boolean;
  wheelchairSuggestion?: { type: "suggest" | "options"; text: string; options: string[] } | null;
  mediaDragActive: boolean; chatting: boolean; trimming: boolean; trimmingConversationId?: string;
  compactingConversation: boolean; compactingConversationId?: string;
  conversationBusy: boolean; frozen: boolean; messageBlocks: ChatMessageBlock[];
  hasMoreHistory: boolean; loadingOlderHistory: boolean;
  latestOwnMessageAlignRequest: number; conversationScrollToBottomRequest: number; scrollToBottomBehavior: "auto" | "smooth" | "own_top" | "manual" | "follow";
  currentWorkspaceName: string; currentWorkspaceDisplayName?: string; currentWorkspaceRootPath: string; workspaces: ShellWorkspace[];
  currentWorkspaceAutonomousMode?: boolean;
  currentWorkspaceWorkMode?: ShellWorkMode;
  currentWorkspaceBranch?: string;
  currentWorkspaceWorktreePath?: string;
  currentWorkspaceWorktreeExists?: boolean;
  /** 发送前的分支确认：主动回读工作目录分支，不一致时返回 prompt，由调用方拦住这次发送 */
  checkBranchBeforeSend?: () => Promise<BranchGuardCheck>;
  /** 「继续对话」：把会话记录改成当前仓库分支 */
  acceptBranchGuardPrompt?: () => void;
  configShellWorkspaces?: ShellWorkspace[];
  saveDraftWorkspaces?: (items: ShellWorkspace[], autonomousMode: boolean, workMode: ShellWorkMode, shellWorkBranch?: string, shellWorktreePath?: string) => Promise<void>;
  /** 会话内自己切分支成功后按工作目录同步「本会话工作分支」记录，避免下次发送时拦自己 */
  syncWorkspaceBranch?: (workspacePath: string) => Promise<void>;
  draftWorkspaceGitRootCheck?: (path: string) => Promise<boolean>;
  activeAgentId: string; activeConversationId: string; currentTodos: ChatTodoItem[];
  /** 独立/追问会话宿主直接传入的章节标记（主窗口缺省，从会话列表投影中读取）。 */
  conversationChapters?: import("../../../types/app").ConversationChapterMark[];
  /** 外部智能体执行者的智能体 id：当前会话属于其中之一时，输入区不摆内部模型选择器 */
  externalAgentIds?: string[];
  /**
   * 外部智能体配置，按智能体 id 索引。
   * 模型清单就存在这份配置里（`external.models`），输入区直接读，不必每次起外部智能体。
   */
  /** 配置写完后重载智能体名单：外部模型选择器的受控值取自这份快照 */
  externalAgentSpecs?: Record<string, {
    backend: string;
    program?: string | null;
    model?: string | null;
    thinkingLevel?: string | null;
    models?: Array<{ id: string; label: string; isDefault?: boolean; thinkingLevels?: Array<{ value: string; label: string }> }>;
  }>;
  /**
   * 当前会话记录的外部模型与档位。
   *
   * 追问/队员面板没有会话列表可查，由宿主从会话快照 `conversationMeta.externalAgent` 取来传下。
   * **不传**表示宿主没提供这一路信息，改从会话列表里找；传 `null` 或对象表示宿主明确表态。
   *
   * 为什么整成一个对象而不是三个 boolean/string prop：Vue 的 Boolean prop 在宿主不传时会被
   * 转成 `false`（`resolvePropValue` 的 boolean casting），`undefined` 三态直接消失，
   * 主窗口那条路就会永远走「宿主已表态」分支、把会话列表这一级彻底跳过。
   * Object prop 不做这种强转，缺省就是 `undefined`。
   */
  externalSession?: {
    model?: string | null;
    thinkingLevel?: string | null;
    bindingPresent?: boolean;
  } | null;
  /**
   * 当前会话的待答题目：来源是 `conversation_metadata.questions_json` 那一列的读出值，
   * 切会话时随快照一次到位，推送时由窗口层刷新。视图层不自己再拉一次。
   */
  conversationQuestionSnapshot?: ConversationQuestionView[];
  goalActive: boolean; goalDialogOpen: boolean;
  goalSaving: boolean; goalError: string;
  activeGoalTask: { taskId: string; goal: string; why: string; todo: string; endAtLocal: string; remainingHours: number } | null;
  recentGoalTaskHistory: Array<{ goal: string; why: string; todo: string; durationHours: number }>;
  currentTheme: string; unarchivedConversationItems: ChatConversationOverviewItem[];
  remoteImContactConversations: RemoteImContactConversationOption[];
  conversationItems?: ChatConversationOverviewItem[]; sideConversationListVisible: boolean;
  initialToolReviewPanelOpen: boolean;
  conversationListTab: "local" | "contact" | "timer";
  chatLeftPanelMode: "local" | "contact" | "timer";
  chatRightPanelMode: ChatRightPanelMode;
  chatRightPanelCanGoBack?: boolean;
  /** 标题栏那条右面板分界线按下的事件，接住后交给本组件面板缩放逻辑 */
  paneResizeStart?: { side: "left" | "right"; event: PointerEvent } | null;
  /** 右面板常驻标题栏的标签：侧边会话 / 队伍成员由上层提供，文件页和工具审查在本组件内取 */
  sideChatTabs?: PanelTabStripItem[];
  teamMemberTabs?: PanelTabStripItem[];
  activeSideConversationId?: string;
  activeSideConversationReadOnly?: boolean;
  chatMonitorPanelMode: ChatMonitorPanelMode;
  sideChatPanelEnabled?: boolean;
  secretaryTile?: {
    conversationId: string;
    label: string;
    unreadCount?: number;
    busy?: boolean;
  } | null;
  teamVisible?: boolean;
  /** 首页队员状态表数据：字段形状对齐队员磁贴，头像由磁贴按 agentId 查下表 */
  teamMembers?: Array<{
    conversationId: string;
    title: string;
    /** 标题降级链用：会话标题 → 摘要标题 → 时间 → 人格名 */
    summaryTitle?: string;
    updatedAt?: string;
    lastMessageAt?: string;
    teamName?: string;
    agentId?: string;
    agentName?: string;
    runtimeState?: string;
    /** 他手上在办的那条议题；没有就退回 memberState */
    activeIssue?: { number: number; title: string; status: string };
    /** 运行时三态：busy / idle / error */
    memberState?: string;
    modelName?: string;
    currentTodos?: ChatTodoItem[];
  }>;
  /** 队员磁贴的头像来源：按 agentId 查，不在这里按人格名反查 */
  teamMemberAvatarUrlMap?: Record<string, string>;
  /** 招募进行中：队员栏加号下拉据此禁用并显示进度 */
  teamRecruitBusy?: boolean;
  /** 上次招募失败的原因：非空时摊在下拉里，可直接重试 */
  teamRecruitError?: string;
  createConversationAgentOptions: AgentPersonaOption[];
  recipientOptionsReady?: boolean;
  defaultCreateConversationAgentId: string;
  ideContextGroups: IdeContextWorkspaceGroup[];
  terminalApprovals?: TerminalApprovalConversationItem[];
  terminalApprovalConversationIds?: Set<string>;
  terminalApprovalResolving?: boolean;
  hideConversationControlPanel?: boolean;
  /** 追问面板没有会话操作，但仍要能添加附件；不传则跟随会话操作开关。 */
  showAttachAction?: boolean;
  showOpenInBrowserButton?: boolean;
  systemNotificationMode?: boolean;
  hideWorkspaceButton?: boolean;
  workspaceAccess?: "approval" | "full_access" | "";
  readOnly?: boolean;
}>();

/** 手机端专用主聊天视图：无标题栏，顶部三颗悬浮按钮驱动左右侧栏滑入。 */
const mobileView = props.composerScope !== "side" && isMobileDevice();

const emit = defineEmits<{
  (e: "update:chatInput", value: string): void;
  (e: "addMention", value: ChatMentionTarget): void;
  (e: "removeMention", value: string | { agentId: string }): void;
  (e: "sideConversationListVisibleChange", value: boolean): void;
  (e: "toolReviewPanelOpenChange", value: boolean): void;
  (e: "openChatReaderFile", path: string, line?: number): void;
  (e: "openChatReaderDirectory", path: string, line?: number): void;
  (e: "openSideChatPanel"): void;
  (e: "openSecretaryTile"): void;
  (e: "openTeamMember", conversationId: string): void;
  (e: "openTeamManagement"): void;
  /** 队员栏加号下拉里选中某个智能体：招募成队员，由宿主调后端并回吐忙碌/错误状态 */
  (e: "recruitTeamMember", agentId: string): void;
  (e: "sidePanelWidthsChange", value: { leftWidth: number; rightWidth: number }): void;
  (e: "sidePanelWidthsCommit", value: { leftWidth: number; rightWidth: number }): void;
  (e: "update:conversation-list-tab", value: "local" | "contact" | "timer"): void;
  (e: "update:chatLeftPanelMode", value: "local" | "contact" | "timer"): void;
  (e: "update:chatRightPanelMode", value: ChatRightPanelMode): void;
  (e: "goBackChatRightPanel"): void;
  (e: "selectSideConversationTab", key: string): void;
  (e: "closeSideConversationTab", key: string): void;
  (e: "closeSideConversationTabsScoped", key: string, scope: "left" | "right" | "others"): void;
  (e: "openSideChatNewPage"): void;
  (e: "update:chatMonitorPanelMode", value: ChatMonitorPanelMode): void;
  (e: "removeClipboardImage", index: number): void;
  (e: "removeQueuedAttachmentNotice", index: number): void;
  (e: "pickAttachments", kind?: "image" | "file"): void;
  /**
   * 右面板把一张已经合成好的标注图交给输入框附件队列。
   * 本组件只持有 `clipboardImages` 的数组副本，ref 在宿主那一层，所以必须往上递一层。
   */
  (e: "queueImageAttachment", file: File, browserSourceKey?: string): void;
  /** 浏览器面板反选/撤销/清空时按来源键删附件：附件区删附件则由来源键清单回落面板，不走这条。 */
  (e: "removeClipboardImageBySourceKey", sourceKey: string): void;
  (e: "update:conversationPreferredApiConfigId", value: string): void;
  (e: "updateWorkspaceAccess", value: "approval" | "full_access"): void;
  (e: "update:planModeEnabled", value: boolean): void;
  (e: "update:wheelchairModeEnabled", value: boolean): void;
  (e: "dismissWheelchairSuggestion"): void;
  (e: "sendChat", payload?: { text?: string; extraTextBlocks?: string[] }): void;
  (e: "stopChat"): void; (e: "trimConversation"): void; (e: "openConversationList"): void; (e: "openSettings"): void;
  (e: "clearChatError"): void;
  (e: "refreshConversationAfterStorageRepair"): void;
  (e: "createConversationBranchFromTurn", payload: { turnId: string }): void;
  (e: "branchConversationFromCurrent"): void;
  (e: "recallTurn", payload: { turnId: string }): void;
  (e: "regenerateTurn", payload: { turnId: string }): void;
  (e: "confirmPlan", payload: { messageId: string }): void;
  (e: "openGoalTask"): void; (e: "startGoalTask", objective: string): void; (e: "openCodeReview"): void;
  (e: "closeGoalTask"): void;
  (e: "saveGoalTask", payload: { durationHours: number; goal: string; why: string; todo: string }): void;
  (e: "stopGoalTask"): void;
  (e: "timerSaved"): void;
  (e: "switchConversation", payload: ConversationSearchNavigationTarget): void;
  (e: "renameConversation", payload: { conversationId: string; title: string }): void;
  (e: "archiveConversation", conversationId: string): void;
  (e: "exportConversation", conversationId: string): void;
  (e: "branchConversation", conversationId: string): void;
  (e: "deleteConversation", conversationId: string): void;
  (e: "rebindConversationRecipient", payload: { conversationId: string; agentId: string }): void;
  (e: "updateDraftConversation", payload: { conversationId: string; agentId?: string; preferredApiConfigId?: string | null; title?: string | null }): void;
  (e: "createConversation", input?: { title?: string; agentId?: string; copyCurrent?: boolean; importPath?: string; workspaceRootPath?: string; shellWorkspaces?: ShellWorkspace[]; shellWorkMode?: ShellWorkMode; shellAutonomousMode?: boolean }): void;
  (e: "loadOlderHistory"): void; (e: "loadOlderCompactionSegment"): void; (e: "loadOlderUntilMessage", targetMessageId: string): void; (e: "reachedBottom"): void;
  (e: "jumpToConversationBottom"): void;
  (e: "refreshToolReviewMessage", payload: { conversationId: string; messageId: string }): void;
  (e: "selectionActionCopy", payload: { count: number; messageIds: string[]; blocks: ChatMessageBlock[]; conversationId?: string }): void;
  (e: "selectionActionCopyError", payload: { count: number; messageIds: string[]; blocks: ChatMessageBlock[]; conversationId?: string; error: string }): void;
  (e: "selectionActionBranch", payload: { count: number; messageIds: string[]; blocks: ChatMessageBlock[]; conversationId?: string }): void;
  (e: "selectionActionForward", payload: { count: number; messageIds: string[]; blocks: ChatMessageBlock[]; conversationId?: string; target: ConversationForwardTarget }): void;
  (e: "selectionActionDelegate", payload: { count: number; messageIds: string[]; blocks: ChatMessageBlock[]; conversationId?: string; agentId: string; presetId: string; why: string; goal: string; todo: string; apiConfigId?: string }): void;
  (e: "selectionActionShare", payload: { count: number; messageIds: string[]; blocks: ChatMessageBlock[]; conversationId?: string; exportFormat?: "html" | "png" | "copyPng" }): void;
  (e: "approveTerminalApproval", requestId: string, reason?: string): void;
  (e: "denyTerminalApproval", requestId: string, reason?: string): void;
  (e: "approveTerminalApprovalForSession", requestId: string): void;
  (e: "approveTerminalApprovalForWorkspace", requestId: string): void;
}>();

// ==================== basic state ====================

const { t, locale } = useI18n();
function handleWrapUpAction(payload: { text: string }) {
  if (qqSendBlocked.value) return;
  const text = String(payload?.text || "").trim();
  if (!text) return;
  emit("sendChat", { text });
}
const chatReaderPanelRef = ref<InstanceType<typeof FileReaderPanel> | null>(null);
const chatScrollbarRef = ref<InstanceType<typeof FloatingScrollbar> | null>(null);
const linkOpenErrorText = ref("");
const conversationSummaryCard = ref<{ visible: boolean; text: string; messageId: string }>({ visible: false, text: "", messageId: "" });
const compactionSummaryContextMenu = ref<{ x: number; y: number; block: ChatMessageBlock } | null>(null);
const composerPanelRef = ref<{ focusInput: (opts?: FocusOptions) => void } | null>(null);
const timerDialogOpen = ref(false);
const timerDialogMode = ref<"create" | "edit">("create");
const timerDialogTimer = ref<TimerEntry | null>(null);
const autoPushCardOpen = ref(false);
const autoPushSaving = ref(false);
const autoPushEnabled = ref(false);
const autoPushSelectedContactId = ref("");
const proactiveContactOptions = computed(() => {
  const qqIds = new Set(props.conversationItems?.filter((item) => item.remotePlatform === "qq_official")
    .map((item) => item.conversationId));
  return props.remoteImContactConversations.filter((item) => !qqIds.has(item.conversationId));
});
const autoPushContactOptions = computed(() =>
  proactiveContactOptions.value.filter((item) => item.channelEnabled !== false),
);

type WebAccessInfo = {
  running: boolean;
  enabled: boolean;
  localUrl: string;
};

const codeReviewDialogOpen = ref(false);
const LAUNCH_PANEL_STORAGE_KEY = "easy_call.tool_launch_panel.v1";
/** 记住上一次选择的入口面板，下次打开沿用；首次默认自定义委托 */
function readLaunchPanel(): "delegate" | "review" {
  try {
    return window.localStorage.getItem(LAUNCH_PANEL_STORAGE_KEY) === "review" ? "review" : "delegate";
  } catch {
    return "delegate";
  }
}
function writeLaunchPanel(value: "delegate" | "review") {
  try {
    window.localStorage.setItem(LAUNCH_PANEL_STORAGE_KEY, value);
  } catch {
    // 记不住不影响本次使用
  }
}
const launchPanel = ref<"delegate" | "review">(readLaunchPanel());
const launchDelegating = ref(false);
const launchDialogRef = ref<InstanceType<typeof ToolReviewTargetDialog> | null>(null);
const codeReviewErrorText = ref("");
/** 对话卡片默认模型 = 当前会话模型：优先会话显式首选，回退本次调用主模型 */
const launchDialogDefaultApiConfigId = computed(() =>
  String(props.preferredChatModelId || "").trim()
  || String(props.conversationCallPrimaryApiConfigId || "").trim(),
);
const commitOptions = ref<ToolReviewCommitOption[]>([]);
const commitOptionsLoading = ref(false);
const commitTotal = ref(0);
const commitPage = ref(1);
const commitPageSize = ref(5);

type ToolReviewSidebarTab = "tools" | "delegates" | "timers" | "fastRequests";

const monitorPanelTabs = computed<Array<{ key: ChatMonitorPanelMode; label: string; icon: AppIconName; closeable: false }>>(() => [
  { key: "delegate", label: t("chat.toolReview.delegatesTab"), icon: "network", closeable: false },
  { key: "timers", label: t("chat.toolReview.timersTab"), icon: "clock", closeable: false },
  { key: "tools", label: t("chat.toolReview.toolsTab"), icon: "file-diff", closeable: false },
  { key: "fastRequests", label: t("chat.toolReview.overviewOthers"), icon: "inbox", closeable: false },
]);

const toolReviewSidebarActiveTab = computed<ToolReviewSidebarTab>(() => {
  if (props.chatMonitorPanelMode === "tools") return "tools";
  if (props.chatMonitorPanelMode === "timers") return "timers";
  if (props.chatMonitorPanelMode === "fastRequests") return "fastRequests";
  return "delegates";
});

// ==================== 右面板常驻标题栏 ====================

/**
 * 标题栏的标签按当前页面取，标题栏元素本身不随页面切换重建：
 * 文件页读阅读器（它不再自己画标签条）、工具审查读本组件的列表、
 * 会话页读上层传进来的标签。
 */
const rightPanelHeaderTabs = computed<PanelTabStripItem[]>(() => {
  const mode = props.chatRightPanelMode;
  if (mode === "reader") return chatReaderPanelRef.value?.headerTabs || EMPTY_PANEL_TABS;
  if (mode === "monitor") return monitorPanelTabs.value;
  // 议题页、内置浏览器页都只有一个视图：标签栏是纯占地方，整条不渲染，标题由 mode 的 aria-label 表达。
  if (mode === "kanban" || mode === "browser") return EMPTY_PANEL_TABS;
  if (mode === "sideChat") return props.sideChatTabs || EMPTY_PANEL_TABS;
  if (mode === "teamMember") return props.teamMemberTabs || EMPTY_PANEL_TABS;
  return EMPTY_PANEL_TABS;
});

const rightPanelHeaderActiveKey = computed(() => {
  const mode = props.chatRightPanelMode;
  if (mode === "reader") return String(chatReaderPanelRef.value?.activePath || "");
  if (mode === "monitor") return String(props.chatMonitorPanelMode || "");
  if (mode === "sideChat" || mode === "teamMember") return String(props.activeSideConversationId || "");
  return "";
});

/** 文件标签是文件专用样式（圆角块、悬停换成关闭按钮），其余页用默认样式 */
const rightPanelHeaderVariant = computed<PanelTabStripVariant>(() =>
  props.chatRightPanelMode === "reader" ? "file" : "default",
);

const rightPanelHeaderAriaLabel = computed(() => {
  const mode = props.chatRightPanelMode;
  if (mode === "reader") return t("fileReader.tabs");
  if (mode === "monitor") return t("chat.monitorPanelTab");
  if (mode === "kanban") return t("chat.kanban.boardTitle");
  if (mode === "browser") return t("chat.browserPreview.title");
  if (mode === "sideChat") return t("chat.sideChat.title");
  if (mode === "teamMember") return t("chat.teamMember.blockTitle");
  return t("chat.homePanel.title");
});

const rightPanelHeaderContextMenu = computed<PanelTabStripContextMenuItem[]>(() =>
  props.chatRightPanelMode === "reader"
    ? (chatReaderPanelRef.value?.headerContextMenuItems || EMPTY_PANEL_CONTEXT_MENU)
    : EMPTY_PANEL_CONTEXT_MENU,
);

/** 文件页尾部两个面板开关的状态留在阅读器里，这里只读出来画按钮 */
const readerFilesPanelOpen = computed(() => !!chatReaderPanelRef.value?.isFilesPanelOpen);
const readerGitPanelOpen = computed(() => !!chatReaderPanelRef.value?.isGitPanelOpen);
const readerDirectoryTreeRoot = computed(() => chatReaderPanelRef.value?.directoryTreeRoot || null);
const readerDirectoryToggleTargetPath = computed(() =>
  String(chatReaderPanelRef.value?.directoryToggleTargetPath || ""),
);
const readerGitPanelWorkspacePath = computed(() =>
  String(chatReaderPanelRef.value?.gitPanelWorkspacePath || ""),
);

function handleRightPanelHeaderSelect(key: string) {
  const mode = props.chatRightPanelMode;
  if (mode === "reader") {
    void chatReaderPanelRef.value?.setActiveTab(key);
    return;
  }
  if (mode === "monitor") {
    selectMonitorPanelTab(key);
    return;
  }
  if (mode === "sideChat" || mode === "teamMember") {
    emit("selectSideConversationTab", key);
  }
}

function handleRightPanelHeaderClose(key: string) {
  const mode = props.chatRightPanelMode;
  if (mode === "reader") {
    void chatReaderPanelRef.value?.closeTab(key);
    return;
  }
  if (mode === "sideChat" || mode === "teamMember") {
    emit("closeSideConversationTab", key);
  }
}

function handleRightPanelHeaderCloseScoped(key: string, scope: "left" | "right" | "others") {
  const mode = props.chatRightPanelMode;
  if (mode === "reader") {
    if (scope === "left") void chatReaderPanelRef.value?.closeTabsToLeftOf(key);
    else if (scope === "right") void chatReaderPanelRef.value?.closeTabsToRightOf(key);
    else void chatReaderPanelRef.value?.closeOtherTabs(key);
    return;
  }
  if (mode === "sideChat" || mode === "teamMember") {
    emit("closeSideConversationTabsScoped", key, scope);
  }
}
// ==================== messages / audio ====================

const { playingAudioId, copyMessage, stopAudioPlayback, toggleAudioPlayback } = useChatMessageActions();
const transientNotice = ref<ChatStatusBanner | null>(null);
let transientNoticeTimer = 0;

function showTransientNotice(text: string, tone: ChatStatusBannerTone = "success", quiet = false) {
  const next = String(text || "").trim();
  if (!next) return;
  transientNotice.value = { text: next, tone, quiet };
  if (transientNoticeTimer) window.clearTimeout(transientNoticeTimer);
  transientNoticeTimer = window.setTimeout(() => {
    transientNotice.value = null;
    transientNoticeTimer = 0;
  }, 2200);
}

// ==================== 聊天索引自修复 ====================
const chatStorageRepairAvailable = ref(false);
const chatStorageRepairing = ref(false);
let chatStorageProbeToken = 0;

/**
 * 报错卡片一出现就探一次该会话的索引能否读出。
 * 探测只读，不改库，也不改会话状态。
 */
async function probeChatStorageHealth(): Promise<void> {
  // 令牌必须先失效再看早退：否则上一次探测在途时错误文案被清空，
  // 它的结果回来仍会点亮按钮，把一个已经不存在的损坏重新摆到界面上。
  const token = ++chatStorageProbeToken;
  const errorText = String(props.chatErrorText || "").trim();
  const conversationId = String(props.activeConversationId || "").trim();
  if (!errorText || !conversationId) {
    chatStorageRepairAvailable.value = false;
    return;
  }
  try {
    const health = await invokeTauri<{ corrupted: boolean }>("conversation.storageHealth", {
      input: { conversationId },
    });
    if (token !== chatStorageProbeToken) return;
    chatStorageRepairAvailable.value = !!health?.corrupted;
  } catch (error) {
    if (token !== chatStorageProbeToken) return;
    chatStorageRepairAvailable.value = false;
    console.warn("[聊天索引修复] 探活失败", { conversationId, error });
  }
}

async function repairChatStorage(): Promise<void> {
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId || chatStorageRepairing.value) return;
  chatStorageRepairing.value = true;
  try {
    const outcome = await invokeTauri<{
      rebuiltConversationIds: string[];
      rebuiltMessageCount: number;
      failedConversations: Array<{ conversationId: string; detail: string }>;
    }>("conversation.repairStorage", { input: { conversationId } });
    const failed = Array.isArray(outcome?.failedConversations) ? outcome.failedConversations : [];
    const thisConversationFailed = failed.some(
      (item) => String(item?.conversationId || "").trim() === conversationId,
    );
    // 修复耗时期间用户可能已经切走，这时清错误、重读都会作用到别的会话上。
    if (String(props.activeConversationId || "").trim() !== conversationId) {
      chatStorageRepairAvailable.value = false;
      return;
    }
    if (thisConversationFailed) {
      // 这个会话没救回来：保留按钮让用户能重试，不要清掉它的错误。
      showTransientNotice(
        t("chat.storageRepairFailed", {
          error: String(failed.find((item) => String(item?.conversationId || "").trim() === conversationId)?.detail || ""),
        }),
        "error",
      );
      return;
    }
    chatStorageRepairAvailable.value = false;
    emit("clearChatError");
    // 修好的库要重新读一遍，否则报错卡片消失了、内容还是旧的。
    emit("refreshConversationAfterStorageRepair");
    if (failed.length > 0) {
      showTransientNotice(
        t("chat.storageRepairPartial", { count: failed.length, error: failed[0]?.detail || "" }),
        "error",
      );
    } else {
      showTransientNotice(t("chat.storageRepairDone", { count: Number(outcome?.rebuiltMessageCount || 0) }));
    }
  } catch (error) {
    console.warn("[聊天索引修复] 失败", { conversationId, error });
    if (String(props.activeConversationId || "").trim() === conversationId) {
      showTransientNotice(
        t("chat.storageRepairFailed", { error: String((error as Error)?.message || error || "") }),
        "error",
      );
    }
  } finally {
    chatStorageRepairing.value = false;
  }
}

watch(
  () => [String(props.chatErrorText || "").trim(), String(props.activeConversationId || "").trim()] as const,
  () => void probeChatStorageHealth(),
  { immediate: true },
);

async function copyStatusText(text: string) {
  const content = String(text || "").trim();
  if (!content) return;
  try {
    await writeTransportClipboardText(content);
  } catch (error) {
    console.warn("[状态提示] 复制失败", error);
  }
}

async function handleCopyMessage(block: ChatMessageBlock) {
  const ok = await copyMessage(block);
  if (ok) {
    showTransientNotice(t("chat.copyDone"), "success");
    return;
  }
  showTransientNotice(t("chat.copyFailed"), "error");
}

function handleCopyMessageImageDone() {
  showTransientNotice(t("chat.copyImageDone"), "success");
}

function handleCopyMessageImageFailed() {
  showTransientNotice(t("chat.copyFailed"), "error");
}

function handleSelectionCopyDone(count: number) {
  showTransientNotice(t("chat.selection.copied", { count }), "success");
}

function handleSelectionCopyFailed() {
  showTransientNotice(t("chat.copyFailed"), "error");
}

// ==================== context computed ====================

const {
  markdownIsDark, normalizedConversationTodos,
  activeConversationSummary, isCurrentConversationCompacting,
  activeConversationTerminalApprovals,
  isOrganizingContextBusy, chatStatusBanner: baseChatStatusBanner,
  latestPendingPlanMessageId,
} = useChatConversationCtx(props, isDarkAppTheme, t);

// 提问卡：终端审批转 QuestionItems，一次性提交
const approvalQuestionAnswers = ref<Record<string, { optionId: string; label: string; comment: string }>>({});

function getApprovalPersonaName(item: TerminalApprovalConversationItem): string {
  const convId = String(item.conversationId || item.sessionId || props.activeConversationId || "").trim();
  const conv = (props.conversationItems || props.unarchivedConversationItems || []).find(
    (c) => String(c.conversationId || "").trim() === convId,
  ) || activeConversationSummary.value;
  const agentId = conv?.agentId || props.activeAgentId;
  if (agentId && props.personaNameMap?.[agentId]) {
    return props.personaNameMap[agentId];
  }
  return String(props.personaName || "").trim() || t("archives.roleAssistant") || "助理";
}

const approvalQuestionItems = computed(() => {
  return activeConversationTerminalApprovals.value.map((item) => {
    const persona = getApprovalPersonaName(item);
    const des = String(item.description || item.summary || "").trim();
    let title = "";
    let desc: string | undefined = undefined;

    if (des) {
      title = t("chat.toolReview.approvalIntent", { persona, target: des });
      const reason = String(item.reason || "").trim();
      if (reason && reason !== des) {
        desc = reason;
      }
    } else {
      const fallbackSummary = String(item.toolName || item.approvalKind || "").trim();
      title = fallbackSummary ? t("chat.toolReview.approvalIntent", { persona, target: fallbackSummary }) : t("terminalApproval.title");
      desc = String(item.message || item.reason || "").trim() || undefined;
    }

    const cmd = String(item.command || "").trim();
    const rawPreview = String(item.callPreview || "").trim();
    let preview = rawPreview || cmd;
    // 保证命令始终可见：callPreview 为 raw_json/评估意见时，命令另起一行拼接
    if (rawPreview && cmd && rawPreview !== cmd && !rawPreview.includes(cmd)) {
      preview = `${rawPreview}\n\n$ ${cmd}`;
    }
    const workspaceLabel = String(item.workspaceName || item.workspacePath || "").trim();
    return {
      id: item.requestId,
      title,
      description: desc,
      previewText: preview || undefined,
      canRememberWorkspace: !!item.canRememberWorkspace,
      workspaceLabel: workspaceLabel || undefined,
      options: [
        { id: "approve", label: t("terminalApproval.approve"), kind: "direct" as const },
        { id: "deny", label: t("terminalApproval.deny"), kind: "withInput" as const, placeholder: t("chat.toolReview.optionPlaceholderRequired"), inputRequired: true },
      ],
    };
  });
});
watch(() => activeConversationTerminalApprovals.value.map((a) => a.requestId).join(","), () => {
  approvalQuestionAnswers.value = {};
});
function handleApprovalQuestionSubmit(answers: Array<{ id: string; optionId: string; label: string; comment: string }>) {
  for (const ans of answers) {
    const reason = String(ans.comment ?? "").trim() || undefined;
    if (ans.optionId === "deny") emit("denyTerminalApproval", ans.id, reason);
    else emit("approveTerminalApproval", ans.id, reason);
  }
}
function handleApprovalQuestionWorkspaceRemember(requestId: string) {
  const normalized = String(requestId || "").trim();
  if (!normalized) return;
  emit("approveTerminalApprovalForWorkspace", normalized);
}

// ==================== 会话问题队列（队长通过 question 工具写入） ====================
const conversationQuestions = ref<ConversationQuestionView[]>([]);
const conversationQuestionAnswers = ref<ConversationQuestionAnswerMap>({});
const conversationQuestionSubmitting = ref(false);

/**
 * 面板只按会话重建：同一会话里发掉一题后列表会变，但面板不能重建——
 * 重建会丢掉用户的当前题位置与已选待发的勾选。
 * 题目减少后的落点由面板自己处理（发送后停在剩下的第一题）。
 * 选中态不会残留：每次加载与提交回执都会清空 `conversationQuestionAnswers`。
 */
const conversationQuestionKey = computed(() => String(props.activeConversationId ?? ""));

const conversationQuestionItems = computed(() =>
  buildConversationQuestionItems(conversationQuestions.value),
);

/**
 * 输入卡内部的提问内容形态：会话提问优先，其次终端审批。
 * 两者都走同一个容器内切换，不再各自顶掉整块输入区。
 */
type ComposerQuestionMode = "none" | "conversation" | "terminal_approval";
const questionPanelMode = computed<ComposerQuestionMode>(() => {
  if (conversationQuestionItems.value.length > 0) return "conversation";
  if (activeConversationTerminalApprovals.value.length > 0) return "terminal_approval";
  return "none";
});
const hasPendingQuestion = computed(() => questionPanelMode.value !== "none");
/** 待答题目数：收起时窄条要显示「有 N 个问题等待确认」 */
const pendingQuestionCount = computed(() =>
  questionPanelMode.value === "conversation"
    ? conversationQuestionItems.value.length
    : approvalQuestionItems.value.length,
);
/** 展开态只活在组件内：有待答问题时默认展开，用户点问题图标或「收起」后回到普通输入。 */
const questionExpanded = ref(false);
watch(
  () => questionPanelMode.value,
  (mode) => {
    questionExpanded.value = mode !== "none";
  },
  { immediate: true },
);

/**
 * 用快照里的题目列表刷新面板。
 *
 * `resetAnswers` 只给「切会话」与「发送成功」用：前者已选内容全部失效，后者已经发出去了。
 * 拒绝单题、以及工具自行增删题走的是保留分支——只丢已经不在列表里的题目勾选，
 * 其余题的选中态留着，否则用户拒一题就得把别的题重选一遍。
 * 编号不回收也不复用（后端有测试盯着），所以按编号对齐是安全的。
 */
function applyConversationQuestionItems(
  items: ConversationQuestionView[] | undefined,
  resetAnswers: boolean,
) {
  const next = Array.isArray(items) ? items : [];
  conversationQuestions.value = next;
  conversationQuestionAnswers.value = resetAnswers
    ? {}
    : pruneConversationQuestionAnswers(next, conversationQuestionAnswers.value);
}

function handleConversationQuestionSubmit(
  answers: Array<{ id: string; optionId: string; label: string; comment: string; customText?: string }>,
  supplement?: string,
) {
  const conversationId = String(props.activeConversationId || "").trim();
  if (qqSendBlocked.value || !conversationId || conversationQuestionSubmitting.value) return;
  const payload = buildConversationQuestionAnswerPayload(answers);
  if (payload.length === 0) return;
  // 正文在前端拼好、消息立刻发出：不排在后端写操作的往返之后。
  // 发出去的是一条普通用户消息，走的就是手打那条 sendChat 通道。
  const text = buildConversationQuestionAnswerText(conversationQuestions.value, answers, supplement);
  if (!text) return;
  conversationQuestionSubmitting.value = true;
  emit("sendChat", { text });
  void invokeTauri<{ remaining: ConversationQuestionView[] }>("question_answer", {
    conversationId,
    answers: payload,
  })
    .then((result) => {
      if (String(props.activeConversationId || "").trim() !== conversationId) return;
      applyConversationQuestionItems(result?.remaining, true);
    })
    .catch((error) => {
      // 写库失败 = 这一题没被标记，面板上它本来就还在，等不到推送也对得上。
      console.error("[会话问题] 标记已答失败", error);
    })
    .finally(() => {
      conversationQuestionSubmitting.value = false;
    });
}

/**
 * 拒绝回答某一题：只把这一题从问题列表里删掉，不产生任何会话消息、不触发调度。
 * 与答复共用 `conversationQuestionSubmitting`，同一时刻只允许一个问卷操作在飞。
 */
function handleConversationQuestionReject(number: number) {
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId || conversationQuestionSubmitting.value) return;
  if (!Number.isInteger(number) || number < 1) return;
  conversationQuestionSubmitting.value = true;
  void invokeTauri<ConversationQuestionView[]>("question_reject", {
    conversationId,
    number,
  })
    .then((remaining) => {
      if (String(props.activeConversationId || "").trim() !== conversationId) return;
      applyConversationQuestionItems(remaining, false);
    })
    .catch((error) => {
      // 同上：删失败了，这一题没少，面板保持原样就是对的。
      console.error("[会话问题] 拒绝回答失败", error);
    })
    .finally(() => {
      conversationQuestionSubmitting.value = false;
    });
}

// 题目只有一个来源：窗口层 `currentChatQuestions`（快照写入 + 推送写入都落在那儿）。
// 视图层不再自己发 question_list，也不维护按会话的影子缓存。
const conversationQuestionSnapshotConversationId = ref("");
watch(
  [() => String(props.activeConversationId || "").trim(), () => props.conversationQuestionSnapshot],
  ([conversationId, items]) => {
    const switched = conversationQuestionSnapshotConversationId.value !== conversationId;
    conversationQuestionSnapshotConversationId.value = conversationId;
    applyConversationQuestionItems(items, switched);
  },
  { immediate: true },
);

const chatStatusBanner = computed(() => {
  // 修复期间独占该库，所有会话调度必须让路，这里给一条常驻提示。
  if (chatStorageRepairing.value) {
    return { text: t("chat.storageRepairPaused"), tone: "info" as ChatStatusBannerTone };
  }
  // 打开链接失败也走这条标准报错条：它可以被关掉，不像自绘提示那样只能干看着。
  if (linkOpenErrorText.value) {
    return { text: linkOpenErrorText.value, tone: "error" as ChatStatusBannerTone };
  }
  if (transientNotice.value) return transientNotice.value;
  return baseChatStatusBanner.value;
});
const requestErrorTitle = computed(() => {
  if (linkOpenErrorText.value) return t("status.openLinkFailedTitle");
  const title = t("status.errorTitleRequest");
  return title;
});
/** 报错条上的关闭：只清这条横幅自己的来源，不顺手把请求错误一起清掉。 */
function dismissChatErrorBanner() {
  if (linkOpenErrorText.value) {
    linkOpenErrorText.value = "";
    return;
  }
  emit("clearChatError");
}
const conversationInteractionBusy = computed(() =>
  props.conversationBusy || isOrganizingContextBusy.value || chatStorageRepairing.value,
);
const activeConversationIsSystemNotification = computed(() =>
  !!props.systemNotificationMode || !!activeConversationSummary.value?.isSystemNotificationConversation,
);
const activeConversationIsRemoteContact = computed(() =>
  activeConversationSummary.value?.kind === 'remote_im_contact',
);
const { qqLocalGuild, qqRemoteOnly, qqHistoryContactId, qqHistoryAnchor, qqHistoryOpen, qqSendBlocked } =
  useQqMessageTracks(activeConversationSummary);

// ==================== 会话草稿：历史区人格选择卡 ====================

// 草稿判定：overview 标记为草稿即显示选择卡。
// 转正由后端写回存储 is_draft=false 并推送 overview 水位线，前端收到后自动消失。
// 但「用户按下回车发出消息」的那一刻前端就要立刻转正，不等后端水位线：
// 本地记录已发送消息的会话 id，该会话即使 overview 仍标记 isDraft=true 也不再显示选择卡。
const locallyPromotedConversationId = ref("");
const activeConversationIsDraft = computed(() => {
  const conversationId = String(props.activeConversationId || "").trim();
  const locallyPromoted =
    !!locallyPromotedConversationId.value &&
    locallyPromotedConversationId.value === conversationId;
  return !!activeConversationSummary.value?.isDraft && !locallyPromoted;
});
const draftSelectedAgentId = ref("");

// 草稿卡自定义标题：默认显示会话原标题（可能为空），用户修改后写入草稿字段
const draftConversationTitle = computed(() =>
  String(activeConversationSummary.value?.title || "").trim(),
);

// 手机端顶栏标题：与侧栏/归档页共用同一取法；草稿优先显示用户填的标题或「新对话」
const mobileHeaderTitle = computed(() => {
  const summary = activeConversationSummary.value;
  if (!summary || activeConversationIsDraft.value) {
    return draftConversationTitle.value || t("chat.newConversation");
  }
  return resolveConversationDisplayTitle(summary, {
    locale: locale.value,
    untitledLabel: t("chat.untitledConversation"),
    draftLabel: t("chat.draftRecipientDefaultTitle"),
    systemNotificationLabel: t("chat.systemPersona"),
  });
});

const DRAFT_RECENT_RECIPIENT_LIMIT = 6;

const draftRecentRecipientOptions = computed<AgentPersonaOption[]>(() => {
  const allOptions = Array.isArray(props.createConversationAgentOptions)
    ? props.createConversationAgentOptions
    : [];
  const activeConversationId = String(props.activeConversationId || "").trim();
  const items = [...(props.unarchivedConversationItems || [])].sort((a, b) => {
    const timeOf = (item: ChatConversationOverviewItem) =>
      String(item.lastMessageAt || item.updatedAt || "").trim();
    return timeOf(b).localeCompare(timeOf(a));
  });
  const seen = new Set<string>();
  const recents: AgentPersonaOption[] = [];
  for (const item of items) {
    const agentId = String(item.agentId || "").trim();
    if (!agentId) continue;
    if (String(item.conversationId || "").trim() === activeConversationId) continue;
    // 按人格去重：每个目标人格各占一个行星卡片
    if (seen.has(agentId)) continue;
    seen.add(agentId);
    const option = allOptions.find((candidate) =>
      String(candidate.agentId || "").trim() === agentId
      && !candidate.unavailable
      && !candidate.personaMissing
    );
    if (!option) continue;
    recents.push(option);
    if (recents.length >= DRAFT_RECENT_RECIPIENT_LIMIT) break;
  }
  return recents;
});

watch(
  [activeConversationIsDraft, () => props.activeConversationId],
  ([isDraft]) => {
    if (!isDraft) return;
    draftSelectedAgentId.value = String(activeConversationSummary.value?.agentId || "").trim();
  },
  { immediate: true },
);

function handleDraftPersonaChange(payload: { agentId: string }) {
  draftSelectedAgentId.value = payload.agentId;
  emit("updateDraftConversation", {
    conversationId: String(props.activeConversationId || "").trim(),
    agentId: payload.agentId,
  });
}

function handleDraftTitleChange(title: string) {
  emit("updateDraftConversation", {
    conversationId: String(props.activeConversationId || "").trim(),
    title: String(title || "").trim() || null,
  });
}
const remoteImContactDashboardContactId = computed(() =>
  activeConversationIsRemoteContact.value &&
  (activeConversationSummary.value?.remotePlatform !== "qq_official" || activeConversationSummary.value.remoteContactType === "group")
    ? String(activeConversationSummary.value?.remoteContactId || "").trim()
    : "",
);
const { snapshot: remoteImContactDashboardSnapshot } = useRemoteImContactDashboard({
  contactId: remoteImContactDashboardContactId,
  enabled: activeConversationIsRemoteContact,
});
const repairRecipientAgentId = ref("");
const repairRecipientOptions = computed(() =>
  (Array.isArray(props.createConversationAgentOptions) ? props.createConversationAgentOptions : [])
    .filter((option) =>
      !option.unavailable
      && !!String(option.agentId || "").trim()
    ),
);

function findRecipientOption(agentId: string): AgentPersonaOption | null {
  const normalizedAgentId = String(agentId || "").trim();
  if (!normalizedAgentId) return null;
  return repairRecipientOptions.value.find((option) =>
    String(option.agentId || "").trim() === normalizedAgentId
    && !option.personaMissing
  ) || null;
}

const activeConversationRecipientMissing = computed(() => {
  if (!props.recipientOptionsReady) return false;
  if (activeConversationIsSystemNotification.value || activeConversationIsRemoteContact.value) return false;
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId) return false;
  const summary = activeConversationSummary.value;
  if (!summary) return false;
  const agentId = String(summary.agentId || "").trim();
  return !findRecipientOption(agentId);
});
const repairRecipientSelectedOption = computed(() =>
  findRecipientOption(repairRecipientAgentId.value),
);

function defaultRepairRecipientOption(): AgentPersonaOption | null {
  const defaultAgentId = String(props.defaultCreateConversationAgentId || "").trim();
  const hasValidPersona = (option: AgentPersonaOption) => !option.personaMissing;
  return repairRecipientOptions.value.find((option) =>
    hasValidPersona(option)
    && defaultAgentId && String(option.agentId || "").trim() === defaultAgentId
  ) || repairRecipientOptions.value.find(hasValidPersona)
    || repairRecipientOptions.value[0] || null;
}

watch(
  () => [
    activeConversationRecipientMissing.value,
    props.activeConversationId,
    props.defaultCreateConversationAgentId,
    repairRecipientOptions.value.map((option) => option.agentId).join("|"),
  ] as const,
  () => {
    if (!activeConversationRecipientMissing.value) return;
    if (repairRecipientSelectedOption.value) return;
    const option = defaultRepairRecipientOption();
    repairRecipientAgentId.value = String(option?.agentId || "").trim();
  },
  { immediate: true },
);

const toolReviewAgentOptions = computed(() =>
  // 用户主动发起代码审查不受 AI delegate 工具的“直接下级人格”限制。
  (Array.isArray(props.createConversationAgentOptions) ? props.createConversationAgentOptions : []),
);

const agentNameMap = computed<Record<string, string>>(() => {
  const map: Record<string, string> = {};
  for (const option of props.createConversationAgentOptions || []) {
    const agentId = String(option.agentId || "").trim();
    if (!agentId || map[agentId]) continue;
    map[agentId] = String(option.agentName || option.name || agentId).trim() || agentId;
  }
  return map;
});

const agentNameMapSignature = computed(() =>
  Object.entries(agentNameMap.value)
    .map(([id, name]) => `${id}:${name}`)
    .sort()
    .join("|"),
);

const chatFileReaderSessionKey = computed(() => {
  const conversationId = String(props.activeConversationId || "").trim();
  return conversationId ? `easy_call.chat_file_reader_session.${conversationId}.v1` : "";
});

const legacyChatFileReaderSessionKey = computed(() => {
  const conversationId = String(props.activeConversationId || "").trim();
  return conversationId ? `easy-call.chat.file-reader-session.${conversationId}` : "";
});

// 文件阅读器项目根：优先取会话概览里的 workspaceRootPath（与 sessionKey 同步到达），
// 避免 currentWorkspaceRootPath（workspace.list 异步）滞后导致的 Home 闪现；
// 但在草稿态下优先采用当前选中的工作区，保证用户切换工作区时即时生效。
const effectiveFileReaderRootPath = computed(() => {
  if (activeConversationIsDraft.value && props.currentWorkspaceRootPath) {
    return String(props.currentWorkspaceRootPath || "").trim();
  }
  const conversationId = String(props.activeConversationId || "").trim();
  if (conversationId) {
    const listA = (props.unarchivedConversationItems || []) as Array<Record<string, unknown>>;
    const listB = (props.conversationItems || []) as Array<Record<string, unknown>>;
    const hit = listA.find((item) => String(item.conversationId || "").trim() === conversationId)
      || listB.find((item) => String(item.conversationId || "").trim() === conversationId);
    const workspacePath = String((hit as Record<string, unknown>)?.workspaceRootPath || "").trim();
    if (workspacePath) return workspacePath;
  }
  return String(props.currentWorkspaceRootPath || "").trim();
});

/**
 * 当前会话在用的真实工作区根：工作树模式且工作树已就绪时使用工作树目录，
 * 否则沿用主工作区路径。用于在 Git 面板工作树列表标出「本会话」、以及对齐阅读器初始根。
 */
const effectiveSessionRootPath = computed(() => {
  const isWorktree = props.currentWorkspaceWorkMode === "worktree";
  const worktreePath = String(props.currentWorkspaceWorktreePath || "").trim();
  const worktreeExists = Boolean(props.currentWorkspaceWorktreeExists);
  if (isWorktree && worktreeExists && worktreePath) {
    return worktreePath;
  }
  return effectiveFileReaderRootPath.value;
});

// ==================== messages / audio ====================

const showSideConversationList = computed(() => !!props.sideConversationListVisible);
const showConversationActions = computed(() => !props.hideConversationControlPanel);
const showOpenInBrowserButton = computed(() => props.showOpenInBrowserButton ?? true);

function canRegenerateBlock(block: ChatMessageBlock, blockIndex: number): boolean {
  if (block.role !== "assistant" || block.isExtraTextBlock) return false;
  for (let idx = props.messageBlocks.length - 1; idx >= 0; idx -= 1) {
    const candidate = props.messageBlocks[idx];
    if (candidate.role !== "assistant" || candidate.isExtraTextBlock) continue;
    return idx === blockIndex;
  }
  return false;
}

function canConfirmPlan(block: ChatMessageBlock): boolean {
  if (block.role !== "assistant" || block.isExtraTextBlock) return false;
  if (block.planCard?.action !== "present") return false;
  const targetId = String(block.sourceMessageId || block.id || "").trim();
  if (targetId !== latestPendingPlanMessageId.value) return false;
  const blockIndex = props.messageBlocks.findIndex((item) => String(item.id || "").trim() === String(block.id || "").trim());
  if (blockIndex < 0) return false;
  return !props.messageBlocks.slice(blockIndex + 1).some((item) => !item.isExtraTextBlock && item.role === "user");
}

function openSelectionMenu(options: { allowWhenBusy?: boolean } = {}) {
  // 多选入口忙碌时禁用；分支/转发/分享属于子代理或纯读取操作，
  // 不影响主轮次，忙碌时允许进入选择模式（allowWhenBusy）。
  if (!options.allowWhenBusy && (props.chatting || props.frozen || conversationInteractionBusy.value)) return;
  clearNativeTextSelection();
  messageSelectionModeEnabled.value = true;
  selectedMessageRenderIds.value = [];
  void nextTick(() => composerPanelRef.value?.focusInput?.({ preventScroll: true }));
}
const openBranchSelectionMenu = () => openSelectionMenu({ allowWhenBusy: true });
const openDelegateSelectionMenu = () => {
  clearNativeTextSelection();
  codeReviewErrorText.value = "";
  launchPanel.value = readLaunchPanel();
  codeReviewDialogOpen.value = true;
};
const openForwardSelectionMenu = () => openSelectionMenu({ allowWhenBusy: true });
const openShareSelectionMenu = () => openSelectionMenu({ allowWhenBusy: true });

/** 从当前会话创建分支：后端纯复制会话快照，无需选择消息，忙碌中照常执行 */
function openBranchFromCurrentMessage() {
  emit("branchConversationFromCurrent");
}

function openTimerCreateDialog() {
  timerDialogMode.value = "create";
  timerDialogTimer.value = null;
  timerDialogOpen.value = true;
}

function closeTimerDialog() {
  timerDialogOpen.value = false;
}

function handleTimerSaved() {
  timerDialogOpen.value = false;
  timerDialogTimer.value = null;
  void refreshRunningTimerCount();
  emit("timerSaved");
}

/** 编辑弹窗里只拨了启用开关：刷新这一条，弹窗继续开着让人接着改 */
function handleTimerEnabledChange(updated: TimerEntry) {
  timerDialogTimer.value = updated;
  void refreshRunningTimerCount();
  emit("timerSaved");
}

function openConversationSummary(block: ChatMessageBlock, event?: MouseEvent) {
  event?.stopPropagation();
  const text = String(block?.text || "").trim();
  if (!text) return;
  const messageId = String(block.sourceMessageId || block.rawMessage?.id || block.id || "").trim();
  conversationSummaryCard.value = { visible: true, text, messageId };
}

function openCompactionSummaryContextMenu(block: ChatMessageBlock, event: MouseEvent) {
  event.preventDefault();
  event.stopPropagation();
  if (qqRemoteOnly.value) return;
  const x = Math.max(8, Math.min(event.clientX, window.innerWidth - 184));
  const y = Math.max(8, Math.min(event.clientY, window.innerHeight - 48));
  compactionSummaryContextMenu.value = { x, y, block };
}

function recallCompactionSummaryFromContextMenu() {
  const block = compactionSummaryContextMenu.value?.block;
  compactionSummaryContextMenu.value = null;
  if (!block) return;
  const turnId = String(block.sourceMessageId || block.id || "").trim();
  if (!turnId) return;
  emit("recallTurn", { turnId });
}

function closeCompactionSummaryContextMenu() {
  compactionSummaryContextMenu.value = null;
}

function handleCompactionSummaryContextMenuKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") closeCompactionSummaryContextMenu();
}

function closeConversationSummaryCard() {
  conversationSummaryCard.value = { visible: false, text: "", messageId: "" };
}

function openAutoPushCard() {
  const currentTargetId = String(activeConversationSummary.value?.autoPushRemoteContactId || "").trim();
  autoPushEnabled.value = !!currentTargetId;
  autoPushSelectedContactId.value = currentTargetId;
  autoPushCardOpen.value = true;
}

function closeAutoPushCard() {
  autoPushCardOpen.value = false;
  autoPushSaving.value = false;
}

async function saveAutoPushCard() {
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId || autoPushSaving.value) return;
  autoPushSaving.value = true;
  try {
    await invokeTauri("conversation.autoPush", {
      input: {
        conversationId,
        remoteContactId: autoPushEnabled.value
          ? String(autoPushSelectedContactId.value || "").trim() || null
          : null,
      },
    });
    autoPushCardOpen.value = false;
  } finally {
    autoPushSaving.value = false;
  }
}

// ==================== ide context ====================

const {
  visibleIdeContextGroups, attachedIdeContextReferences,
  attachReference: handleAttachIdeContextReference,
  removeReference: handleRemoveIdeContextReference,
  clearAttachedReferences: clearAttachedIdeContextReferences,
} = useIdeContext({
  activeConversationId: toRef(props, "activeConversationId"),
  workspaces: toRef(props, "workspaces"),
  currentWorkspaceRootPath: toRef(props, "currentWorkspaceRootPath"),
  currentWorkspaceName: toRef(props, "currentWorkspaceName"),
  enabled: computed(() => true),
});

const fileReaderVisibleContextReference = ref<IdeContextReferenceItem | null>(null);
const fileReaderSelectionContextReference = ref<IdeContextReferenceItem | null>(null);
const fileReaderContextReferences = computed<IdeContextReferenceItem[]>(() => {
  const visible = fileReaderVisibleContextReference.value;
  const selection = fileReaderSelectionContextReference.value;
  if (!visible && !selection) return [];
  if (!visible) return selection ? [selection] : [];
  if (!selection) return [visible];
  const visibleFilePath = String(visible.filePath || "").trim();
  const selectionFilePath = String(selection.filePath || "").trim();
  return visibleFilePath && visibleFilePath === selectionFilePath ? [selection] : [visible];
});
const {
  sideFileTagsEnabled,
  ideBridgeFileTagsEnabled,
} = useChatComposerAppearance();
const { assistantBubbleBackgroundEnabled } = useChatMessageAppearance();
const mergedVisibleIdeContextGroups = computed<IdeContextWorkspaceGroup[]>(() => {
  const propGroups = Array.isArray(props.ideContextGroups) ? props.ideContextGroups : [];
  const baseGroups = propGroups.length > 0 ? propGroups : visibleIdeContextGroups.value;
  return visibleChatComposerContextGroups({
    sideReferences: fileReaderContextReferences.value,
    sideWorkspacePath: props.currentWorkspaceRootPath,
    sideWorkspaceName: String(props.currentWorkspaceName || "").trim() || t("chat.allowedWorkspaceButton"),
    ideBridgeGroups: baseGroups,
    sideFileTagsEnabled: sideFileTagsEnabled.value,
    ideBridgeFileTagsEnabled: ideBridgeFileTagsEnabled.value,
  });
});

function handleCaptureFileReaderContextReference(reference: IdeContextReferenceItem) {
  const source = String(reference.source || "").trim();
  if (source === "visible_range") {
    fileReaderVisibleContextReference.value = { ...reference };
  } else {
    fileReaderSelectionContextReference.value = { ...reference };
  }
}

function handleAddFileReaderContextReference(reference: IdeContextReferenceItem) {
  handleAttachIdeContextReference(reference);
  fileReaderSelectionContextReference.value = null;
  void nextTick(() => composerPanelRef.value?.focusInput?.({ preventScroll: true }));
}

function handleClearFileReaderSelectionContextReference() {
  fileReaderSelectionContextReference.value = null;
}

function clearFileReaderContextReferences(paths?: string[]) {
  const candidates = clearFileReaderContextCandidates({
    visible: fileReaderVisibleContextReference.value,
    selection: fileReaderSelectionContextReference.value,
  }, paths);
  fileReaderVisibleContextReference.value = candidates.visible;
  fileReaderSelectionContextReference.value = candidates.selection;
}

watch(() => props.activeConversationId, () => {
  fileReaderVisibleContextReference.value = null;
  fileReaderSelectionContextReference.value = null;
});

// ==================== selection state shared between virtual list & selection mode ====================

const messageSelectionModeEnabled = ref(false);
const selectedMessageRenderIds = ref<string[]>([]);
const selectedMessageRenderIdSet = computed(() => new Set(selectedMessageRenderIds.value));
const expandedSystemNoticeIds = ref<Set<string>>(new Set());

function toggleSystemNotice(noticeId: string) {
  const key = String(noticeId || "").trim();
  if (!key) return;
  const next = new Set(expandedSystemNoticeIds.value);
  if (next.has(key)) next.delete(key);
  else next.add(key);
  expandedSystemNoticeIds.value = next;
}

watch(() => props.activeConversationId, () => {
  expandedSystemNoticeIds.value = new Set();
});

// ==================== virtual list ====================

const { chatRenderItems, messageMemoKey } = useChatVirtualList({
  messageBlocks: toRef(props, "messageBlocks"), markdownIsDark, playingAudioId,
  userAlias: toRef(props, "userAlias"), userAvatarUrl: toRef(props, "userAvatarUrl"),
  personaNameMap: toRef(props, "personaNameMap"), personaAvatarUrlMap: toRef(props, "personaAvatarUrlMap"),
  chatting: toRef(props, "chatting"), conversationBusy: conversationInteractionBusy,
  frozen: toRef(props, "frozen"), messageSelectionModeEnabled,
  selectedMessageRenderIdSet,
  systemNotificationMode: activeConversationIsSystemNotification,
  canRegenerateBlock, canConfirmPlan,
});

const virtualRenderItems = computed<ChatRenderItem[]>(() => [...chatRenderItems.value]);
const olderHistoryCorrectionAllowed = ref(false);

// ==================== 回合容器架构 (Path B 实验) ====================
export type TurnContainer = {
  id: string;
  items: ChatRenderItem[];
  isLatest: boolean;
};

const turnContainers = computed<TurnContainer[]>(() => {
  const list = chatRenderItems.value;
  if (list.length === 0) return [];
  const turns: TurnContainer[] = [];
  let currentTurn: TurnContainer = {
    id: "turn-intro",
    items: [],
    isLatest: false,
  };

  for (const item of list) {
    const isUserMessage = item.kind === "message" && item.block && isUserBlock(item.block);
    if (isUserMessage) {
      if (currentTurn.items.length > 0) {
        turns.push(currentTurn);
      }
      const turnId = item.block?.sourceMessageId || item.block?.id || item.renderId || `turn-${turns.length}`;
      currentTurn = {
        id: `turn-${turnId}`,
        items: [item],
        isLatest: false,
      };
    } else {
      currentTurn.items.push(item);
    }
  }
  if (currentTurn.items.length > 0) {
    currentTurn.isLatest = true;
    turns.push(currentTurn);
  }
  return turns;
});

// virtua 最简：shift 在顶部 prepend 时保持视口锚定，无需隐藏预量 staged 容器
const virtuaRef = ref<InstanceType<typeof Virtualizer> | null>(null);
const virtuaShift = computed(() => {
  if (turnContainers.value.length === 0) return false;
  return !!props.loadingOlderHistory || olderHistoryCorrectionAllowed.value;
});
// 初始测高覆盖层已删除：virtua 内部用 ResizeObserver 实时测量，首帧不再出现
// 估计高度导致的行重叠，这层遮挡没有可挡的对象（停用于 9d3429a35 迁移 virtua 时）。

// Virtualizer 只在 scrollContainer 就绪与会话切换时换实例：外层滚动容器与 chatContentRoot
// 保持常驻（历史区不再重建），避免离场阶段高度塌陷把 scrollTop 夹到 0；同时清掉 virtua 的
// 索引型测量缓存，防止新会话尾部继承旧会话的实测高度。
const virtuaKey = computed(() =>
  `${scrollContainer.value ? "virtua-ready" : "virtua-pending"}-${String(props.activeConversationId || "conversation-empty").trim()}`,
);

// ==================== block tracking ====================

const { isOwnMessage, latestOwnMessageId, latestOwnElasticItemId } =
  useChatBlockTracking(toRef(props, "messageBlocks"), chatRenderItems);
let lastTrackedElasticItemId = "";

// ==================== selection mode ====================

const {
  selectedMessageBlocks, enterMessageSelectionMode, toggleMessageSelected,
  exitMessageSelectionMode: resetMessageSelectionMode, copySelectedMessages, emitSelectionAction,
} = useChatSelection({
  chatRenderItems: computed(() => chatRenderItems.value.flatMap((item) => {
    if (item.kind === "message") return [{ renderId: item.renderId, block: item.block }];
    return [];
  })),
  messageSelectionModeEnabled,
  selectedMessageRenderIds,
  personaNameMap: props.personaNameMap, userAlias: props.userAlias,
  conversationId: toRef(props, "activeConversationId"),
  t,
  onEmit: {
    selectionActionCopy: (payload) => {
      handleSelectionCopyDone(payload.count);
      emit("selectionActionCopy", payload);
    },
    selectionActionCopyError: (payload) => {
      handleSelectionCopyFailed();
      emit("selectionActionCopyError", payload);
    },
    selectionActionBranch: (payload) => emit("selectionActionBranch", payload),
    selectionActionForward: (payload) => emit("selectionActionForward", payload),
    selectionActionShare: (payload) => emit("selectionActionShare", payload),
  },
});

function handleEnterMessageSelectionMode(selectionKey: string) {
  enterMessageSelectionMode(selectionKey);
}

function handleExitMessageSelectionMode() {
  resetMessageSelectionMode();
}

// 具名转发函数：避免模板内联箭头函数在流式 delta 重渲染时触发 ChatComposerPanel 跟随重渲染
function handleToggleQuestionExpanded() { questionExpanded.value = !questionExpanded.value; }
function forwardUpdateChatInput(value: string) { emit("update:chatInput", value); }
function forwardAddMention(value: ChatMentionTarget) { emit("addMention", value); }
function forwardRemoveMention(value: string | { agentId: string }) { emit("removeMention", value); }
function forwardRemoveClipboardImage(index: number) { emit("removeClipboardImage", index); }
function forwardRemoveQueuedAttachmentNotice(index: number) { emit("removeQueuedAttachmentNotice", index); }
function forwardPickAttachments(kind?: "image" | "file") { emit("pickAttachments", kind); }
/**
 * 附件区里浏览器自动附加的来源键清单，只下传纯键数组给浏览器面板做双向同步，
 * 不把整个附件对象漏下去。普通文件通知分支同样带键（无视觉模型时裁片落那边），一并算入。
 */
const browserAttachedSourceKeys = computed<string[]>(() => [
  ...(Array.isArray(props.clipboardImages) ? props.clipboardImages : [])
    .map((item) => String(item?.browserSourceKey || "").trim())
    .filter(Boolean),
  ...(Array.isArray(props.queuedAttachmentNotices) ? props.queuedAttachmentNotices : [])
    .map((item) => String(item?.browserSourceKey || "").trim())
    .filter(Boolean),
]);

/** 右面板合成的标注图走同一个附件队列，只是图片由面板自己画好，不经过文件选择器。 */
function handleBrowserPreviewInsert(file: File, browserSourceKey?: string) { emit("queueImageAttachment", file, browserSourceKey); }

/** 面板侧删标注（反选/撤销/清空）时按来源键同步删附件。 */
function handleBrowserPreviewRemoveAttachment(sourceKey: string) { emit("removeClipboardImageBySourceKey", sourceKey); }
function forwardUpdatePreferredApiConfigId(value: string) { emit("update:conversationPreferredApiConfigId", value); }
function forwardUpdateWorkspaceAccess(value: "approval" | "full_access") { emit("updateWorkspaceAccess", value); }
function forwardUpdatePlanModeEnabled(value: boolean) { emit("update:planModeEnabled", value); }
function forwardUpdateWheelchairModeEnabled(value: boolean) { emit("update:wheelchairModeEnabled", value); }
function forwardDismissWheelchairSuggestion() { emit("dismissWheelchairSuggestion"); }
function forwardStopChat() { emit("stopChat"); }
function forwardOpenGoalTask() { emit("openGoalTask"); }
function forwardStartGoalTask(objective: string) { emit("startGoalTask", objective); }
function forwardStopGoalTask() { emit("stopGoalTask"); }
function handleSelectionActionBranch() { emitSelectionAction("branch"); }
function handleSelectionActionForward(target: ConversationForwardTarget) { emitSelectionAction("forward", target); }
function handleSelectionActionShare(target: ConversationForwardTarget) { emitSelectionAction("share", target); }
function forwardTrimConversation() { emit("trimConversation"); }
function forwardOpenConversationList() { emit("openConversationList"); }
function forwardOpenSettings() { emit("openSettings"); }
function forwardCreateConversation(payload: { agentId: string; title?: string }) { emit("createConversation", payload); }

defineExpose({
  exitMessageSelectionMode: handleExitMessageSelectionMode,
  finishLaunchDelegate,
  showTransientNotice,
  openFileInReader,
  openDirectoryInReader,
  /** 文件阅读器当前激活的文件；右面板历史把它当作文件标签的标识。 */
  activePath: computed(() => String(chatReaderPanelRef.value?.activePath || "")),
});

const {
  scrollContainer, composerContainer, toolbarContainer, chatLayoutRoot,
  composerReservedHeight,
  atConversationBottom, userScrollingDown, userScrollingUp,
  followBottom, startFollowBottom, stopFollowBottom,
  sessionControlPanelVisible, onScroll,
  noteWheelScrollIntent, noteTouchScrollIntent, noteKeyboardScrollIntent, beginPointerScrollIntent,
  setFollowAnimating, prepareBottomAlignmentLayout,
} = useChatScrollLayout({
  activeConversationId: toRef(props, "activeConversationId"),
  chatting: toRef(props, "chatting"), busy: conversationInteractionBusy,
  frozen: toRef(props, "frozen"),
  timelineItemCount: computed(() => virtualRenderItems.value.length),
  onReachedBottom: () => emit("reachedBottom"),
  focusComposerInput: (options) => composerPanelRef.value?.focusInput(options),
});

// Virtualizer 前面还有 chatContentRoot 的上留白（py-3 = 12px），virtua 不传 startMargin 就把
// 这段当作 0，所有 scrollToIndex 落点与 findItemIndex 都会少算这段距离。距离必须实测：
// 前置留白/卡片一旦变化，写死的常量就会变成新的误差源。
const chatHistoryAnchor = ref<HTMLElement | null>(null);

const scrollContainerHeight = ref(0);
function updateScrollContainerHeight() {
  const el = scrollContainer.value;
  if (!el) return;
  if (scrollContainerHeight.value !== el.clientHeight) {
    scrollContainerHeight.value = el.clientHeight;
  }
}
/** 最新一轮回合容器撑开的视口占比。留一截余量，不顶满整个可视高。 */
const TURN_VIEWPORT_HEIGHT_RATIO = 0.92;

/**
 * 滚动区底部固定留白，用来避让悬浮操作区。
 * 贴底时压在下沿的是工作条（btn-md 32px）与时间线/回到底部竖列，操作区底边距视口底还有 8px，
 * 合计约 40px；再留 8px 余量，让最后一条消息与按钮之间不是零距离。
 */
const CHAT_SCROLL_BOTTOM_RESERVE_PX = 48;

const turnViewportMinHeight = computed(() => {
  // 净可视高度 = clientHeight - 内容区上下留白（py-3: 12px + 12px = 24px）- 覆盖在底部的输入区高度
  // 这段留白挂在 chatContentRoot 上而不是滚动容器上，是为了让 sticky top:0 能真正贴顶。
  const netViewportHeight = Math.max(0, scrollContainerHeight.value - (mobileView ? 92 : 24) - composerReservedHeight.value);
  // 再减掉滚动区底部的固定留白：那段空间要让给悬浮操作区，不能算进容器最小高度
  return Math.max(0, Math.round(netViewportHeight * TURN_VIEWPORT_HEIGHT_RATIO) - CHAT_SCROLL_BOTTOM_RESERVE_PX);
});

watch(scrollContainer, (el) => {
  if (el) updateScrollContainerHeight();
});
onMounted(() => {
  updateScrollContainerHeight();
  window.addEventListener("resize", updateScrollContainerHeight);
});
onBeforeUnmount(() => {
  window.removeEventListener("resize", updateScrollContainerHeight);
});

// ==================== 会话切换渐入 ====================

// 老写法（story 的 page-switch）之所以舒服，是因为它切会话时消息常驻内存、同步可读，元素一插入
// 就有内容，180ms 淡入全程都有东西可看。我们这边数据也在手边，但首屏要经过虚拟列表测量才真正
// 画出来。所以不追求「等画稳再淡入」——那会先空一拍；改成切过去两帧后就开始渐显，
// 内容在这段渐显里自己画出来，画面始终连续。
const conversationRevealPhase = ref<1 | 2>(1);
const conversationRevealHidden = ref(true);
let conversationRevealFrame = 0;

function playConversationReveal() {
  if (conversationRevealFrame) {
    cancelAnimationFrame(conversationRevealFrame);
    conversationRevealFrame = 0;
  }
  // 两个内容相同的动画名轮换：class 真变了，浏览器才肯重播同一段 animation。
  conversationRevealPhase.value = conversationRevealPhase.value === 1 ? 2 : 1;
  conversationRevealHidden.value = false;
}

function holdConversationReveal() {
  // 先把消息区压回透明：切过去那一帧虚拟列表还停在顶部，直接露出来就是「先看到顶部再跳下去」。
  conversationRevealHidden.value = true;
  if (conversationRevealFrame) cancelAnimationFrame(conversationRevealFrame);
  // 两帧后开始渐显，够落位把视口挪到底，又不至于空出一段能感知的等待。
  conversationRevealFrame = requestAnimationFrame(() => {
    conversationRevealFrame = requestAnimationFrame(() => {
      conversationRevealFrame = 0;
      playConversationReveal();
    });
  });
}

watch(
  () => String(props.activeConversationId || "").trim(),
  () => {
    holdConversationReveal();
  },
);

// 侧面板是按会话 id 整棵重建的，新实例挂载时 activeConversationId 已经是新值，上面的 watch
// 不会触发；这里补一次，让它同样先压透明再渐显。
onMounted(() => {
  if (conversationRevealHidden.value) holdConversationReveal();
});

onBeforeUnmount(() => {
  if (conversationRevealFrame) cancelAnimationFrame(conversationRevealFrame);
});

// ==================== virtual scroll (virtua) ====================

// 远近分界：与当前首项索引差超过10项算远（约3屏），走瞬移保性能；以内走平滑
const VIRTUAL_SMOOTH_DISTANCE = 10;

function currentFirstVisibleVirtualIndex(): number {
  const el = scrollContainer.value;
  const top = el ? el.scrollTop : 0;
  const v = virtuaRef.value as unknown as { findItemIndex?: (offset: number) => number } | null;
  if (v && typeof v.findItemIndex === "function") {
    try {
      const idx = v.findItemIndex(top);
      if (Number.isFinite(idx) && (idx as number) >= 0) return idx as number;
    } catch {}
  }
  return Math.max(0, Math.floor(top / 300));
}

function resolveVirtualSmooth(targetIndex: number, requested: ScrollBehavior | undefined): boolean {
  if (requested !== "smooth") return false;
  return Math.abs(targetIndex - currentFirstVisibleVirtualIndex()) <= VIRTUAL_SMOOTH_DISTANCE;
}

// virtua 的 shift 在顶部插入时自动保持视口位置，无需手工锚定与隐藏预量
function scrollVirtualizerToIndex(
  index: number,
  options?: { align?: "auto" | "start" | "center" | "end"; behavior?: ScrollBehavior },
) {
  // 跳转会把视口挪离底部，先锁定跟随；时间线跳转与跳转到用户消息共用这一出口
  stopFollowBottom();
  let targetTurnIndex = index;
  if (index >= 0 && index < virtualRenderItems.value.length) {
    const targetItem = virtualRenderItems.value[index];
    const found = turnContainers.value.findIndex((t) => t.items.some((it) => it.id === targetItem.id));
    if (found >= 0) targetTurnIndex = found;
  }
  const len = turnContainers.value.length;
  const clampedTarget = len > 0 ? Math.max(0, Math.min(targetTurnIndex, len - 1)) : targetTurnIndex;
  const smooth = resolveVirtualSmooth(clampedTarget, options?.behavior);
  if (virtuaRef.value) {
    try {
      // virtua 不认 behavior，只认 smooth 布尔，这里做翻译，否则平滑永远不生效
      virtuaRef.value.scrollToIndex(clampedTarget, { align: options?.align, smooth } as any);
      return;
    } catch {}
  }
  // 兜底：直接按索引估算偏移（每项约 320px）滚动外层容器，保证跳转可用
  const el = scrollContainer.value;
  if (!el) return;
  const approxOffset = clampedTarget * 320;
  el.scrollTo({ top: approxOffset, behavior: smooth ? "smooth" : "auto" });
}

let ownTopAlignGen = 0;
const ownTopAlignPinnedTop = ref<number | null>(null);
// elastic 对齐只管同会话内的新用户消息：会话刚切时只记基线，对齐交给编排层的 own_top，避免两路抢。
let lastElasticAlignConversationId = "";
// 「切会话后的第一次对齐」标记：切换会话时置位，被对齐消费一次即清。
// 只有这一次走瞬间落位，其余（发送新消息等）走平滑。
let pendingSwitchAlign = true;

function consumeConversationSwitchAlign(): boolean {
  if (!pendingSwitchAlign) return false;
  pendingSwitchAlign = false;
  return true;
}

watch(latestOwnElasticItemId, (next, prev) => {
  const cid = String(props.activeConversationId || "").trim();
  if (lastElasticAlignConversationId !== cid) {
    lastElasticAlignConversationId = cid;
    lastTrackedElasticItemId = String(next || "").trim();
    return;
  }
  const nextId = String(next || "").trim();
  const prevId = String(prev || "").trim();
  if (!nextId || !prevId || nextId === prevId) return;
  lastTrackedElasticItemId = nextId;
  alignLatestOwnMessageToTop();
});

watch(() => String(props.activeConversationId || "").trim(), () => {
  ownTopAlignGen += 1;
  ownTopAlignPinnedTop.value = null;
  lastTrackedElasticItemId = "";
  pendingSwitchAlign = true;
});

// 最新用户消息对齐到视口顶部（Path B 回合容器架构）：
// 容器自身通过 turnViewportMinHeight 在最新轮次撑开视口；换轮次时上一轮自动回归内容真实高，无需留白计算
// 切会话时 Virtualizer 按会话 id 重建，新实例内部还没有实测高度，scrollToIndex 会把偏移算成 0
// 而滚不上去；这里按目标回合在 DOM 里的真实位置定位，并用 rAF 重试吃掉测量前的抖动。
//
// 瞬间还是平滑：只有「切会话后的第一次对齐」走瞬间，其余（发送新消息等）走平滑。
// 切会话时新实例还没测高，真实位置要重试几帧才收敛，平滑动画与重试会互相踩——
// 动画期间 scrollTop 每帧都在变，重试判据（偏差 > 2px）恒为真，于是每帧重新 scrollTo，
// 动画永远走不完，只能表现成一抖一抖。所以切会话直接落位。
// 发送消息时位置是确定的，一次位移就够，不需要重试，交给浏览器原生平滑。
function alignLatestOwnMessageToTop() {
  stopFollowBottom();
  updateScrollContainerHeight();
  const gen = (ownTopAlignGen += 1);
  const smooth = !consumeConversationSwitchAlign();
  // 对齐落空时的兜底：宁可在底部看到最新消息，也不要停在顶部。
  // 侧面板（追问 / 队员）按会话 id 整棵重建，虚拟列表首帧可能还没渲染出目标回合，
  // 按节点定位会落空；主会话列表常驻，切换时 DOM 里已经有上一轮，几乎走不到这里。
  const fallbackToBottom = () => {
    if (gen !== ownTopAlignGen) return;
    resetVirtualizerAtConversationBottom("auto");
  };

  const attempt = (retries: number) => {
    if (gen !== ownTopAlignGen) return;
    const el = scrollContainer.value;
    if (!el) {
      if (retries > 0) requestAnimationFrame(() => attempt(retries - 1));
      else fallbackToBottom();
      return;
    }
    // 目标回合要每帧重读：数据与 DOM 都可能比这次调用更晚就绪，
    // 在函数入口算一次就固定住的话，晚到的那一轮永远对不上。
    const list = chatRenderItems.value;
    if (list.length === 0) {
      if (retries > 0) requestAnimationFrame(() => attempt(retries - 1));
      else fallbackToBottom();
      return;
    }

    const turns = turnContainers.value;
    const targetTurn = turns[turns.length - 1];
    const targetTurnId = String(targetTurn?.id || "");
    const firstItem = targetTurn?.items?.[0];
    const isUserTurn = !!(firstItem && firstItem.kind === "message" && firstItem.block && isUserBlock(firstItem.block));

    // 如果当前列表中没有用户消息（没有用户回合，或者唯一回合是 turn-intro）：
    // 绝不能把视口对齐到顶部（否则 scrollTop=0 会导致误判触顶并疯狂向上加载历史），直接落位到底部最新消息。
    if (!targetTurn || !isUserTurn || targetTurnId === "turn-intro") {
      fallbackToBottom();
      return;
    }

    const turnEl = (el.querySelector(`[data-turn-id="${targetTurnId}"]`) as HTMLElement | null);
    if (!turnEl) {
      if (retries > 0) requestAnimationFrame(() => attempt(retries - 1));
      else fallbackToBottom();
      return;
    }
    const desired = Math.max(
      0,
      Math.round(el.scrollTop + turnEl.getBoundingClientRect().top - el.getBoundingClientRect().top),
    );
    el.scrollTo({ top: desired, behavior: smooth ? "smooth" : "auto" });
    chatScrollbarRef.value?.updateThumb();
    // 平滑动画期间不做重试：位置一次就够，重试只会打断动画
    if (!smooth && retries > 0 && Math.abs(el.scrollTop - desired) > 2) {
      requestAnimationFrame(() => attempt(retries - 1));
    }
  };
  // 帧数按老写法给到 6：虚拟列表首帧常常还没渲染出目标回合，
  // 4 帧（约 66ms）在侧面板整棵重建时会落空。
  void nextTick(() => requestAnimationFrame(() => attempt(6)));
}
// virtua 的 cache 不是响应式的，只能主动读一次快照。
// 这两条判据来自老写法：列表还没测完高度时 scrollHeight 是估算值，
// 滚到底后测量结果回填会让高度变长，而 scrollTop 与 targetTop 会一起被钳到上限，
// 偏差判据看到的是 0 —— 只信它就会以为已经到底，提前收手停在中间。
function readVirtualCacheSizes(): number[] | null {
  const handle = virtuaRef.value as unknown as { cache?: unknown } | null;
  const snapshot = handle?.cache as unknown;
  if (Array.isArray(snapshot) && Array.isArray(snapshot[0])) {
    return snapshot[0] as number[];
  }
  return null;
}

function isMeasuredVirtualSize(size: number | undefined): boolean {
  return typeof size === "number" && Number.isFinite(size) && size > 0 && size !== -1;
}

/** 末尾几项还没测出真实高度：此时贴底结果不可信，要再等一帧。 */
function virtualTailUnmeasured(): boolean {
  if (!virtuaRef.value) return false;
  const sizes = readVirtualCacheSizes();
  if (!sizes) return true;
  return sizes.slice(-4).some((size) => !isMeasuredVirtualSize(size));
}

function resetVirtualizerAtConversationBottom(behavior: "auto" | "smooth" = "auto") {
  const el = scrollContainer.value;
  if (el) {
    const attempt = (retries = 6) => {
      const targetTop = Math.max(0, el.scrollHeight - el.clientHeight);
      el.scrollTo({ top: targetTop, behavior });
      chatScrollbarRef.value?.updateThumb();
      if (retries > 0 && (virtualTailUnmeasured() || Math.abs(el.scrollTop - targetTop) > 2)) {
        requestAnimationFrame(() => attempt(retries - 1));
      }
    };
    void nextTick(() => requestAnimationFrame(() => attempt()));
    return;
  }
  const len = turnContainers.value.length;
  if (len <= 0 || !virtuaRef.value) return;
  try { virtuaRef.value.scrollToIndex(len - 1, { align: "end", smooth: resolveVirtualSmooth(len - 1, behavior) } as any); } catch {}
}
function scheduleVirtualMeasure() {
  // virtua 内部 ResizeObserver 自动测量，无需手动触发
}
function syncViewportMetrics() {
  void nextTick(() => chatScrollbarRef.value?.updateThumb());
}

// 会话时间线：每条完成态消息（用户与助理）各占一个节点，标注发言人与发言时间。
// 时间线按钮只在有足够节点时出现；点击弹出几乎盖满聊天区的面板，节点点击跳转到该条消息。
type TimelineEntry = {
  id: string;
  index: number;
  speaker: string;
  avatarUrl: string;
  time: string;
  text: string;
  // 己方（用户）为真：决定节点落在时间线哪一侧——用户固定右侧、助理固定左侧
  isOwn: boolean;
  // 压缩标记：时间线按此把节点切成「一段」，一段对应服务端一个物理块文件
  isCompaction: boolean;
};

// 每句只留 150 字：前 30% + 后 70%
const TIMELINE_TEXT_LIMIT = 150;
const TIMELINE_TEXT_HEAD_RATIO = 0.3;

function cleanTimelineText(raw: string): string {
  return String(raw || "")
    .replace(/\s*\[toolcall:[^\]\n]+\]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

/** 当前会话的记录：人格 id 与外部执行绑定。
 *  来源是会话列表投影；列表里没有（追问/队员面板）就回退会话摘要与宿主传入的 activeAgentId。
 *  不在这里遍历 `childConversations`：那份投影是逐字段重建的，不含该字段，
 *  子会话的会话级信息由宿主从快照走 `externalSession` 传下来，两条路各管一段。 */
const currentSessionSummaryItem = computed<{
  agentId: string;
  externalBindingPresent: boolean;
  externalModel: string;
  externalThinkingLevel: string;
}>(() => {
  const convId = String(props.activeConversationId || "").trim();
  const items = props.conversationItems || props.unarchivedConversationItems || [];
  const direct = items.find((item) => String(item.conversationId || "").trim() === convId);
  if (direct) {
    return {
      agentId: String(direct.agentId || "").trim(),
      externalBindingPresent: !!direct.externalBindingPresent,
      externalModel: String(direct.externalModel || "").trim(),
      externalThinkingLevel: String(direct.externalThinkingLevel || "").trim(),
    };
  }
  const fallback = activeConversationSummary.value;
  return {
    agentId: String(fallback?.agentId || "").trim(),
    externalBindingPresent: !!fallback?.externalBindingPresent,
    externalModel: String(fallback?.externalModel || "").trim(),
    externalThinkingLevel: String(fallback?.externalThinkingLevel || "").trim(),
  };
});

const currentSessionAgentId = computed(() =>
  String(currentSessionSummaryItem.value.agentId || props.activeAgentId || "").trim(),
);

/**
 * 当前会话是否由外部智能体执行。
 * 判据挂在人格上：该智能体带 `external` 就把执行交给外部智能体，模型与档位由它决定，
 * 输入区不该再出现 PAI 内部模型选择器。
 */
const currentSessionIsExternalAgent = computed(() =>
  isExternalAgentSession({
    agentId: currentSessionAgentId.value,
    externalAgentIds: props.externalAgentIds,
  }));

/** 当前会话绑定的外部智能体配置；不是外部会话就是 null。 */
const currentSessionExternalSpec = computed(() => {
  const agentId = currentSessionAgentId.value;
  if (!agentId) return null;
  return (props.externalAgentSpecs || {})[agentId] || null;
});

/** 模型清单来自配置里存的那份发现结果：空数组表示这个外部智能体没报过清单。 */
const currentSessionExternalModels = computed(() => currentSessionExternalSpec.value?.models || []);

/**
 * 当前会话实际生效的外部模型与档位。
 *
 * 口径与后端 `read_conversation_external_binding` 一致：会话上有绑定记录就以会话为准
 * （模型为空表示这条会话显式选了外部智能体默认），没有绑定记录才回落到人格上的默认值。
 * 只看人格配置会让「会话里换过模型」在界面上弹回旧值——后端已经在按会话跑，
 * 显示却还是人格那份，用户会以为没切成功。
 */
const externalSelectionOverride = ref<{
  conversationId: string;
  model: string | null;
  /** 只有本次真的改了档位才有值；只换模型时留空，档位沿用会话/人格那一级 */
  thinkingLevel?: string | null;
} | null>(null);

// 本地覆盖只在「刚切完还等列表刷新」这一小段有效：换会话、换执行人格都要丢掉，
// 否则它会压过新会话的真实状态，显示一条不属于当前会话的模型。
watch(
  () => `${props.activeConversationId}\u0000${currentSessionAgentId.value}`,
  () => {
    externalSelectionOverride.value = null;
  },
);

const currentSessionExternalModel = computed<string | null>(() =>
  resolveExternalModelDisplay({
    conversationId: String(props.activeConversationId || "").trim(),
    override: externalSelectionOverride.value,
    // 对象 prop 缺省是 undefined（不像 Boolean 会被转成 false），这里才敢用它区分
    // 「宿主没提供」与「宿主明确说没有」。
    sessionBindingPresent: props.externalSession === undefined
      ? undefined
      : !!props.externalSession?.bindingPresent,
    sessionModel: props.externalSession?.model,
    sessionThinkingLevel: props.externalSession?.thinkingLevel,
    summaryBindingPresent: currentSessionSummaryItem.value.externalBindingPresent,
    summaryModel: currentSessionSummaryItem.value.externalModel,
    summaryThinkingLevel: currentSessionSummaryItem.value.externalThinkingLevel,
    personaModel: currentSessionExternalSpec.value?.model,
    personaThinkingLevel: currentSessionExternalSpec.value?.thinkingLevel,
  }).model,
);

// 后端外部智能体命令已迁结构化错误：失败值形如 { kind, ... }，展示层按 kind 出文案。
const EXTERNAL_MODEL_ERROR_TEXT: Record<string, string> = {
  missingConversationId: "缺少会话标识。",
  notExternalAgent: "当前智能体不是外部智能体。",
  storage: "读写会话记录失败。",
};

function externalModelErrorMessage(error: unknown): string {
  if (error && typeof error === "object" && !(error instanceof Error)) {
    const kind = String((error as { kind?: unknown }).kind || "").trim();
    if (kind) return EXTERNAL_MODEL_ERROR_TEXT[kind] || kind;
  }
  return error instanceof Error ? error.message : String(error);
}

/**
 * 换模型：写在这条会话上，下一轮就按新模型跑。
 *
 * 不走「按人格 id 改模型」那条：那是智能体上的默认值，改它等于把这条会话的选择
 * 也一起改掉，别的会话跟着变。模型属于会话，这里只动这一条。
 */
async function commitExternalModel(value: string | null, thinkingLevel: string | null = null) {
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId) return;
  // 选择器只在用户显式选档位时回传值，其余情况是 null＝这一项不变。
  // 既不能用会话里现成的档位兜底（那会把旧档位当成本次选择写回去），
  // 也不能当成「清空档位」——输入区没有档位入口，换模型不该顺手把档位抹掉。
  const nextThinkingLevel = thinkingLevel;
  const updateThinkingLevel = thinkingLevel !== null;
  try {
    await setConversationExternalModel({
      conversationId,
      model: value,
      thinkingLevel: nextThinkingLevel,
      updateThinkingLevel,
    });
    // 立刻在本地记下这条会话的选择：会话概览项要等下一次列表刷新才带上新值，
    // 不覆盖的话选择器会弹回旧值，看着就像没生效。
    // 档位只在本次真改了才写进覆盖，否则会把会话原档位顶成空。
    externalSelectionOverride.value = {
      conversationId,
      model: value,
      thinkingLevel: updateThinkingLevel ? nextThinkingLevel : undefined,
    };
  } catch (error) {
    showTransientNotice(`切换模型失败：${externalModelErrorMessage(error)}`, "error");
  }
}

// 锚点与节点归属的判定收在 utils/timeline-anchors，主会话与追问面板共用同一套语义
const isSessionPersonaBlock = (block: ChatMessageBlock): boolean =>
  isSessionPersonaBlockShared(block, currentSessionAgentId.value);

function timelineSpeakerName(block: ChatMessageBlock): string {
  if (isUserBlock(block)) return String(props.userAlias || "").trim() || t("chat.speakerMe");
  const speakerId = String(block.speakerAgentId || "").trim();
  if (speakerId && props.personaNameMap?.[speakerId]) return props.personaNameMap[speakerId];
  return String(props.personaName || "").trim() || t("chat.speakerAssistant");
}

function timelineSpeakerAvatar(block: ChatMessageBlock): string {
  if (isUserBlock(block)) return String(props.userAvatarUrl || "").trim();
  const speakerId = String(block.speakerAgentId || "").trim();
  const personaAvatar = speakerId ? String(props.personaAvatarUrlMap?.[speakerId] || "").trim() : "";
  return personaAvatar || String(props.assistantAvatarUrl || "").trim();
}

function formatTimelineTime(value?: string): string {
  const raw = String(value || "").trim();
  if (!raw) return "";
  const date = new Date(raw);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", hour12: false });
}

// 蛇形时间线锚点：每条「当前会话人格之外的发言」一个点，附上紧随其后的人格回复尾段，供悬停预览卡显示。
// 章节标记列表：优先使用会话 metadata 中持久化的完整目录（包含尚未加载到内存的更早消息），
// 并合并当前流式消息里刚产生、尚未随概览项推回的章节标记。
const effectiveChapters = computed<import("../../../types/app").ConversationChapterMark[]>(() => {
  const convId = String(props.activeConversationId || "").trim();
  const listItems = props.conversationItems || props.unarchivedConversationItems || [];
  const direct = listItems.find((item) => String(item.conversationId || "").trim() === convId);
  const metadataChapters = Array.isArray(props.conversationChapters) && props.conversationChapters.length > 0
    ? props.conversationChapters
    : Array.isArray(direct?.chapters)
      ? direct.chapters
      : Array.isArray(activeConversationSummary.value?.chapters)
        ? activeConversationSummary.value.chapters
        : [];
  const blocks = (props.messageBlocks || []) as ChatMessageBlock[];
  return mergeAndSortChapterMarks(metadataChapters, blocks);
});

const hasChapterMarks = computed(() => effectiveChapters.value.length > 0);

const lastChapterBlockIndex = computed<number>(() => {
  const blocks = (props.messageBlocks || []) as ChatMessageBlock[];
  return findLastLoadedChapterBlockIndex(effectiveChapters.value, blocks);
});

type HybridSnakeJumpTarget =
  | { kind: "chapter"; chapter: import("../../../types/app").ConversationChapterMark }
  | { kind: "message"; virtualIndex: number; blockId: string };

const hybridSnakeModel = computed<{ anchors: TimelineAnchor[]; targets: HybridSnakeJumpTarget[] }>(() => {
  const idToVirtual = new Map<string, number>();
  virtualRenderItems.value.forEach((item, idx) => {
    if (item.kind === "message" && item.block) {
      const bid = String(item.block.id || "");
      if (bid) idToVirtual.set(bid, idx);
    }
  });
  const blocks = (props.messageBlocks || []) as ChatMessageBlock[];
  if (!hasChapterMarks.value) {
    const anchors = buildTimelineAnchors(blocks, idToVirtual, currentSessionAgentId.value, timelineSpeakerName);
    return {
      anchors,
      targets: anchors.map((anchor) => ({ kind: "message", virtualIndex: anchor.index, blockId: anchor.id })),
    };
  }
  const anchors: TimelineAnchor[] = [];
  const targets: HybridSnakeJumpTarget[] = [];
  effectiveChapters.value.forEach((chapter) => {
    const index = anchors.length;
    anchors.push({
      id: chapter.id,
      userText: chapter.title,
      assistantTail: chapter.summary || "",
      index,
      kind: "chapter",
    });
    targets.push({ kind: "chapter", chapter });
  });
  // 最后一个章节标记之后已加载的消息继续作为节点展示
  const tailStart = lastChapterBlockIndex.value >= 0 ? lastChapterBlockIndex.value + 1 : 0;
  const tailBlocks = blocks.slice(tailStart);
  const tailAnchors = buildTimelineAnchors(tailBlocks, idToVirtual, currentSessionAgentId.value, timelineSpeakerName);
  for (const tail of tailAnchors) {
    const index = anchors.length;
    anchors.push({
      id: `tail-msg:${tail.id}`,
      userText: tail.userText,
      assistantTail: tail.assistantTail,
      userSpeaker: tail.userSpeaker,
      assistantSpeaker: tail.assistantSpeaker,
      index,
      kind: "message",
    });
    targets.push({ kind: "message", virtualIndex: tail.index, blockId: tail.id });
  }
  return { anchors, targets };
});

// 与上面按「每条消息一个节点」的垂直时间线各管一摊：蛇板负责定位与挪动，垂直面板负责逐条浏览。
// 有章节标记时展示「全部章节 + 最后一个章节之后的已加载消息」；无章节标记时保持原有消息模式。
const timelineAnchors = computed<TimelineAnchor[]>(() => hybridSnakeModel.value.anchors);

const timelineEntries = computed<TimelineEntry[]>(() => {
  const blocks = (props.messageBlocks || []) as ChatMessageBlock[];
  // map to virtual index
  const idToVirtual = new Map<string, number>();
  virtualRenderItems.value.forEach((item, idx) => {
    if (item.kind === "message" && item.block) {
      const bid = String(item.block.id || "");
      if (bid) idToVirtual.set(bid, idx);
    }
  });
  const entries: TimelineEntry[] = [];
  let pendingCompactionBoundary = false;
  for (const block of blocks) {
    if (block.isStreaming) continue;
    if (block.isExtraTextBlock || block.remoteImOrigin) continue;
    const compaction = isCompactionBlock(block);
    // 系统人格的普通发言不进时间线与概览面板；整理块保留，它还要当分段边界
    if (!compaction && isSystemSpeakerId(block.speakerAgentId)) continue;
    const text = cleanTimelineText(String(block.text || ""));
    const index = idToVirtual.get(String(block.id || ""));
    // 压缩块即使正文空也要留下分段边界，否则会把它后面一段并进上一段
    if (!text || index === undefined) {
      if (compaction) pendingCompactionBoundary = true;
      continue;
    }
    entries.push({
      id: String(block.id || `timeline-${entries.length}`),
      index,
      speaker: timelineSpeakerName(block),
      avatarUrl: timelineSpeakerAvatar(block),
      time: formatTimelineTime(block.createdAt),
      text,
      // 左右对齐跟消息气泡一致（共享气泡的 isRightAlignedMessage）；名字与头像另按 isUserBlock 判真实说话人
      isOwn: isRightAlignedMessage(block),
      isCompaction: compaction || pendingCompactionBoundary,
    });
    pendingCompactionBoundary = false;
  }
  return entries;
});

// 按钮显隐必须与蛇形时间线浮层同源：有章节标记时始终可展示；无章节标记时沿用 ≥2 条消息锚点规则。
const canShowTimeline = computed(() => hasChapterMarks.value || timelineAnchors.value.length >= 2);

const prefersReducedMotionTimeline = ref(false);
onMounted(() => {
  try {
    const mql = window.matchMedia("(prefers-reduced-motion: reduce)");
    prefersReducedMotionTimeline.value = mql.matches;
    const onChange = (e: MediaQueryListEvent) => { prefersReducedMotionTimeline.value = e.matches; };
    if (typeof (mql as any).addEventListener === "function") (mql as any).addEventListener("change", onChange);
    else (mql as any).addListener?.(onChange);
  } catch {}
});

function findChapterVirtualIndex(chapter: import("../../../types/app").ConversationChapterMark): number {
  const chapterId = String(chapter.id || "").trim();
  const messageId = String(chapter.messageId || "").trim();
  const items = virtualRenderItems.value;
  if (chapterId) {
    const byDivider = items.findIndex((item) => item.kind === "chapter_divider" && item.chapter.id === chapterId);
    if (byDivider >= 0) return byDivider;
  }
  if (messageId) {
    const byDividerMsg = items.findIndex((item) =>
      item.kind === "chapter_divider"
      && (item.chapter.messageId === messageId || item.block.sourceMessageId === messageId || item.block.id === messageId),
    );
    if (byDividerMsg >= 0) return byDividerMsg;
    const byCompaction = items.findIndex((item) =>
      item.kind === "compaction"
      && (item.block.sourceMessageId === messageId || item.block.id === messageId),
    );
    if (byCompaction >= 0) return byCompaction;
    const byMessage = items.findIndex((item) =>
      item.kind === "message"
      && (item.block.sourceMessageId === messageId || item.block.id === messageId),
    );
    if (byMessage >= 0) return byMessage;
  }
  return -1;
}

type HybridOverviewNode =
  | { key: string; kind: "chapter"; chapter: import("../../../types/app").ConversationChapterMark; anchorIndex: number }
  | { key: string; kind: "message"; entry: TimelineEntry; anchorIndex: number | null };

const hybridOverviewEntries = computed<HybridOverviewNode[]>(() => {
  if (!hasChapterMarks.value) return [];
  const blocks = (props.messageBlocks || []) as ChatMessageBlock[];
  const blockIndexById = new Map<string, number>();
  blocks.forEach((block, idx) => {
    const id = String(block?.id || "").trim();
    const srcId = String(block?.sourceMessageId || "").trim();
    if (id) blockIndexById.set(id, idx);
    if (srcId && !blockIndexById.has(srcId)) blockIndexById.set(srcId, idx);
  });

  const entries = visibleTimelineEntries.value;
  const entryBlockIndices = entries.map((entry) => blockIndexById.get(entry.id) ?? -1);
  const firstVisibleBlockIndex = entryBlockIndices.find((idx) => idx >= 0) ?? Number.POSITIVE_INFINITY;

  const snakeTargets = hybridSnakeModel.value.targets;
  const blockIdToSnakeIdx = new Map<string, number>();
  snakeTargets.forEach((target, idx) => {
    if (target.kind === "message") {
      blockIdToSnakeIdx.set(target.blockId, idx);
    }
  });

  const leadingChapters: HybridOverviewNode[] = [];
  const chaptersBeforeEntry = new Map<number, HybridOverviewNode[]>();
  const trailingChapters: HybridOverviewNode[] = [];

  effectiveChapters.value.forEach((chapter, chapterIdx) => {
    const node: HybridOverviewNode = {
      key: `ch:${chapter.id}`,
      kind: "chapter",
      chapter,
      anchorIndex: chapterIdx,
    };
    const msgId = String(chapter.messageId || "").trim();
    const chapterBlockIdx = msgId ? (blockIndexById.get(msgId) ?? -1) : -1;
    // 目标消息未加载，或落在尚未展开的更早分段里：放在顶部便于一键加载跳转
    if (chapterBlockIdx < 0 || chapterBlockIdx < firstVisibleBlockIndex) {
      leadingChapters.push(node);
      return;
    }
    const targetEntryIdx = entryBlockIndices.findIndex((idx) => idx >= chapterBlockIdx);
    if (targetEntryIdx >= 0) {
      const bucket = chaptersBeforeEntry.get(targetEntryIdx) || [];
      bucket.push(node);
      chaptersBeforeEntry.set(targetEntryIdx, bucket);
    } else {
      trailingChapters.push(node);
    }
  });

  const nodes: HybridOverviewNode[] = [...leadingChapters];
  entries.forEach((entry, entryIdx) => {
    const before = chaptersBeforeEntry.get(entryIdx);
    if (before) nodes.push(...before);
    nodes.push({
      key: `msg:${entry.id}`,
      kind: "message",
      entry,
      anchorIndex: blockIdToSnakeIdx.get(entry.id) ?? null,
    });
  });
  nodes.push(...trailingChapters);
  return nodes;
});

const activeTimelineIndex = computed<number | null>(() => {
  // 显式订阅滚动计数与贴底态，确保滚动聊天区时高亮锚点实时重算。
  scrollNavigationTick.value;
  const atBottom = atConversationBottom.value;
  const scrollEl = scrollContainer.value;
  const top = scrollEl ? scrollEl.scrollTop : 0;
  let firstVisible = 0;
  // virtua 提供 findItemIndex，可直接定位顶部可见回合索引
  if (virtuaRef.value && typeof (virtuaRef.value as any).findItemIndex === "function") {
    try {
      const idx = (virtuaRef.value as any).findItemIndex(top + 2);
      if (Number.isFinite(idx) && idx >= 0) firstVisible = idx;
    } catch {}
  } else if (scrollEl) {
    firstVisible = Math.max(0, Math.floor(top / 300));
  }

  const items = virtualRenderItems.value;
  const turns = turnContainers.value;
  const itemIdToTurnIdx = new Map<string, number>();
  turns.forEach((turn, turnIdx) => {
    for (const it of turn.items) {
      itemIdToTurnIdx.set(it.id, turnIdx);
    }
  });

  const scrollRectTop = scrollEl ? scrollEl.getBoundingClientRect().top : 0;
  const domTopByRenderItemId = new Map<string, number>();
  if (scrollEl) {
    const renderedNodes = scrollEl.querySelectorAll<HTMLElement>("[data-render-item-id]");
    for (const node of renderedNodes) {
      const renderItemId = node.dataset.renderItemId;
      if (renderItemId) {
        domTopByRenderItemId.set(renderItemId, node.getBoundingClientRect().top);
      }
    }
  }

  const isRenderItemReached = (virtualIdx: number): boolean => {
    const item = items[virtualIdx];
    const turnIdx = item ? itemIdToTurnIdx.get(item.id) : undefined;
    if (turnIdx === undefined) return virtualIdx <= firstVisible;
    if (turnIdx < firstVisible) return true;
    if (turnIdx > firstVisible + 1) return false;
    const domTop = item ? domTopByRenderItemId.get(item.id) : undefined;
    if (domTop !== undefined) {
      return domTop <= scrollRectTop + 80;
    }
    return turnIdx <= firstVisible;
  };

  if (hasChapterMarks.value) {
    const targets = hybridSnakeModel.value.targets;
    let activeIdx: number | null = null;
    let bestVirtualIdx = -1;
    let fallbackIdx: number | null = null;
    let fallbackVirtualIdx = -1;
    for (let i = 0; i < targets.length; i += 1) {
      const target = targets[i]!;
      const virtualIdx = target.kind === "chapter"
        ? findChapterVirtualIndex(target.chapter)
        : target.virtualIndex;
      if (virtualIdx < 0) continue;
      if (virtualIdx >= fallbackVirtualIdx) {
        fallbackVirtualIdx = virtualIdx;
        fallbackIdx = i;
      }
      if (!atBottom && isRenderItemReached(virtualIdx) && virtualIdx >= bestVirtualIdx) {
        bestVirtualIdx = virtualIdx;
        activeIdx = i;
      }
    }
    if (atBottom) return fallbackIdx;
    if (activeIdx !== null) return activeIdx;
    // 顶部尚未跨过任何已加载锚点时，落到第一个已加载锚点
    for (let i = 0; i < targets.length; i += 1) {
      const target = targets[i]!;
      const virtualIdx = target.kind === "chapter"
        ? findChapterVirtualIndex(target.chapter)
        : target.virtualIndex;
      if (virtualIdx >= 0) return i;
    }
    return null;
  }

  const entries = timelineEntries.value;
  if (entries.length === 0) return null;
  if (atBottom) return entries[entries.length - 1]!.index;
  let active = entries[0]!.index;
  for (const entry of entries) {
    if (isRenderItemReached(entry.index)) {
      active = entry.index;
    }
  }
  return active;
});

const pendingChapterJump = ref<import("../../../types/app").ConversationChapterMark | null>(null);

watch(
  () => props.activeConversationId,
  () => {
    pendingChapterJump.value = null;
  },
);

function jumpToChapter(chapter: import("../../../types/app").ConversationChapterMark) {
  const virtualIndex = findChapterVirtualIndex(chapter);
  if (virtualIndex >= 0) {
    pendingChapterJump.value = null;
    scrollVirtualizerToIndex(virtualIndex, { align: "start", behavior: prefersReducedMotionTimeline.value ? "auto" : "smooth" });
    return;
  }
  const targetMessageId = String(chapter.messageId || "").trim();
  if (!targetMessageId) return;
  pendingChapterJump.value = chapter;
  if (!props.loadingOlderHistory) {
    emit("loadOlderUntilMessage", targetMessageId);
  }
}

async function continuePendingChapterJump() {
  const chapter = pendingChapterJump.value;
  if (!chapter || props.loadingOlderHistory) return;
  await nextTick();
  const virtualIndex = findChapterVirtualIndex(chapter);
  pendingChapterJump.value = null;
  if (virtualIndex >= 0) {
    scrollVirtualizerToIndex(virtualIndex, { align: "start", behavior: prefersReducedMotionTimeline.value ? "auto" : "smooth" });
  }
}

function handleTimelineJump(targetIndex: number) {
  if (targetIndex < 0) return;
  if (hasChapterMarks.value) {
    const target = hybridSnakeModel.value.targets[targetIndex];
    if (!target) return;
    if (target.kind === "chapter") {
      jumpToChapter(target.chapter);
    } else {
      scrollVirtualizerToIndex(target.virtualIndex, { align: "start", behavior: prefersReducedMotionTimeline.value ? "auto" : "smooth" });
    }
    return;
  }
  scrollVirtualizerToIndex(targetIndex, { align: "start", behavior: prefersReducedMotionTimeline.value ? "auto" : "smooth" });
}

// 蛇形时间线：按钮悬停即在原位向上展开；展开期间按钮位置换成「预览」按钮，点它才打开垂直面板。
const hoveredTimelineIndex = ref<number | null>(null);
const timelineFloatButtonRef = ref<HTMLElement | null>(null);
// 蛇板实例：外点关闭按它判归属，避免主会话与追问面板的蛇板互相关闭
const timelineSnakeBoardRef = ref<{ containsNode: (node: Node | null) => boolean } | null>(null);
const timelineFloatOpen = ref(false);

// 时间线面板：点击「预览」按钮弹出，几乎盖满聊天区；点节点跳转到该条消息并收起面板。
const timelinePanelOpen = ref(false);

// 展开与排无关：贴底时按钮在操作条里、离底时在上排，两处都只由点击展开
const timelineButtonVisible = computed(() =>
  canShowTimeline.value && !timelinePanelOpen.value,
);
// 按钮本身：两排共用一个，常驻不重建，切换时只换底座——离底那排是不透明圆钮，贴底时并入操作条走 ghost
const timelineEntryButtonVisible = computed(() =>
  canShowTimeline.value && !timelinePanelOpen.value,
);
const timelineEntryButtonClass = computed(() =>
  displayedSessionRow.value === "toolbar" ? SESSION_GHOST_CIRCLE : SESSION_TIMELINE_CIRCLE,
);
const timelineFloatPanelVisible = computed(() => timelineFloatOpen.value && timelineButtonVisible.value);

function closeTimelineFloat() {
  timelineFloatOpen.value = false;
  hoveredTimelineIndex.value = null;
}
function openTimelinePanel() {
  closeTimelineFloat();
  if (!canShowTimeline.value) return;
  timelinePanelOpen.value = true;
}
function handleTimelineButtonClick() {
  // 点按钮把蛇板钉住展开；「预览」在展开后卡片右下角那个按钮上
  if (!timelineButtonVisible.value) return;
  timelineFloatOpen.value = true;
}
function handleTimelineEntryButtonClick() {
  // 两排统一：点按钮只把蛇板钉住展开；概览由展开后卡片里的按钮点开
  handleTimelineButtonClick();
}
function handleTimelineFloatDocumentPointerDown(event: MouseEvent | TouchEvent) {
  if (!timelineFloatPanelVisible.value) return;
  const target = event.target as Node | null;
  // 按本实例的蛇板判定归属：同一页面可能同时有主会话与追问面板两块蛇板
  if (timelineSnakeBoardRef.value?.containsNode(target)) return;
  const anchorEl = timelineFloatButtonRef.value;
  if (anchorEl && target && anchorEl.contains(target)) return;
  closeTimelineFloat();
}
function handleTimelineFloatKeydown(event: KeyboardEvent) {
  if (event.key !== "Escape") return;
  // 面板打开时交给面板自己的 Esc 处理，这里不抢
  if (timelinePanelOpen.value) return;
  if (!timelineFloatOpen.value) return;
  closeTimelineFloat();
}
// 按钮所在的那一排消失（贴底换成工作区 bar、锚点不足、面板打开）时，蛇板一并收起
watch(timelineButtonVisible, (visible) => {
  if (visible) return;
  closeTimelineFloat();
});
onMounted(() => {
  window.addEventListener("pointerdown", handleTimelineFloatDocumentPointerDown, true);
  window.addEventListener("keydown", handleTimelineFloatKeydown);
});
onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", handleTimelineFloatDocumentPointerDown, true);
  window.removeEventListener("keydown", handleTimelineFloatKeydown);
  closeTimelineFloat();
});
function closeTimelinePanel() {
  timelinePanelOpen.value = false;
}
function handleTimelineEntryJump(entry: TimelineEntry) {
  scrollVirtualizerToIndex(entry.index, { align: "start", behavior: prefersReducedMotionTimeline.value ? "auto" : "smooth" });
  timelinePanelOpen.value = false;
}
function handleChapterEntryJump(chapter: import("../../../types/app").ConversationChapterMark) {
  timelinePanelOpen.value = false;
  jumpToChapter(chapter);
}

// ========== 时间线分段加载 ==========
// 分段依据是压缩标记：一段 = 压缩边界到下一个压缩边界之间的消息，服务端一个物理块文件就是一段。
// 面板默认只渲染最后一段；滚到顶部先放开内存里更早的段，内存放空了才向后端要更早的一整段。
const TIMELINE_TOP_TRIGGER_PX = 48;

const timelineScrollerRef = ref<{ scrollerRef?: HTMLElement | null } | null>(null);
const revealedTimelineSegmentCount = ref(1);
let timelineScrollEl: HTMLElement | null = null;
let timelineRevealBusy = false;
let timelinePendingRevealMode: "anchor" | "fill" | null = null;
let timelineScrollAnchor: { height: number; top: number } | null = null;

// 每段首节点的下标；首节点恒为一段起点，压缩标记节点另起一段
const timelineSegmentStarts = computed<number[]>(() => computeTimelineSegmentStarts(timelineEntries.value));

const timelineVisibleStartIndex = computed(() =>
  resolveTimelineVisibleStartIndex(timelineSegmentStarts.value, revealedTimelineSegmentCount.value),
);

const visibleTimelineEntries = computed(() => timelineEntries.value.slice(timelineVisibleStartIndex.value));

async function waitTimelineFrame() {
  await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
}

function captureTimelineScrollAnchor() {
  const el = timelineScrollerRef.value?.scrollerRef ?? null;
  timelineScrollAnchor = el ? { height: el.scrollHeight, top: el.scrollTop } : null;
}

// 顶部前插内容后视口会被顶下去，按内容高度差把 scrollTop 补回来，保持原来看到的位置不动
function restoreTimelineScrollAnchor() {
  const anchor = timelineScrollAnchor;
  timelineScrollAnchor = null;
  const el = timelineScrollerRef.value?.scrollerRef ?? null;
  if (!anchor || !el) return;
  const delta = el.scrollHeight - anchor.height;
  if (delta > 0) el.scrollTop = anchor.top + delta;
}

async function revealTimelineSegments(count: number, options?: { stickToBottom?: boolean }) {
  timelineRevealBusy = true;
  // 补齐首屏时内容本来就没溢出，视口锚点没有意义，直接贴着底部继续加
  const stickToBottom = options?.stickToBottom === true;
  if (!stickToBottom) captureTimelineScrollAnchor();
  revealedTimelineSegmentCount.value += count;
  await nextTick();
  await waitTimelineFrame();
  if (stickToBottom) {
    const el = timelineScrollerRef.value?.scrollerRef ?? null;
    if (el) el.scrollTop = el.scrollHeight;
  } else {
    restoreTimelineScrollAnchor();
  }
  timelineRevealBusy = false;
}

async function revealEarlierTimelineBlock() {
  if (timelineRevealBusy || timelinePendingRevealMode || !timelinePanelOpen.value) return;
  if (revealedTimelineSegmentCount.value < timelineSegmentStarts.value.length) {
    await revealTimelineSegments(1);
    return;
  }
  if (!props.hasMoreHistory || props.loadingOlderHistory) return;
  // 拿回来的段先落在已加载消息里但不渲染，等加载完成后再放开，定位在放开那一刻量更准
  timelinePendingRevealMode = "anchor";
  emit("loadOlderCompactionSegment");
}

// 面板内容还撑不满可视区时，滚动事件永远不会触发，只能自己往前补齐；
// 补到能滚动为止，或者更早的内容取空了为止。
async function fillTimelineIfNotScrollable() {
  if (!timelinePanelOpen.value) return;
  for (let guard = 0; guard < 50; guard += 1) {
    await nextTick();
    await waitTimelineFrame();
    const el = timelineScrollerRef.value?.scrollerRef ?? null;
    if (!el || !timelinePanelOpen.value) return;
    // 量不到高度（面板还在布局或处于隐藏态）时不能判断是否撑满，直接放弃这一轮，避免把历史一次抽干
    if (el.clientHeight <= 0) return;
    if (el.scrollHeight > el.clientHeight + 1) return;
    if (timelineRevealBusy || timelinePendingRevealMode) return;
    if (revealedTimelineSegmentCount.value < timelineSegmentStarts.value.length) {
      await revealTimelineSegments(1, { stickToBottom: true });
      continue;
    }
    if (!props.hasMoreHistory || props.loadingOlderHistory) return;
    timelinePendingRevealMode = "fill";
    emit("loadOlderCompactionSegment");
    return;
  }
}

function onTimelinePanelScroll() {
  if (!timelinePanelOpen.value) return;
  const el = timelineScrollerRef.value?.scrollerRef ?? null;
  if (!el || el.scrollTop > TIMELINE_TOP_TRIGGER_PX) return;
  void revealEarlierTimelineBlock();
}

function detachTimelineScrollListener() {
  if (!timelineScrollEl) return;
  timelineScrollEl.removeEventListener("scroll", onTimelinePanelScroll);
  timelineScrollEl = null;
}

function attachTimelineScrollListener() {
  const el = timelineScrollerRef.value?.scrollerRef ?? null;
  if (!el || el === timelineScrollEl) return;
  detachTimelineScrollListener();
  timelineScrollEl = el;
  el.addEventListener("scroll", onTimelinePanelScroll, { passive: true });
}

// 一段加载完成后放行：新到的段落在旧内容之前，用户正停在顶部，把它一起显出来
watch(
  () => props.loadingOlderHistory,
  async (loading, wasLoading) => {
    if (loading || !wasLoading) return;
    const mode = timelinePendingRevealMode;
    if (!mode) return;
    timelinePendingRevealMode = null;
    if (!timelinePanelOpen.value) {
      revealedTimelineSegmentCount.value += 1;
      return;
    }
    await revealTimelineSegments(1, { stickToBottom: mode === "fill" });
    if (mode === "fill") await fillTimelineIfNotScrollable();
  },
);

watch(timelinePanelOpen, async (open) => {
  timelinePendingRevealMode = null;
  timelineScrollAnchor = null;
  timelineRevealBusy = false;
  if (!open) {
    detachTimelineScrollListener();
    return;
  }
  revealedTimelineSegmentCount.value = 1;
  await nextTick();
  attachTimelineScrollListener();
  const el = timelineScrollerRef.value?.scrollerRef ?? null;
  if (el) el.scrollTop = el.scrollHeight;
  // 首屏撑不满就滚不动，滚动事件也就永远不会来，这里先自己补齐
  await fillTimelineIfNotScrollable();
});

function handleTimelinePanelKeydown(event: KeyboardEvent) {
  if (event.key !== "Escape") return;
  closeTimelinePanel();
}
onMounted(() => {
  window.addEventListener("keydown", handleTimelinePanelKeydown);
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleTimelinePanelKeydown);
  detachTimelineScrollListener();
});

// 节点不足或切换会话时收起面板：面板是基于当前会话消息构建的，不能跨会话保留
watch(
  () => [String(props.activeConversationId || "").trim(), timelineEntries.value.length] as const,
  ([, count]) => {
    if (count < 2) timelinePanelOpen.value = false;
  },
);
watch(
  () => String(props.activeConversationId || "").trim(),
  () => {
    timelinePanelOpen.value = false;
  },
);



const currentWorkspacePermissionKind = computed<"approval" | "read_only" | "full_access" | "autonomous">(() => {
  if (props.currentWorkspaceAutonomousMode) return "autonomous";
  const targetPath = String(props.currentWorkspaceRootPath || "").trim().toLowerCase();
  const workspaceList = Array.isArray(props.workspaces) ? props.workspaces : [];
  const matched = workspaceList.find((item) => String(item.path || "").trim().toLowerCase() === targetPath);
  if (matched?.access === "approval" || matched?.access === "read_only" || matched?.access === "full_access") {
    return matched.access;
  }
  const mainWorkspace = workspaceList.find((item) => String(item.level || "").trim() === "main");
  if (mainWorkspace?.access === "approval" || mainWorkspace?.access === "read_only" || mainWorkspace?.access === "full_access") {
    return mainWorkspace.access;
  }
  return activeConversationIsRemoteContact.value ? "read_only" : "approval";
});

// 草稿卡片回显用：草稿只可能是本地会话，权限档保持审批 / 完全。
// 远程会话的只读档由 currentWorkspacePermissionKind 负责展示，不进入草稿卡片。
const currentWorkspaceAccess = computed<"approval" | "full_access">(() => {
  const targetPath = String(props.currentWorkspaceRootPath || "").trim().toLowerCase();
  const workspaceList = Array.isArray(props.workspaces) ? props.workspaces : [];
  const matched = workspaceList.find((item) => String(item.path || "").trim().toLowerCase() === targetPath);
  if (matched?.access === "full_access") {
    return "full_access";
  }
  const mainWorkspace = workspaceList.find((item) => String(item.level || "").trim() === "main");
  if (mainWorkspace?.access === "full_access") {
    return "full_access";
  }
  return "approval";
});

const supportsFloatingSessionToolbar = computed(() =>
  !props.hideConversationControlPanel
  && !activeConversationIsSystemNotification.value
  // 开启新对话（草稿）界面由草稿卡片自己配置工作区，不显示悬浮条
  && !activeConversationIsDraft.value,
);

const sessionToolbarBehindElasticSpace = computed(() => false);

// 会话悬浮操作区：下排工作区 bar 在贴底或背靠弹性空间（不遮挡消息）时显性，离底且消息进入背后时收起。
const showFloatingSessionToolbar = computed(() => {
  if (!supportsFloatingSessionToolbar.value) return false;
  return sessionControlPanelVisible.value || sessionToolbarBehindElasticSpace.value;
});

// 上下两排互斥，且共用同一个位置：切换时先让旧的一排淡出、再让新的一排淡入（顺切），
// 避免两排同时在场交叠淡入淡出，看起来像内容在左右跳动
const SESSION_ROW_FADE_MS = 150;
type SessionFloatRow = "toolbar" | "top" | "none";
const displayedSessionRow = ref<SessionFloatRow>("none");
let sessionRowSwitchTimer: ReturnType<typeof setTimeout> | null = null;

function clearSessionRowSwitchTimer() {
  if (sessionRowSwitchTimer) {
    clearTimeout(sessionRowSwitchTimer);
    sessionRowSwitchTimer = null;
  }
}

watch(
  showFloatingSessionToolbar,
  (visible) => {
    const target: SessionFloatRow = visible ? "toolbar" : "top";
    if (displayedSessionRow.value === target) return;
    clearSessionRowSwitchTimer();
    // 首次落位（或上一次切换还没落位）直接显示，避免初次进场多一次空档
    if (displayedSessionRow.value === "none") {
      displayedSessionRow.value = target;
      return;
    }
    displayedSessionRow.value = "none";
    sessionRowSwitchTimer = setTimeout(() => {
      sessionRowSwitchTimer = null;
      displayedSessionRow.value = target;
    }, SESSION_ROW_FADE_MS);
  },
  { immediate: true },
);

onBeforeUnmount(clearSessionRowSwitchTimer);

// 蛇板展开期间贴底那排的操作条整体淡出：只改透明度与命中，不卸载、不 display:none——
// 操作条里的时间线占位一旦消失，偏移量归零，两排共用的那个按钮会瞬间弹回右上角再弹回来
const sessionToolbarRowVisible = computed(() =>
  displayedSessionRow.value === "toolbar" && !timelineFloatPanelVisible.value,
);

// 上排右侧竖列（回到底部 + 时间线）整体位移，使时间线按钮正好落在操作条右侧那个占位上：
// 按钮两排共用一个，位置对齐后切换状态时它一动不动。偏移量只能运行时测——操作条内容换行、
// 工作区名变长都会移动那个占位，固定像素对不上。
const sessionTopColumnRef = ref<HTMLElement | null>(null);
const sessionTopTimelineBoxRef = ref<HTMLElement | null>(null);
let sessionTopColumnResizeObserver: ResizeObserver | null = null;
const sessionTopColumnOffset = ref({ x: 0, y: 0 });
const sessionTopColumnOffsetStyle = computed(() => {
  const { x, y } = sessionTopColumnOffset.value;
  return x === 0 && y === 0 ? undefined : { transform: `translate(${x}px, ${y}px)` };
});

function updateSessionTopColumnOffset() {
  const toolbarEl = toolbarContainer.value;
  const timelineBox = sessionTopTimelineBoxRef.value;
  if (!toolbarEl || !timelineBox) return;
  const slot = toolbarEl.querySelector<HTMLElement>("[data-toolbar-timeline-slot]");
  if (!slot) return;
  const targetRect = slot.getBoundingClientRect();
  const boxRect = timelineBox.getBoundingClientRect();
  if (targetRect.width <= 0 || boxRect.width <= 0) return;
  const applied = sessionTopColumnOffset.value;
  const next = computeSessionTopColumnOffset(targetRect, boxRect, applied);
  if (isSessionTopColumnOffsetSettled(next, applied)) return;
  sessionTopColumnOffset.value = next;
}

function observeSessionTopColumnOffset() {
  const toolbarEl = toolbarContainer.value;
  if (!toolbarEl || typeof ResizeObserver !== "function") return;
  if (sessionTopColumnResizeObserver) sessionTopColumnResizeObserver.disconnect();
  sessionTopColumnResizeObserver = new ResizeObserver(() => updateSessionTopColumnOffset());
  sessionTopColumnResizeObserver.observe(toolbarEl);
}

watch(displayedSessionRow, () => {
  // 两排切换时按钮整体位移，而蛇板锚在按钮上不会跟着重测，直接收起重开
  closeTimelineFloat();
  void nextTick().then(updateSessionTopColumnOffset);
});
// 操作条右侧那个占位随 canShowTimeline 出现/消失，右侧组会跟着挪位，靠它把偏移重算回来
watch(canShowTimeline, () => {
  void nextTick().then(updateSessionTopColumnOffset);
});
watch(toolbarContainer, () => {
  observeSessionTopColumnOffset();
  void nextTick().then(updateSessionTopColumnOffset);
});

onMounted(() => {
  observeSessionTopColumnOffset();
  void nextTick().then(updateSessionTopColumnOffset);
  window.addEventListener("resize", updateSessionTopColumnOffset);
  void document.fonts?.ready?.then(() => updateSessionTopColumnOffset());
});

onBeforeUnmount(() => {
  sessionTopColumnResizeObserver?.disconnect();
  sessionTopColumnResizeObserver = null;
  window.removeEventListener("resize", updateSessionTopColumnOffset);
});

// 会话悬浮操作区上排（回到底部 + 时间线按钮）直接贴容器底边：
// 上下两排不会同时出现（贴底出下排、离底出上排），不需要为上排预留下排的高度；
// 上排时间线按钮靠 sessionTopColumnOffset 与下排操作条里的那个对齐。

const EMPTY_TODOS: ReadonlyArray<NormalizedTodo> = Object.freeze([]);

const lastMessageRenderItemId = computed(() => {
  const list = chatRenderItems.value;
  for (let i = list.length - 1; i >= 0; i -= 1) {
    if (list[i]?.kind === "message") {
      return list[i].id;
    }
  }
  return "";
});

// ==================== previous user message jump ====================

const scrollNavigationTick = ref(0);
const pendingPreviousUserMessageJumpId = ref("");

function isPreviousUserMessageJumpItem(item: ChatRenderItem | undefined): boolean {
  if (!item || item.kind !== "message") return false;
  const block = item.block;
  if (!block || block.isExtraTextBlock || block.remoteImOrigin) return false;
  const speakerAgentId = String(block.speakerAgentId || "").trim();
  return block.role === "user" || speakerAgentId === "user-persona";
}

function collectPreviousUserMessageJumpTargets() {
  const scrollEl = scrollContainer.value;
  if (!scrollEl || virtualRenderItems.value.length <= 0) return [];
  const viewportTop = scrollEl.scrollTop;
  let firstVisibleIndex = 0;
  if (virtuaRef.value && typeof (virtuaRef.value as any).findItemIndex === "function") {
    try {
      const idx = (virtuaRef.value as any).findItemIndex(viewportTop + 2);
      if (Number.isFinite(idx) && idx >= 0) firstVisibleIndex = idx;
    } catch {}
  } else {
    firstVisibleIndex = Math.max(0, Math.floor(viewportTop / 300));
  }
  const targets: Array<{ index: number; item: ChatRenderItem }> = [];
  for (let index = Math.min(firstVisibleIndex - 1, virtualRenderItems.value.length - 1); index >= 0; index -= 1) {
    const item = virtualRenderItems.value[index];
    if (isPreviousUserMessageJumpItem(item)) targets.push({ index, item });
  }
  return targets;
}

function countPreviousUserMessageJumpItemsBeforeIndex(index: number): number {
  const targetIndex = Math.max(0, Math.min(index, virtualRenderItems.value.length));
  let count = 0;
  for (let currentIndex = targetIndex - 1; currentIndex >= 0; currentIndex -= 1) {
    if (isPreviousUserMessageJumpItem(virtualRenderItems.value[currentIndex])) count += 1;
  }
  return count;
}

const previousUserMessageJumpTargets = computed(() => {
  scrollNavigationTick.value;
  if (!userScrollingUp.value) return [];
  return collectPreviousUserMessageJumpTargets();
});

const previousUserMessageJumpTarget = computed(() => {
  return previousUserMessageJumpTargets.value[0] ?? null;
});

function collectNextUserMessageJumpTargets() {
  const scrollEl = scrollContainer.value;
  if (!scrollEl || virtualRenderItems.value.length <= 0) return [];
  const viewportBottom = scrollEl.scrollTop + scrollEl.clientHeight;
  let lastVisibleIndex = virtualRenderItems.value.length - 1;
  if (virtuaRef.value && typeof (virtuaRef.value as any).findItemIndex === "function") {
    try {
      const idx = (virtuaRef.value as any).findItemIndex(Math.max(0, viewportBottom - 2));
      if (Number.isFinite(idx) && idx >= 0) lastVisibleIndex = idx;
    } catch {}
  }
  if (lastVisibleIndex < 0) return [];
  const targets: Array<{ index: number; item: ChatRenderItem }> = [];
  for (let index = Math.min(lastVisibleIndex + 1, virtualRenderItems.value.length - 1); index < virtualRenderItems.value.length; index += 1) {
    const item = virtualRenderItems.value[index];
    if (isPreviousUserMessageJumpItem(item)) targets.push({ index, item });
  }
  return targets;
}

const nextUserMessageJumpTargets = computed(() => {
  scrollNavigationTick.value;
  if (!userScrollingUp.value) return [];
  return collectNextUserMessageJumpTargets();
});

const nextUserMessageJumpTarget = computed(() => {
  return nextUserMessageJumpTargets.value[0] ?? null;
});

const showJumpToPreviousUserMessage = computed(() =>
  userScrollingUp.value && !!previousUserMessageJumpTarget.value,
);

const showJumpToNextUserMessage = computed(() =>
  userScrollingUp.value && !!nextUserMessageJumpTarget.value,
);

// ==================== tool review ====================

const {
  toolReviewPanelOpen, toolReviewBatches, toolReviewCurrentTurnBatch, toolReviewCurrentBatchKey,
  toolReviewDetailMap, toolReviewSegmentMap, toolReviewDetailLoadingCallId, toolReviewReviewingCallId,
  toolReviewBatchReviewingKey, toolReviewSubmittingBatchKey, toolReviewErrorText,
  setToolReviewCurrentBatchKey,
  loadToolReviewItemDetail, runToolReviewForCall, runToolReviewForBatch,
  submitToolReviewCode, listToolReviewCommitOptions,
} = useChatToolReviewHandlers({
  activeConversationId: toRef(props, "activeConversationId"),
  toolReviewRefreshTick: toRef(props, "toolReviewRefreshTick"),
  initialPanelOpen: toRef(props, "initialToolReviewPanelOpen"),
  activeTab: toolReviewSidebarActiveTab,
  homePreviewActive: computed(() => props.chatRightPanelMode === "home"),
  t, syncViewportMetrics,
  onRefreshMessage: (payload) => emit("refreshToolReviewMessage", payload),
  onToolReviewPanelOpenChange: (open) => emit("toolReviewPanelOpenChange", open),
});
const effectiveToolReviewPanelOpen = computed(() => toolReviewPanelOpen.value);

/**
 * 主页「最近工具」卡片的数据：只有当前轮这一个批次。
 * 面板那份 `toolReviewBatches` 要整读全会话，不能拿来喂卡片。
 * 这里仍然给数组，是为了不打散 `HomeToolCard` 现有的 props 形状。
 */
const homeToolBatches = computed(() =>
  toolReviewCurrentTurnBatch.value ? [toolReviewCurrentTurnBatch.value] : []
);

watch(
  () => [effectiveToolReviewPanelOpen.value, props.chatRightPanelMode] as const,
  ([panelOpen, mode]) => {
    if (!panelOpen || mode !== "reader") clearFileReaderContextReferences();
  },
);

async function openChatReaderDirectoryIfEmpty() {
  await nextTick();
  await nextTick();
  if (!effectiveToolReviewPanelOpen.value || props.chatRightPanelMode !== "reader") return;
  const panel = chatReaderPanelRef.value;
  const workspaceRootPath = String(props.currentWorkspaceRootPath || "").trim();
  if (!panel || !workspaceRootPath) return;
  if (String(panel.activePath || "").trim()) return;
  if (String(panel.directoryRootPath || "").trim()) return;
  await panel.openDirectoryTree(workspaceRootPath);
}

async function refreshChatReaderDirectoryOnWorkspaceChange() {
  await nextTick();
  await nextTick();
  if (!effectiveToolReviewPanelOpen.value || props.chatRightPanelMode !== "reader") return;
  const panel = chatReaderPanelRef.value as unknown as { directoryRootPath: string; asideMode: string; openDirectoryTree: (path: string, opts?: { switchToFiles?: boolean }) => Promise<boolean> } | null;
  const workspaceRootPath = String(props.currentWorkspaceRootPath || "").trim();
  if (!panel || !workspaceRootPath) return;
  // 目录树已展开时才跟随；未展开保持关闭，已在目标路径则不重复加载
  const currentRoot = String(panel.directoryRootPath || "").trim();
  if (!currentRoot) return;
  const norm = (p: string) => String(p || "").trim().replace(/\\/g, "/").replace(/\/$/, "").toLowerCase();
  if (norm(currentRoot) === norm(workspaceRootPath)) return;
  // switchToFiles: false 保证若当前处于 Git 面板时不会强制跳回文件目录
  await panel.openDirectoryTree(workspaceRootPath, { switchToFiles: false });
}

function selectChatRightPanelMode(mode: ChatRightPanelMode) {
  emit("update:chatRightPanelMode", mode);
  emit("toolReviewPanelOpenChange", true);
  // 覆盖模式下不主动展开目录，避免遮挡对话主体
  if (mode === "reader" && !rightPaneOverlay.value) {
    void openChatReaderDirectoryIfEmpty();
  }
}

function openMobileConversationDrawer() {
  emit("sideConversationListVisibleChange", true);
}

function createMobileConversation() {
  emit("createConversation");
}

function openMobileTilesDrawer() {
  selectChatRightPanelMode("home");
}

function handleMobileOpenDraftConversationEvent(event: Event) {
  if (!mobileView) return;
  emit("sideConversationListVisibleChange", false);
  const detail = (event as CustomEvent<{ workspaceRootPath?: string }>).detail;
  const workspaceRootPath = String(detail?.workspaceRootPath || "").trim();
  emit("createConversation", workspaceRootPath ? { workspaceRootPath } : undefined);
}

/**
 * 导航按钮住窗口标题栏：标题栏里由 AppWindowHeader 预留宿主节点。
 * 嵌入模式（无标题栏）时宿主不存在，退回面板内渲染，按钮不消失。
 */
const rightPanelNavTeleportTarget = ref(false);
/** 标题栏右侧快捷入口的宿主；无标题栏宿主时快捷入口退回右面板内部顶栏渲染 */
const titlebarQuickActionsTarget = ref(false);

onMounted(async () => {
  await nextTick();
  rightPanelNavTeleportTarget.value = !!document.getElementById("chat-titlebar-right-tools");
  titlebarQuickActionsTarget.value = !!document.getElementById("chat-titlebar-quick-actions");
});

// ==================== 议题看板 ====================
// 磁贴与看板页读同一份数据：磁贴只截取需要用户参与的四类，
// 不单独维护聚合值，也不为磁贴另开接口。
const kanbanConversationId = computed(() => String(props.activeConversationId || "").trim());
const {
  issues: kanbanIssues,
  loading: kanbanLoading,
  loaded: kanbanLoaded,
  errorText: kanbanErrorText,
  approvingNumber: kanbanApprovingNumber,
  reload: reloadKanbanBoard,
  approve: approveKanbanIssue,
} = useKanbanBoard(kanbanConversationId);

/** 拉不到看板说明当前会话不是队长主会话：磁贴直接不出现，而不是显示一个空看板。 */
const kanbanVisible = computed(() => Boolean(kanbanLoaded.value && kanbanConversationId.value));

function openKanbanBoard() {
  selectChatRightPanelMode("kanban");
}

// 议题引用：磁贴点编号与输入框 `#` 选中都落到这一份列表，只保留一个实现。
const {
  references: kanbanIssueReferences,
  attachKanbanIssueReference,
  removeKanbanIssueReference,
  clearKanbanIssueReferences,
  buildKanbanIssueReferenceBlocks,
} = useKanbanIssueReferences();

// `/` 指令：内置 8 项在前、可用 skill 在后。选中后挂成文本附件，不进输入框。
const {
  commands: slashCommandOptions,
  attachedCommands: attachedSlashCommands,
  ensureSkillsLoaded: ensureSlashSkillsLoaded,
  attachSlashCommand,
  removeSlashCommand,
  clearSlashCommands,
  buildSlashCommandBlocks,
} = useChatSlashCommands();

// 切会话清空已挂指令：上一条会话挂的 `/指令` 不该跟着跑到新会话的发送里。
// 只认「切走」这一步：同一会话内重新挂载组件不会触发这个 watch，不会误清。
watch(
  () => String(props.activeConversationId || "").trim(),
  (next, prev) => {
    if (!next || next === prev) return;
    clearSlashCommands();
  },
);

watch(
  () => [String(props.chatRightPanelMode || ""), kanbanConversationId.value] as const,
  ([mode, conversationId]) => {
    if (!conversationId) return;
    // 主页要磁贴、看板页要全量，两处都是同一个读取入口
    if (mode === "home" || mode === "kanban") {
      void reloadKanbanBoard();
    }
  },
  { immediate: true },
);

watch(
  () => [String(props.activeConversationId || "").trim(), String(props.currentWorkspaceRootPath || "").trim()] as const,
  ([conversationId, nextRoot], [prevConversationId, prevRoot]) => {
    // 会话切换会重拉会话级工作区路径，这是正常变化，不应触发目录强刷
    if (conversationId !== prevConversationId) return;
    if (!nextRoot || nextRoot === prevRoot) return;
    void refreshChatReaderDirectoryOnWorkspaceChange();
  },
);

function selectMonitorPanelTab(key: string) {
  if (key !== "delegate" && key !== "timers" && key !== "tools" && key !== "fastRequests") return;
  emit("update:chatMonitorPanelMode", key);
}

/** 首页队员状态表：字段由宿主容器从队员会话派生，这里只做空值与类型收敛 */
const teamMembers = computed<TeamMemberTileItem[]>(() =>
  (Array.isArray(props.teamMembers) ? props.teamMembers : [])
    .map((member) => ({
      conversationId: String(member?.conversationId || "").trim(),
      title: String(member?.title || "").trim(),
      summaryTitle: String(member?.summaryTitle || "").trim(),
      updatedAt: String(member?.updatedAt || "").trim(),
      lastMessageAt: String(member?.lastMessageAt || "").trim(),
      teamName: String(member?.teamName || "").trim(),
      agentId: String(member?.agentId || "").trim(),
      agentName: String(member?.agentName || "").trim(),
      runtimeState: String(member?.runtimeState || "").trim(),
      activeIssue: member?.activeIssue,
      memberState: String(member?.memberState || "").trim(),
      modelName: String(member?.modelName || "").trim(),
      currentTodos: Array.isArray(member?.currentTodos) ? member.currentTodos : [],
    }))
    .filter((member) => member.conversationId),
);

/** 队员栏右上角菜单与左下角队员入口共用同一套排序口径 */
const orderedTeamMembers = computed<TeamMemberTileItem[]>(() => {
  const indexed = teamMembers.value.map((member, index) => ({ member, index }));
  indexed.sort((a, b) =>
    teamMemberWorkRank(a.member) - teamMemberWorkRank(b.member)
    || a.index - b.index,
  );
  return indexed.map((entry) => entry.member);
});

/** 数字框按钮上的计数只算在役队员：已结束的不计数（与「已结束」折叠分组同一套判定） */
const activeTeamMemberCount = computed(
  () => orderedTeamMembers.value.filter((member) => !isTeamMemberFinished(member)).length,
);

/** 右上角队员菜单选中某人：收起菜单后走既有标签切换链路 */
function handleTeamMemberOverflowSelect(closePanel: () => void, conversationId: string) {
  closePanel();
  handleRightPanelHeaderSelect(conversationId);
}

/** 主页「工作目录」入口卡：切到阅读器面板并展开工作区目录树 */
async function openHomeWorkspaceDirectory() {
  const workspaceRootPath = String(props.currentWorkspaceRootPath || "").trim();
  if (!workspaceRootPath) return;
  selectChatRightPanelMode("reader");
  await nextTick();
  await nextTick();
  await openDirectoryInReader(workspaceRootPath);
}

/** 主页「已打开文件」大卡里的文件：经同一条带切页守卫的路径切到阅读器并打开该文件 */
function openHomeFile(path: string) {
  const target = String(path || "").trim();
  if (!target) return;
  openLocalFileInChatReader(target);
}

/** 图片全屏弹层里的「在右栏打开」：把同一份内联数据交给文件阅读器，不重新下载一遍 */
async function openPreviewImageInRightPanel() {
  const dataUrl = String(imagePreviewDataUrl.value || "").trim();
  if (!dataUrl) return;
  const localPath = String(imagePreviewLocalPath.value || "").trim();
  const title = localPath ? localPath.split(/[\\/]/).filter(Boolean).pop() || "" : "";
  closeImagePreview();
  selectChatRightPanelMode("reader");
  await nextTick();
  await nextTick();
  const panel = chatReaderPanelRef.value;
  if (!panel) return;
  await panel.whenSessionRestored?.();
  await panel.openImageInReader({ dataUrl, path: localPath, title });
}

provide(CHAT_USAGE_PERCENT_KEY, toRef(props, "chatUsagePercent"));

/** 主页 Git 卡的「查看剩余 N 个文件」：切到阅读器面板并打开 Git 更改列表 */
async function openHomeGitChanges() {
  selectChatRightPanelMode("reader");
  await nextTick();
  await nextTick();
  const panel = chatReaderPanelRef.value;
  if (!panel) return;
  await panel.whenSessionRestored?.();
  await panel.openGitPanel();
}

/** 首页环境卡的「最新提交」：切到阅读器面板并直接落在提交标签页 */
async function openHomeGitCommits() {
  selectChatRightPanelMode("reader");
  await nextTick();
  await nextTick();
  const panel = chatReaderPanelRef.value;
  if (!panel) return;
  await panel.whenSessionRestored?.();
  await panel.openGitPanel("commits");
}

/** 首页环境卡的分支切换失败提示：与 Git 面板一致的阻断式提示 */
/** 磁贴墙里的操作失败（git 操作、服务地址打不开）统一走这条提示通道。 */
function showHomeTileError(message: string) {
  const text = String(message || "").trim();
  if (!text) return;
  void alertDialog({ message: text });
}

/** 主页监控卡片里的概览条目点击后：切到监控面板的对应 tab。 */
function openMonitorTabFromHome(tab: ChatMonitorPanelMode) {
  emit("update:chatMonitorPanelMode", tab);
  selectChatRightPanelMode("monitor");
}

// ==================== 右侧主页预览 ====================

type HomeFileItem = { path: string; label: string };

const EMPTY_HOME_FILE_PREVIEW = {
  openFiles: [] as HomeFileItem[],
};

/** 文件项：path 保留完整路径用于打开与关闭，label 只用于展示 */
function toHomeFileItem(path: string): HomeFileItem {
  const normalized = normalizePath(path);
  const parts = normalized.split("/").filter(Boolean);
  return { path: normalized, label: parts.pop() || normalized };
}

/** 已打开文件与会话级持久化同步，主页不常驻阅读器面板，直接读它的会话状态 */
function readHomeOpenFiles(): { openFiles: HomeFileItem[] } {
  const sessionKey = String(chatFileReaderSessionKey.value || "").trim();
  if (!sessionKey) return { ...EMPTY_HOME_FILE_PREVIEW };
  const state = readFileReaderSessionState(sessionKey, legacyChatFileReaderSessionKey.value);
  return {
    openFiles: listSessionFilePaths(state).map(toHomeFileItem),
  };
}

/** 主页文件磁贴的关闭按钮：此时阅读器面板未挂载，直接改会话状态再刷新卡片墙 */
function closeHomeFile(path: string) {
  const sessionKey = String(chatFileReaderSessionKey.value || "").trim();
  if (!sessionKey) return;
  const state = readFileReaderSessionState(sessionKey, legacyChatFileReaderSessionKey.value);
  writeFileReaderSessionState(sessionKey, removeFilePathFromSessionState(state, path));
  homeFilePreview.value = { ...homeFilePreview.value, ...readHomeOpenFiles() };
}

const homeFilePreview = ref({
  openFiles: [] as HomeFileItem[],
});

/** 主页预览计划卡：列出当前会话最后呈现过的计划 */
const latestHomePlan = computed<LatestPlanSummary | null>(() => {
  const blocks = props.messageBlocks || [];
  for (let i = blocks.length - 1; i >= 0; i--) {
    const block = blocks[i];
    if (block.isExtraTextBlock) continue;
    const path = String(block.planCard?.path || "").trim();
    if (!path) continue;
    return { path };
  }
  return null;
});

// 卡片墙的 Git 卡与文件阅读器 Git 面板共用同一份状态：仓库由面板选定，卡片墙只展示归属当前会话当前仓库的数据
const {
  repoRoot: homeGitRepoRoot,
  branch: homeGitBranch,
  changeCount: homeGitChangeCount,
  recentCommits: homeGitRecentCommits,
  loading: homeGitLoading,
  syncMode: syncHomeGitMode,
} = useHomeWorkspaceGit({
  conversationId: () => props.activeConversationId,
  workspacePath: () => String(effectiveSessionRootPath.value || props.currentWorkspaceRootPath || "").trim(),
  sessionKey: () => String(chatFileReaderSessionKey.value || "").trim(),
  panelMode: () => props.chatRightPanelMode,
});

watch(
  () => [
    String(props.activeConversationId || "").trim(),
    props.chatRightPanelMode,
    String(effectiveSessionRootPath.value || props.currentWorkspaceRootPath || "").trim(),
  ] as const,
  ([, mode]) => {
    syncHomeGitMode(mode);
    if (mode !== "home") return;
    homeFilePreview.value = { ...homeFilePreview.value, ...readHomeOpenFiles() };
  },
  { immediate: true },
);

// ==================== delegate status ====================

const {
  delegateStatuses, delegateStatusesErrorText,
  openDelegateArchiveDetail, abortDelegate,
} = useDelegateStatus({
  activeConversationId: toRef(props, "activeConversationId"),
  // 委托状态：打开会话即拉取（工作区 bar 常驻展示活跃委托，不依赖监控面板 delegate tab）
  panelOpen: computed(() => !!String(props.activeConversationId || "").trim()),
  enabled: computed(() => true),
});

// ==================== background shell status ====================

const {
  backgroundShells,
  interruptShell,
} = useBackgroundShell({
  activeConversationId: toRef(props, "activeConversationId"),
  // 后台任务：工作区监控 bar 常驻展示运行数量，靠事件广播驱动刷新
  active: computed(() => true),
  // 磁贴与监控 bar 都按「本会话名下所有会话」看：队员/委托在跑的后台命令也要能看见。
  includeSubConversations: computed(() => true),
});

const runningShellCount = computed(() =>
  backgroundShells.value.filter((task) => String(task.status || "").trim() === "running").length,
);

/** 浏览器面板顶栏的快捷入口：复用首页 server 磁贴同一份运行中任务地址。 */
const browserServerUrls = computed(() =>
  backgroundShells.value
    .filter((task) => String(task.status || "").trim() === "running")
    .flatMap((task) => task.urls || []),
);

// ==================== running timer count for monitor bar ====================

const runningTimerCount = ref(0);
/** 主页监控卡片预览用的启用中定时器条目，与计数复用同一次 timer.list 请求 */
const homePanelRunningTimers = ref<TimerEntry[]>([]);
let runningTimerRequestSeq = 0;
let runningTimerRequestConversationId = "";

function isTimerActive(timer: TimerEntry | null | undefined): boolean {
  return Boolean(timer?.enabled);
}

async function refreshRunningTimerCount() {
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId) {
    runningTimerRequestSeq += 1;
    runningTimerRequestConversationId = "";
    runningTimerCount.value = 0;
    homePanelRunningTimers.value = [];
    return;
  }
  const seq = ++runningTimerRequestSeq;
  runningTimerRequestConversationId = conversationId;
  try {
    // 后端已按 conversation_id 过滤，不再拉全表也不再按会话复查；
    // 但 `timer.list` 是全量含停用的，运行中计数必须自己筛 enabled
    const timers = await invokeTauri<TimerEntry[]>("timer.list", { conversationId });
    if (seq !== runningTimerRequestSeq || runningTimerRequestConversationId !== String(props.activeConversationId || "").trim()) return;
    const activeTimers = (Array.isArray(timers) ? timers : []).filter(isTimerActive);
    runningTimerCount.value = activeTimers.length;
    homePanelRunningTimers.value = activeTimers;
  } catch {
    if (seq !== runningTimerRequestSeq || runningTimerRequestConversationId !== String(props.activeConversationId || "").trim()) return;
    runningTimerCount.value = 0;
    homePanelRunningTimers.value = [];
  }
}

type TimerChangedMonitorPayload = { domain?: string; activeTimers?: unknown };

/** 侧栏首帧：读一次活跃定时器快照，之后完全跟随 timer 域的推送 */
async function refreshTimerActiveSnapshot() {
  try {
    applyTimerActivePush(await invokeTauri<unknown[]>("timer_list_active"));
  } catch (error) {
    // 快照失败就保持缓存原样，等下一次 timer 事件；侧栏不会因此变空白
    console.warn("[侧栏定时器列表] 首帧快照失败", error);
  }
}

function handleRunningTimerRefreshEvent(payload: TimerChangedMonitorPayload | null | undefined) {
  if (String(payload?.domain || "").trim() !== "timer") return;
  // 推送带了活跃列表就整体替换缓存（没带字段时 applyTimerActivePush 会保留旧缓存）
  applyTimerActivePush(payload?.activeTimers);
  void refreshRunningTimerCount();
}

watch(
  () => String(props.activeConversationId || "").trim(),
  () => {
    void refreshRunningTimerCount();
  },
  { immediate: true },
);

watch(
  () => props.chatRightPanelMode,
  (mode) => {
    if (mode === "home") {
      void refreshRunningTimerCount();
    }
  },
);

/** 当前会话的自动化任务：磁贴是谁渲染的不归它管，这里只提供清单。 */
const { homeAutomationTasks } = useHomeAutomation(() => props.activeConversationId);

let unlistenTimerChanged: (() => void) | null = null;
let unlistenTimerRecovered: (() => void) | null = null;
let unlistenRoundFinished: (() => void) | null = null;
let timerPollTimer: ReturnType<typeof window.setInterval> | null = null;

function syncTimerPollTimer() {
  const hasActive = runningTimerCount.value > 0 || homePanelRunningTimers.value.length > 0;
  if (hasActive && timerPollTimer == null && typeof window !== "undefined") {
    timerPollTimer = window.setInterval(() => {
      void refreshRunningTimerCount();
    }, 15000);
  } else if (!hasActive && timerPollTimer != null) {
    window.clearInterval(timerPollTimer);
    timerPollTimer = null;
  }
}

watch(runningTimerCount, () => syncTimerPollTimer());

onMounted(() => {
  unlistenTimerChanged = onTransportNotification("monitor.changed", handleRunningTimerRefreshEvent);
  unlistenRoundFinished = onTransportNotification("chat.roundFinished", () => {
    void refreshRunningTimerCount();
  });
  void refreshTimerActiveSnapshot();
  unlistenTimerRecovered = onTransportRecovered(() => {
    void refreshTimerActiveSnapshot();
    void refreshRunningTimerCount();
  });
  window.addEventListener("easy-call:open-draft-conversation", handleMobileOpenDraftConversationEvent);
});

onBeforeUnmount(() => {
  unlistenTimerChanged?.();
  unlistenTimerChanged = null;
  unlistenRoundFinished?.();
  unlistenRoundFinished = null;
  unlistenTimerRecovered?.();
  unlistenTimerRecovered = null;
  window.removeEventListener("easy-call:open-draft-conversation", handleMobileOpenDraftConversationEvent);
  if (timerPollTimer != null) {
    window.clearInterval(timerPollTimer);
    timerPollTimer = null;
  }
});

// ==================== panes ====================

const panesCleanupFns: Array<() => void> = [];
const {
  leftPaneInLayout, rightPaneInLayout,
  leftPaneOverlay, rightPaneOverlay, leftPaneVisibleWidth, rightPaneVisibleWidth, activePaneResizeSide,
  collapsePreviewSide, collapsePreviewWidth,
  isPaneTransitioning, notifyPaneTransitionStart, notifyPaneTransitionEnd,
  startPaneResize, adjustPaneWidthByKeyboard,
} = useChatPanes({
  chatLayoutRoot, toolReviewPanelOpen: effectiveToolReviewPanelOpen,
  showSideConversationList,
  forceOverlay: mobileView,
  syncViewportMetrics,
  onPaneWidthsChange: (left, right) => emit("sidePanelWidthsChange", { leftWidth: left, rightWidth: right }),
  onPaneWidthsCommit: (left, right) => emit("sidePanelWidthsCommit", { leftWidth: left, rightWidth: right }),
  onPaneCloseRequest: (side) => {
    if (side === "left") {
      emit("sideConversationListVisibleChange", false);
      return;
    }
    emit("toolReviewPanelOpenChange", false);
  },
  onBeforeUnmountCleanup: (fn) => panesCleanupFns.push(fn),
});

// 标题栏里的分界线按下：热区在标题栏，缩放逻辑在这里，接着按同一套跑
watch(
  () => props.paneResizeStart,
  (request) => {
    if (!request) return;
    startPaneResize(request.side, request.event);
  },
);

// --- push 动画：仅 inLayout 时启用，overlay 瞬切；Transition css 由快照驱动，避免 leave 时已置 false 导致误判 ---
const leftPaneLayoutSnapshot = ref(showSideConversationList.value ? leftPaneInLayout.value : false);
const rightPaneLayoutSnapshot = ref(effectiveToolReviewPanelOpen.value ? rightPaneInLayout.value : false);

watch([showSideConversationList, leftPaneInLayout], ([open, inLayout]) => {
  if (open) leftPaneLayoutSnapshot.value = inLayout;
}, { flush: "sync" });

watch([effectiveToolReviewPanelOpen, rightPaneInLayout], ([open, inLayout]) => {
  if (open) rightPaneLayoutSnapshot.value = inLayout;
}, { flush: "sync" });

// 初始化时若已打开，同步一次（appear false 不动画，但需同步快照以便首次关闭能正确判定）
leftPaneLayoutSnapshot.value = showSideConversationList.value ? leftPaneInLayout.value : false;
rightPaneLayoutSnapshot.value = effectiveToolReviewPanelOpen.value ? rightPaneInLayout.value : false;

const leftPaneTransitionCssEnabled = computed(() => leftPaneLayoutSnapshot.value);
const rightPaneTransitionCssEnabled = computed(() => rightPaneLayoutSnapshot.value);
const mobilePaneOpen = computed(() =>
  mobileView && (showSideConversationList.value || effectiveToolReviewPanelOpen.value),
);
/** 手机端顶部悬浮按钮：随聊天内容滑动自动隐藏，向上回看时重新露出。 */
const mobileActionsVisible = ref(true);
watch(userScrollingDown, (isDown) => {
  if (!mobileView || !isDown) return;
  mobileActionsVisible.value = false;
}, { flush: "sync" });
watch(userScrollingUp, (isUp) => {
  if (!mobileView || !isUp) return;
  mobileActionsVisible.value = true;
}, { flush: "sync" });
watch(mobilePaneOpen, (open) => {
  if (!open) mobileActionsVisible.value = true;
});
watch(() => props.activeConversationId, () => {
  mobileActionsVisible.value = true;
});

// css 由快照决定：push 动画，overlay 瞬切；拖拽时 Transition 未激活不受影响；isPaneTransitioning 仅用于锁测量

function handleLeftPaneBeforeTransition() {
  if (!leftPaneLayoutSnapshot.value) return;
  notifyPaneTransitionStart();
}

function handleLeftPaneAfterTransition() {
  if (isPaneTransitioning.value) notifyPaneTransitionEnd();
}

function handleRightPaneBeforeTransition() {
  if (!rightPaneLayoutSnapshot.value) return;
  notifyPaneTransitionStart();
}

function handleRightPaneAfterTransition() {
  if (isPaneTransitioning.value) notifyPaneTransitionEnd();
}

function closeOverlayPanes() {
  if (leftPaneOverlay.value) emit("sideConversationListVisibleChange", false);
  if (rightPaneOverlay.value) emit("toolReviewPanelOpenChange", false);
}

// 打开右侧面板 / 切到 reader / 工作区变化时：无打开文件则自动展开目录；工作区变化时刷新已展开的目录树。
// 覆盖模式（面板浮在内容上）下不主动展开目录，避免遮挡对话主体，由用户自行决定。
watch(
  () => [
    effectiveToolReviewPanelOpen.value,
    props.chatRightPanelMode,
    rightPaneOverlay.value,
    String(props.activeConversationId || "").trim(),
  ] as const,
  ([panelOpen, mode, overlay]) => {
    if (!panelOpen || mode !== "reader" || overlay) return;
    void openChatReaderDirectoryIfEmpty();
  },
);

// ==================== scroll orchestration ====================

const {
  onConversationScroll: handleConversationScrollBase,
  onConversationWheel,
  handleJumpToBottom,
  armProgrammaticScrollPaginationSuppression,
} = useChatScrollOrchestration({
  scrollContainer, chatScrollbarRef: chatScrollbarRef as Ref<{ updateThumb: () => void; hide?: () => void } | null>,
  prepareBottomAlignmentLayout,
  onScroll, scheduleVirtualMeasure,
  alignLatestOwnMessageToTop,
  startFollowBottom,
  resetConversationToBottom: resetVirtualizerAtConversationBottom,
  resolveManualScrollToBottomBehavior,
  olderHistoryCorrectionAllowed,
  props: {
    hasMoreHistory: toRef(props, "hasMoreHistory"), loadingOlderHistory: toRef(props, "loadingOlderHistory"),
    chatting: toRef(props, "chatting"), conversationBusy: conversationInteractionBusy, frozen: toRef(props, "frozen"),
    activeConversationId: toRef(props, "activeConversationId"),
    conversationScrollToBottomRequest: toRef(props, "conversationScrollToBottomRequest"),
    scrollToBottomBehavior: toRef(props, "scrollToBottomBehavior"),
    renderItems: virtualRenderItems,
  },
  emit: { loadOlderHistory: () => emit("loadOlderHistory"), jumpToConversationBottom: () => emit("jumpToConversationBottom") },
});

function handleConversationScroll() {
  handleConversationScrollBase();
  scrollNavigationTick.value += 1;
}

function handleConversationWheelInput(event: WheelEvent) {
  if (event.shiftKey) {
    handleShiftWheel(event);
    return;
  }
  noteWheelScrollIntent();
  onConversationWheel(event);
}

// harness 同语义：滚动键先打断进行中的 smooth，再按正常意图归因；
// 非滚动键不碰意图窗口，避免输入框打字误翻跟随。
const SCROLL_INTENT_KEYS = new Set(["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End", " "]);

function handleConversationKeydownInput(event: KeyboardEvent) {
  if (event.defaultPrevented) return;
  if (!SCROLL_INTENT_KEYS.has(event.key)) return;
  noteKeyboardScrollIntent();
}

// ==================== bottom follow (intent-driven) ====================

const chatContentRoot = ref<HTMLElement | null>(null);
let contentResizeObserver: ResizeObserver | null = null;
let lastChatContentHeight = 0;

// 列表起点相对滚动容器顶部的距离（virtua 的 startMargin）：量出来喂给 Virtualizer，
// 不传的话 scrollToIndex 落点与 findItemIndex 都会少算 chatContentRoot 的上留白。
const { startMargin: virtualStartMargin } = useChatVirtualStartMargin({
  scrollContainer,
  listAnchor: chatHistoryAnchor,
  prefixContainer: chatContentRoot,
});

// 跟随模式下内容尺寸变化（流式增长、气泡变高）时同步贴底。
// virtua 不会在内容增长时自动维持贴底，这里补上；未进入跟随则保持视口不动。
// 另外要求视口确实仍贴着底：补载历史等程序化滚动会把 followBottom 误置真，
// 此时视口停在上方，若照样下拉会把用户从历史位置直接拽到最底。
// 容差取自实测：跟随状态下距底距离基本为 0，偶发瞬态最大 54px。
const PIN_TO_BOTTOM_TOLERANCE_PX = 64;
// 离散插入（引导/队列新气泡）与流式逐字增长的区分线：
// 实测引导气泡单次增高约 67px，自己发言平滑路径单帧最大 11px，流式每 tick 增量更小。
// 超过该线走平滑滚到底（与 own_top/手动回到底部同路），以下走瞬时跟随避免流式滞后。
const PIN_SMOOTH_DISCRETE_DELTA_PX = 40;

function pinChatToBottomWhileFollowing(contentDelta = 0) {
  if (!followBottom.value) return;
  const el = scrollContainer.value;
  if (!el) return;
  const distanceToBottom = el.scrollHeight - (el.scrollTop + el.clientHeight);
  if (distanceToBottom > PIN_TO_BOTTOM_TOLERANCE_PX) return;
  const before = el.scrollTop;
  const targetTop = el.scrollHeight;
  if (contentDelta > PIN_SMOOTH_DISCRETE_DELTA_PX) {
    // 离散插入：平滑滚到底；同时强制刷新滚动条 extent，否则 300ms 缓存过期时 thumb 会跳一下。
    // harness 同语义：起飞前登记 animating target，到岸由 onScroll 按贴底阈值清掉；
    // reduced-motion 下走瞬时定位，不登记动画。
    const reduceMotion = prefersReducedMotionTimeline.value
      || (typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches);
    if (reduceMotion) {
      el.scrollTop = el.scrollHeight;
      chatScrollbarRef.value?.updateThumb(true);
    } else {
      setFollowAnimating(targetTop);
      el.scrollTo({ top: targetTop, behavior: "smooth" });
      chatScrollbarRef.value?.updateThumb(true);
    }
  } else {
    el.scrollTop = el.scrollHeight;
    chatScrollbarRef.value?.updateThumb();
  }
  if (Math.abs(el.scrollTop - before) > 1 || contentDelta > PIN_SMOOTH_DISCRETE_DELTA_PX) {
    probeChatScroll("跟随贴底", {
      before: Math.round(before),
      after: Math.round(el.scrollTop),
      scrollHeight: el.scrollHeight,
      clientHeight: el.clientHeight,
    });
  }
}

watch(chatContentRoot, (el, _prev, onCleanup) => {
  contentResizeObserver?.disconnect();
  contentResizeObserver = null;
  lastChatContentHeight = 0;
  if (!el || typeof ResizeObserver === "undefined") return;
  contentResizeObserver = new ResizeObserver(() => {
    const height = el.offsetHeight;
    const contentDelta = lastChatContentHeight > 0 ? height - lastChatContentHeight : 0;
    lastChatContentHeight = height;
    if (contentDelta > 0) pinChatToBottomWhileFollowing(contentDelta);
    scrollNavigationTick.value += 1;
  });
  contentResizeObserver.observe(el);
  onCleanup(() => {
    contentResizeObserver?.disconnect();
    contentResizeObserver = null;
    lastChatContentHeight = 0;
  });
});

// 手动「回到底部」的滚动行为：距底部在当前可视轮次 VIRTUAL_SMOOTH_DISTANCE 个以内走平滑，否则瞬移
// 这里必须用轮次容器数，和 currentFirstVisibleVirtualIndex() 同一单位；
// 拿 virtualRenderItems.length（消息项数）去比会永远超出阈值，退化成一律瞬移。
function resolveManualScrollToBottomBehavior(): "auto" | "smooth" {
  const len = turnContainers.value.length;
  return len > 0 && resolveVirtualSmooth(len - 1, "smooth") ? "smooth" : "auto";
}

// 「回到底部」是显式贴底意图：进入跟随后再执行定位滚动
function handleJumpToBottomWithFollow() {
  startFollowBottom();
  handleJumpToBottom(resolveManualScrollToBottomBehavior());
}

// 回到底部圆钮：离底就出现
const jumpToBottomButtonVisible = computed(() =>
  !atConversationBottom.value
  && !timelinePanelOpen.value
  && !timelineFloatPanelVisible.value
  && displayedSessionRow.value === "top",
);

function scrollToUserMessageTarget(target: { index: number; item: ChatRenderItem }) {
  if (!target) return;
  armProgrammaticScrollPaginationSuppression();
  scheduleVirtualMeasure();
  scrollVirtualizerToIndex(target.index, { align: "start", behavior: "smooth" });
  void nextTick(() => {
    chatScrollbarRef.value?.updateThumb();
    scrollNavigationTick.value += 1;
  });
}

function requestOlderHistoryBeforePreviousUserJump(target: { index: number; item: ChatRenderItem }): boolean {
  if (!props.hasMoreHistory) return false;
  pendingPreviousUserMessageJumpId.value = String(target.item.id || "").trim();
  if (!props.loadingOlderHistory) {
    emit("loadOlderHistory");
  }
  return true;
}

async function continuePendingPreviousUserMessageJump() {
  const pendingId = String(pendingPreviousUserMessageJumpId.value || "").trim();
  if (!pendingId || props.loadingOlderHistory) return;
  await nextTick();
  const index = virtualRenderItems.value.findIndex((item) => String(item.id || "").trim() === pendingId);
  if (index < 0) {
    pendingPreviousUserMessageJumpId.value = "";
    return;
  }
  const item = virtualRenderItems.value[index];
  if (!isPreviousUserMessageJumpItem(item)) {
    pendingPreviousUserMessageJumpId.value = "";
    return;
  }
  const target = { index, item };
  if (props.hasMoreHistory && countPreviousUserMessageJumpItemsBeforeIndex(index) < 1) {
    requestOlderHistoryBeforePreviousUserJump(target);
    return;
  }
  pendingPreviousUserMessageJumpId.value = "";
  scrollToUserMessageTarget(target);
}

function handleJumpToPreviousUserMessage() {
  const target = previousUserMessageJumpTarget.value;
  if (!target) return;
  if (props.hasMoreHistory && previousUserMessageJumpTargets.value.length < 2) {
    requestOlderHistoryBeforePreviousUserJump(target);
    return;
  }
  scrollToUserMessageTarget(target);
}

function handleJumpToNextUserMessage() {
  const target = nextUserMessageJumpTarget.value;
  if (!target) return;
  scrollToUserMessageTarget(target);
}

watch(
  () => props.loadingOlderHistory,
  (loading, wasLoading) => {
    if (loading || !wasLoading) return;
    void continuePendingPreviousUserMessageJump();
    void continuePendingChapterJump();
  },
);

watch(
  () => props.activeConversationId,
  () => {
    pendingPreviousUserMessageJumpId.value = "";
  },
);

// ==================== image preview ====================

const {
  imagePreviewOpen, imagePreviewDataUrl, imagePreviewLocalPath, imagePreviewZoom, imagePreviewRotation,
  IMAGE_PREVIEW_MIN_ZOOM, IMAGE_PREVIEW_MAX_ZOOM,
  previewOffsetX, previewOffsetY, previewDragging,
  zoomInPreview, zoomOutPreview, resetPreviewZoom, rotatePreviewClockwise,
  onPreviewWheel, openImagePreview, closeImagePreview,
  onPreviewPointerDown, onPreviewPointerMove, onPreviewPointerUp,
} = useChatImagePreview();

const imagePreviewCopyStatus = ref<string>('idle');
const imagePreviewSaveStatus = ref<string>('idle');

async function handleCopyLocalImage(path: string) {
  imagePreviewCopyStatus.value = 'doing';
  try {
    const copied = await copyTransportChatImageToClipboard(path, imagePreviewDataUrl.value);
    if (!copied) {
      showTransientNotice(t("chat.copyFailed"), "error");
    }
  } catch (error) {
    console.warn('[预览] 复制图片失败', error);
    showTransientNotice(t("chat.copyFailed"), "error");
  } finally {
    imagePreviewCopyStatus.value = 'idle';
  }
}

async function handleSaveLocalImage(path: string) {
  imagePreviewSaveStatus.value = 'doing';
  try {
    await saveTransportChatImageAs(path);
  } catch (error) {
    console.warn('[预览] 保存图片失败', error);
  } finally {
    imagePreviewSaveStatus.value = 'idle';
  }
}

// ==================== conversation actions ====================

function openCodeReviewDialog() {
  clearNativeTextSelection();
  codeReviewErrorText.value = "";
  launchPanel.value = readLaunchPanel();
  codeReviewDialogOpen.value = true;
}
function closeCodeReviewDialog() {
  if (toolReviewSubmittingBatchKey.value) return;
  codeReviewDialogOpen.value = false;
  codeReviewErrorText.value = "";
}
const codeReviewCommitSourceKey = computed(() =>
  `${String(props.activeConversationId || "").trim()}\n${String(effectiveSessionRootPath.value || "").trim()}`,
);
let codeReviewCommitRequestSeq = 0;

watch(codeReviewCommitSourceKey, () => {
  codeReviewCommitRequestSeq += 1;
  commitOptions.value = [];
  commitTotal.value = 0;
  commitPage.value = 1;
  commitOptionsLoading.value = false;
});

async function loadCodeReviewCommitOptions(page = 1) {
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId) return;
  const requestSeq = codeReviewCommitRequestSeq + 1;
  codeReviewCommitRequestSeq = requestSeq;
  const requestKey = codeReviewCommitSourceKey.value;
  commitOptionsLoading.value = true;
  try {
    const result = await listToolReviewCommitOptions(conversationId, page, commitPageSize.value);
    if (requestSeq !== codeReviewCommitRequestSeq || requestKey !== codeReviewCommitSourceKey.value) return;
    commitOptions.value = Array.isArray(result.commits) ? result.commits : [];
    commitTotal.value = Number(result.total || 0);
    commitPage.value = Number(result.page || page);
    commitPageSize.value = Number(result.pageSize || commitPageSize.value);
    codeReviewErrorText.value = "";
  } catch (error) {
    if (requestSeq !== codeReviewCommitRequestSeq || requestKey !== codeReviewCommitSourceKey.value) return;
    commitOptions.value = [];
    codeReviewErrorText.value = t("chat.readCommitFailed");
    console.error("[代码审查] 读取 commit 失败", error);
  } finally {
    if (requestSeq === codeReviewCommitRequestSeq) {
      commitOptionsLoading.value = false;
    }
  }
}
async function handleSubmitCodeReview(input: { scope: ToolReviewCodeReviewScope; target?: string; agentId: string; apiConfigId?: string }) {
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId || toolReviewSubmittingBatchKey.value) return;
  codeReviewErrorText.value = "";
  const report = await submitToolReviewCode({
    conversationId,
    scope: input.scope,
    target: String(input.target || "").trim() || undefined,
    agentId: String(input.agentId || "").trim() || undefined,
    apiConfigId: String(input.apiConfigId || "").trim() || undefined,
  });
  if (!report) {
    codeReviewErrorText.value = t("chat.startCodeReviewFailed");
    return;
  }
  codeReviewDialogOpen.value = false;
}
/** 合卡对话框的「自定义委托」分支：只把请求发出去，结果由 finishLaunchDelegate 收口 */
function handleLaunchDelegate(input: { agentId: string; goal: string; apiConfigId?: string }) {
  if (launchDelegating.value) return;
  codeReviewErrorText.value = "";
  launchDelegating.value = true;
  emit("selectionActionDelegate", {
    count: 0,
    messageIds: [],
    blocks: [],
    conversationId: String(props.activeConversationId || "").trim() || undefined,
    agentId: String(input.agentId || "").trim(),
    presetId: "custom",
    why: "",
    goal: String(input.goal || "").trim(),
    todo: "",
    apiConfigId: String(input.apiConfigId || "").trim() || undefined,
  });
}
/** 委托提交结果收口：成功关闭卡片并记入最近目标，失败保留已填内容并在卡片内报错 */
function finishLaunchDelegate(ok: boolean) {
  if (!launchDelegating.value) return;
  launchDelegating.value = false;
  if (!ok) {
    codeReviewErrorText.value = t("chat.startDelegateFailed");
    return;
  }
  launchDialogRef.value?.rememberCurrentDelegateGoal();
  codeReviewDialogOpen.value = false;
}
/** 运行监控胶囊点击：按当前在跑的类型分流。只跑委托/任务时打开对应页面；
 *  只跑后台终端、或多种混合时打开主页卡片墙（即预览）。 */
function openRunSummaryPanel() {
  const delegateRunningCount = delegateStatuses.value.filter((delegate) => {
    const status = String(delegate.status || "").trim();
    return delegate.active && (status === "running" || status === "delivered");
  }).length;
  const timerRunning = Number(runningTimerCount.value) > 0;
  const shellRunning = Number(runningShellCount.value) > 0;
  const kindCount = [delegateRunningCount > 0, timerRunning, shellRunning].filter(Boolean).length;
  if (kindCount === 1 && delegateRunningCount > 0) {
    openMonitorTabFromHome("delegate");
    return;
  }
  if (kindCount === 1 && timerRunning) {
    openMonitorTabFromHome("timers");
    return;
  }
  selectChatRightPanelMode("home");
}

async function openActiveConversationInBrowser() {
  const conversationId = String(props.activeConversationId || "").trim();
  if (!conversationId || props.systemNotificationMode) return;
  try {
    const info = await invokeTauri<WebAccessInfo>("transport.accessInfo", {
      input: { forceRefresh: false },
    });
    const localUrl = String(info?.localUrl || "").trim();
    if (!info?.enabled) {
      throw new Error(t("config.networkAccess.disabled"));
    }
    if (!info?.running || !localUrl) {
      throw new Error(t("config.networkAccess.statusUnavailable"));
    }
    const url = new URL(localUrl);
    url.searchParams.set("conversationId", conversationId);
    await openTransportExternalUrl(url.toString());
    linkOpenErrorText.value = "";
  } catch (error) {
    linkOpenErrorText.value = t("status.openLinkFailed", { err: String(error) });
  }
}

/** 分支确认弹窗：非空表示这一次发送被拦住，等用户选「继续对话」或「不发送」 */
const branchGuardPrompt = ref<{ repoBranch: string; recordedBranch: string } | null>(null);

// 切换到历史页时，取消仍在等待分支检查或确认的本机发送，不消费草稿。
let sendScope = 0;
watch([qqSendBlocked, () => props.activeConversationId], () => {
  sendScope++;
  branchGuardPrompt.value = null;
}, { flush: "sync" });

async function handleSendChat() {
  if (qqSendBlocked.value) return;
  const scope = sendScope;
  // 发送前主动回读工作目录分支：不一致就拦住这一次发送，先让用户确认
  const check: BranchGuardCheck = props.checkBranchBeforeSend
    ? await props.checkBranchBeforeSend()
    : { kind: "ok" };
  if (scope !== sendScope || qqSendBlocked.value) return;
  if (check.kind === "prompt") {
    branchGuardPrompt.value = { repoBranch: check.repoBranch, recordedBranch: check.recordedBranch };
    return;
  }
  performSendChat();
}

/** 「继续对话」：先复写会话记录，再照常发送 */
function handleBranchGuardConfirm() {
  if (!branchGuardPrompt.value || qqSendBlocked.value) return;
  branchGuardPrompt.value = null;
  props.acceptBranchGuardPrompt?.();
  performSendChat();
}

/** 「不发送」：什么都不做，草稿留在输入框里，下次再点发送还会再问 */
function handleBranchGuardCancel() {
  branchGuardPrompt.value = null;
}

function performSendChat() {
  const conversationId = String(props.activeConversationId || "").trim();
  // 用户按下回车/点发送即视为转正：前端立刻隐藏草稿选择卡，不等后端水位线。
  if (conversationId && activeConversationIsDraft.value) {
    locallyPromotedConversationId.value = conversationId;
  }
  const extraTextBlocks = [
    ...attachedIdeContextReferences.value.map((item) => String(item.textBlock || "").trim()),
    ...buildKanbanIssueReferenceBlocks(),
    ...buildSlashCommandBlocks(),
  ].filter(Boolean);
  // 用户直接发言等于放弃护航建议：走到这一步才算真的发送，分支守卫拦下的那次不清。
  emit("dismissWheelchairSuggestion");
  emit("sendChat", extraTextBlocks.length > 0 ? { extraTextBlocks } : undefined);
  clearAttachedIdeContextReferences();
  clearKanbanIssueReferences();
  clearSlashCommands();
}
/** 会话搜索页：由侧栏底部搜索按钮打开，覆盖在中间栏之上，不卸载聊天区。 */
const conversationSearchOpen = ref(false);
const conversationSearchNotice = ref("");

const conversationSearchConversations = computed(() => (
  props.conversationItems || props.unarchivedConversationItems || []
));

const conversationSearchAgentOptions = computed(() => {
  const items = conversationSearchConversations.value;
  const seen = new Map<string, string>();
  for (const item of items) {
    const id = String(item.agentId || "").trim();
    if (!id || seen.has(id)) continue;
    seen.set(id, String(props.personaNameMap?.[id] || "").trim() || id);
  }
  return Array.from(seen.entries()).map(([id, name]) => ({ id, name }));
});

const conversationSearchWorkspaceOptions = computed(() => {
  const items = conversationSearchConversations.value;
  const seen = new Map<string, string>();
  for (const item of items) {
    const path = String(item.workspaceRootPath || "").trim();
    if (!path || seen.has(path)) continue;
    const label = String(item.workspaceLabel || "").trim()
      || path.split(/[\\/]/).filter(Boolean).pop()
      || path;
    seen.set(path, label);
  }
  return Array.from(seen.entries()).map(([path, label]) => ({ path, label }));
});


function openConversationSearch() {
  conversationSearchNotice.value = "";
  conversationSearchOpen.value = true;
}

function closeConversationSearch() {
  conversationSearchNotice.value = "";
  conversationSearchOpen.value = false;
}

// 任何路径切会话都要收起搜索覆盖页：侧栏直选、批量归档、外部切换都走 activeConversationId 兜底。
watch(() => props.activeConversationId, () => {
  if (conversationSearchOpen.value) closeConversationSearch();
});

function handleConversationSearchSelect(selection: ConversationSearchSelection) {
  const target = resolveConversationSearchTarget(selection, conversationSearchConversations.value);
  if (!target) {
    conversationSearchNotice.value = t("chat.conversationSearchPanel.conversationMissing");
    return;
  }
  closeConversationSearch();
  emit("switchConversation", target);
}

function handleConversationListSelect(payload: { conversationId: string; kind?: "local_unarchived" | "remote_im_contact" | "acp_session"; remoteContactId?: string }) {
  const id = String(payload?.conversationId || "").trim();
  if (!id) return;
  if (id === String(props.activeConversationId || "").trim()) {
    if (leftPaneOverlay.value) emit("sideConversationListVisibleChange", false);
    return;
  }
  const target = (props.conversationItems || props.unarchivedConversationItems).find((item) => String(item.conversationId || "").trim() === id);
  closeConversationSearch();
  emit("switchConversation", { conversationId: id, kind: payload?.kind || target?.kind, remoteContactId: String(payload?.remoteContactId || target?.remoteContactId || "").trim() || undefined });
  if (leftPaneOverlay.value) {
    emit("sideConversationListVisibleChange", false);
  }
}
function handleConversationRename(payload: { conversationId: string; title: string }) {
  const id = String(payload?.conversationId || "").trim();
  if (id) emit("renameConversation", { conversationId: id, title: String(payload?.title || "").trim() });
}
function handleConversationArchive(id: string) { emit("archiveConversation", String(id || "").trim()); }

/** 快捷键：在当前会话列表里跳到上/下一个会话。 */
function switchAdjacentConversation(direction: 1 | -1) {
  const items = props.conversationItems || props.unarchivedConversationItems || [];
  if (items.length === 0) return;
  const currentId = String(props.activeConversationId || "").trim();
  const currentIndex = items.findIndex((item) => String(item.conversationId || "").trim() === currentId);
  if (currentIndex < 0) return;
  const target = items[currentIndex + direction];
  if (!target) return;
  emit("switchConversation", {
    conversationId: String(target.conversationId || "").trim(),
    kind: target.kind,
    remoteContactId: String(target.remoteContactId || "").trim() || undefined,
  });
}
function handleConversationExport(id: string) { emit("exportConversation", String(id || "").trim()); }
function handleConversationBranch(id: string) { emit("branchConversation", String(id || "").trim()); }
function handleConversationDelete(id: string) { emit("deleteConversation", String(id || "").trim()); }
function handleBatchArchiveCompleted(payload: { archivedConversationIds: string[]; activeConversationId?: string }) {
  const currentId = String(props.activeConversationId || "").trim();
  if (!currentId || !payload.archivedConversationIds.includes(currentId)) return;
  const nextId = String(payload.activeConversationId || "").trim();
  if (!nextId || nextId === currentId) return;
  closeConversationSearch();
  emit("switchConversation", { conversationId: nextId, kind: "local_unarchived" });
}
function handleRebindConversationRecipient() {
  const option = repairRecipientSelectedOption.value;
  const conversationId = String(props.activeConversationId || "").trim();
  const agentId = String(option?.agentId || repairRecipientAgentId.value || "").trim();
  if (!conversationId || !agentId) return;
  emit("rebindConversationRecipient", { conversationId, agentId });
}

// 「当前项目」分组只允许在 VS Code 侧边栏显示：
// 宿主为 VS Code 时跟随扩展注入的 workspaceRoots（当前打开的项目），
// 与会话工作区（currentWorkspaceRootPath）无关。
// 工作树感知：host 若打开的是 .pai/.worktree/{id}，回溯到项目根再做分组。
const currentProjectWorkspaceRoot = computed<string>(() => {
  if (!isVscodeHost()) return "";
  try {
    const hostRoot = getTransportHostContext().workspaceRoots[0];
    const raw = String(hostRoot?.path || "").trim();
    if (!raw) return "";
    return canonicalWorkspaceRootForComparison(raw);
  } catch {
    return "";
  }
});

const conversationDisplaySections = computed<ConversationSection[]>(() => {
  const sections = buildConversationSections(props.conversationItems || props.unarchivedConversationItems || [], {
    tab: props.chatLeftPanelMode,
    titles: {
      recent: t("chat.recentConversations"),
      pinned: t("chat.systemNotifications"),
      other: t("chat.otherConversations"),
      defaultWorkspace: t("chat.defaultWorkspace"),
      currentProject: t("chat.currentProject"),
      unknownPersona: t("chat.unknownPersona"),
    },
    locale: locale.value,
    currentWorkspaceRootPath: currentProjectWorkspaceRoot.value,
    activeConversationId: props.activeConversationId,
  });
  // Shift+滚轮跳过「最近会话」区：其中的会话在工作区/频道区会重复出现，
  // 滚动时同一会话滚两遍，顺序对不上列表直觉。
  return sections.filter((section) => section.key !== "recent");
});

// 草稿下拉唯一真相源：持久化 recent + 侧边栏全量分组，去重合并纯函数，永久只增不减
const draftWorkspaceOptions = computed<Array<{ id: string; name: string; path: string; access: "approval" | "full_access" }>>(() => {
  const allItems = (props.conversationItems || props.unarchivedConversationItems || []) as ChatConversationOverviewItem[];
  const sidebarPaths = buildWorkspaceConversationSections(allItems, { defaultWorkspaceTitle: t("chat.defaultWorkspace"), locale: locale.value }).map((s) => String(s.workspaceRootPath || "").trim()).filter(Boolean);
  const merged = [...recentWorkspacePaths.value, ...sidebarPaths];
  const deduped = new Map<string, { id: string; name: string; path: string; access: "approval" | "full_access" }>();
  for (const rawPath of merged) {
    const path = stripExtendedPathPrefix(String(rawPath || "").trim()).replace(/\/+$/, "");
    if (!path) continue;
    const key = normalizeWorkspacePathKey(path);
    if (!key || deduped.has(key)) continue;
    deduped.set(key, { id: `conversation-workspace-${key}`, name: defaultWorkspaceNameFromPath(path) || path, path, access: "approval" });
  }
  return Array.from(deduped.values());
});

async function handleDraftWorkspaceSave(workspaces: ShellWorkspace[], autonomousMode: boolean, workMode: ShellWorkMode, branch?: string, worktreePath?: string) {
  if (!props.saveDraftWorkspaces) return;
  await props.saveDraftWorkspaces(workspaces, autonomousMode, workMode, branch, worktreePath);
}

async function handleDraftWorkspaceSaveLegacy(payload: { path: string; name: string; access: ShellWorkspace["access"]; workMode: ShellWorkMode }) {
  if (!props.saveDraftWorkspaces) return;
  await props.saveDraftWorkspaces([{ id: `conversation-workspace-${Date.now().toString(36)}`, name: payload.name, path: payload.path, level: "main", access: payload.access, builtIn: false }], Boolean(props.currentWorkspaceAutonomousMode), payload.workMode);
}

// ==================== 悬浮条工作区面板（上拉面板，替代独立弹窗） ====================
type WorkspacePermissionTier = "approval" | "read_only" | "full_access" | "autonomous";

const WORKSPACE_PERMISSION_LABEL_KEYS: Record<WorkspacePermissionTier, string> = {
  read_only: "chat.workspaceStatusPermissionReadOnly",
  approval: "chat.workspaceStatusPermissionApproval",
  full_access: "chat.workspaceStatusPermissionWorkspace",
  autonomous: "chat.workspaceStatusPermissionAutonomous",
};

const WORKSPACE_PERMISSION_ICONS: Record<WorkspacePermissionTier, "eye" | "shield-question" | "shield-check" | "shield-off"> = {
  read_only: "eye",
  approval: "shield-question",
  full_access: "shield-check",
  autonomous: "shield-off",
};

const workspacePanelMainPath = ref("");
const workspacePanelSecondaryPaths = ref<string[]>([]);
const workspacePanelWorkMode = ref<ShellWorkMode>("directory");
const workspacePanelBranch = ref("");
const workspacePanelWorktreePath = ref("");
const workspacePanelSaving = ref(false);
/** 本轮待保存的改动：只在这一个对象里累积，回执到达前不改面板显示 */
type WorkspacePanelPending = {
  mainPath?: string;
  secondaryPaths?: string[];
  workMode?: ShellWorkMode;
  branch?: string;
  worktreePath?: string;
};
let workspacePanelPending: WorkspacePanelPending = {};

function workspacePanelEffectiveState() {
  const pending = workspacePanelPending;
  return {
    mainPath: pending.mainPath !== undefined ? pending.mainPath : workspacePanelMainPath.value,
    secondaryPaths: pending.secondaryPaths !== undefined ? pending.secondaryPaths : workspacePanelSecondaryPaths.value,
    workMode: pending.workMode !== undefined ? pending.workMode : workspacePanelWorkMode.value,
    branch: pending.branch !== undefined ? pending.branch : workspacePanelBranch.value,
    worktreePath: pending.worktreePath !== undefined ? pending.worktreePath : workspacePanelWorktreePath.value,
  };
}

const workspacePermissionTiers = computed<WorkspacePermissionTier[]>(() =>
  activeConversationIsRemoteContact.value
    ? ["read_only", "full_access"]
    : ["approval", "full_access", "autonomous"],
);

function propsWorkspaceMainPath(): string {
  const list = Array.isArray(props.workspaces) ? props.workspaces : [];
  const main = list.find((item) => item.level === "main");
  return stripExtendedPathPrefix(String(main?.path || props.currentWorkspaceRootPath || "").trim());
}

function propsWorkspaceSecondaryPaths(): string[] {
  const list = Array.isArray(props.workspaces) ? props.workspaces : [];
  return list
    .filter((item) => item.level === "secondary")
    .map((item) => stripExtendedPathPrefix(String(item.path || "").trim()))
    .filter(Boolean);
}

function syncWorkspacePanelFromProps() {
  workspacePanelMainPath.value = propsWorkspaceMainPath();
  workspacePanelSecondaryPaths.value = propsWorkspaceSecondaryPaths();
  workspacePanelWorkMode.value = props.currentWorkspaceWorkMode === "worktree" ? "worktree" : "directory";
  workspacePanelBranch.value = String(props.currentWorkspaceBranch || "").trim();
  workspacePanelWorktreePath.value = String(props.currentWorkspaceWorktreePath || "").trim();
}

watch(
  () => [
    props.workspaces,
    props.currentWorkspaceRootPath,
    props.currentWorkspaceWorkMode,
    props.currentWorkspaceBranch,
    props.currentWorkspaceWorktreePath,
  ] as const,
  syncWorkspacePanelFromProps,
  { immediate: true, deep: true },
);

/** 当前生效的统一权限档（与胶囊左段三档一一对应，无限制时底层仍按工作区内存） */
function resolveCurrentWorkspaceAccess(): ShellWorkspace["access"] {
  const kind = currentWorkspacePermissionKind.value;
  if (kind === "read_only") return "read_only";
  if (kind === "full_access" || kind === "autonomous") return "full_access";
  return "approval";
}

function workspaceNameForPath(path: string): string {
  const normalized = stripExtendedPathPrefix(String(path || "").trim());
  const matched = draftWorkspaceOptions.value.find(
    (option) => normalizeWorkspacePathKey(option.path) === normalizeWorkspacePathKey(normalized),
  );
  return matched?.name || defaultWorkspaceNameFromPath(normalized) || normalized;
}

function buildWorkspaceSnapshot(
  access: ShellWorkspace["access"],
  mainPath: string,
  secondaryPaths: string[],
): ShellWorkspace[] {
  const normalizedMain = stripExtendedPathPrefix(String(mainPath || "").trim());
  const items: ShellWorkspace[] = [];
  if (normalizedMain) {
    items.push({
      id: `conversation-workspace-main-${Date.now().toString(36)}`,
      name: workspaceNameForPath(normalizedMain),
      path: normalizedMain,
      level: "main",
      access,
      builtIn: false,
    });
  }
  const seen = new Set<string>([normalizedMain.toLowerCase()]);
  for (const rawPath of secondaryPaths) {
    const path = stripExtendedPathPrefix(String(rawPath || "").trim());
    if (!path) continue;
    const key = path.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    items.push({
      id: `conversation-workspace-sec-${key}`,
      name: workspaceNameForPath(path),
      path,
      level: "secondary",
      access,
      builtIn: false,
    });
  }
  return items;
}

let workspacePanelSaveScheduled = false;
let workspacePanelSaveChain: Promise<void> = Promise.resolve();

/** 面板内的多点联动事件（选工作树会连发 3 个事件）合并成一次保存，回执到达前保持 loading */
function queueWorkspacePanelSave() {
  if (!props.saveDraftWorkspaces) return;
  if (workspacePanelSaveScheduled) return;
  workspacePanelSaveScheduled = true;
  void Promise.resolve().then(() => {
    workspacePanelSaveScheduled = false;
    workspacePanelSaveChain = workspacePanelSaveChain
      .then(async () => {
        const save = props.saveDraftWorkspaces;
        if (!save) return;
        const state = workspacePanelEffectiveState();
        workspacePanelPending = {};
        const access = resolveCurrentWorkspaceAccess();
        const workspaces = buildWorkspaceSnapshot(access, state.mainPath, state.secondaryPaths);
        workspacePanelSaving.value = true;
        try {
          await save(
            workspaces,
            Boolean(props.currentWorkspaceAutonomousMode),
            state.workMode,
            state.workMode === "worktree" ? state.branch : "",
            state.workMode === "worktree" ? state.worktreePath : "",
          );
        } finally {
          workspacePanelSaving.value = false;
        }
      })
      .catch((error) => {
        console.warn("[工作区] 保存会话工作区失败", error);
      });
  });
}

function handleWorkspacePanelMainPath(path: string) {
  const normalized = stripExtendedPathPrefix(String(path || "").trim());
  if (normalized) pushRecentWorkspacePath(normalized);
  workspacePanelPending = {
    ...workspacePanelPending,
    mainPath: normalized,
    workMode: "directory",
    branch: "",
    worktreePath: "",
  };
  queueWorkspacePanelSave();
}

function handleWorkspacePanelWorkMode(mode: ShellWorkMode) {
  workspacePanelPending = {
    ...workspacePanelPending,
    workMode: mode === "worktree" ? "worktree" : "directory",
  };
  queueWorkspacePanelSave();
}

function handleWorkspacePanelBranch(branch: string) {
  const normalized = String(branch || "").trim();
  const state = workspacePanelEffectiveState();
  if (state.branch === normalized) return;
  workspacePanelPending = { ...workspacePanelPending, branch: normalized };
  // 目录模式的分支记录由切分支时的同步逻辑接管；只有工作树模式才需要落进会话记录。
  // 打开面板时的初始分支探测不改记录，避免一展开就触发保存。
  if (state.workMode === "worktree") queueWorkspacePanelSave();
}

function handleWorkspacePanelWorktreePath(payload: { worktreePath: string; branch: string; isMain: boolean }) {
  workspacePanelPending = {
    ...workspacePanelPending,
    workMode: payload.isMain ? "directory" : "worktree",
    worktreePath: payload.isMain ? "" : String(payload.worktreePath || "").trim(),
    branch: String(payload.branch || "").trim(),
  };
  queueWorkspacePanelSave();
}

function handleWorkspacePanelAddSecondary(path: string) {
  const normalized = stripExtendedPathPrefix(String(path || "").trim());
  if (!normalized) return;
  const key = normalized.toLowerCase();
  const state = workspacePanelEffectiveState();
  if (state.mainPath.trim().toLowerCase() === key) return;
  if (state.secondaryPaths.some((item) => item.toLowerCase() === key)) return;
  pushRecentWorkspacePath(normalized);
  workspacePanelPending = {
    ...workspacePanelPending,
    secondaryPaths: [...state.secondaryPaths, normalized],
  };
  queueWorkspacePanelSave();
}

function handleWorkspacePanelRemoveSecondary(path: string) {
  const key = String(path || "").trim().toLowerCase();
  if (!key) return;
  const state = workspacePanelEffectiveState();
  workspacePanelPending = {
    ...workspacePanelPending,
    secondaryPaths: state.secondaryPaths.filter((item) => item.toLowerCase() !== key),
  };
  queueWorkspacePanelSave();
}

function handleWorkspacePanelAccessChange(access: ShellWorkspace["access"]) {
  handleWorkspacePermissionChange(access);
}

function handleWorkspacePanelAutonomousChange(autonomous: boolean) {
  if (autonomous) {
    handleWorkspacePermissionChange("autonomous");
  }
}

function handleWorkspacePermissionChange(tier: WorkspacePermissionTier) {
  const save = props.saveDraftWorkspaces;
  if (!save) return;
  const autonomous = tier === "autonomous";
  const access: ShellWorkspace["access"] = tier === "read_only"
    ? "read_only"
    : (tier === "full_access" || autonomous)
      ? "full_access"
      : "approval";
  const workspaces = buildWorkspaceSnapshot(access, propsWorkspaceMainPath(), propsWorkspaceSecondaryPaths());
  const workMode: ShellWorkMode = props.currentWorkspaceWorkMode === "worktree" ? "worktree" : "directory";
  const branch = workMode === "worktree" ? String(props.currentWorkspaceBranch || "").trim() : "";
  const worktreePath = workMode === "worktree" ? String(props.currentWorkspaceWorktreePath || "").trim() : "";
  void save(workspaces, autonomous, workMode, branch, worktreePath).catch((error) => {
    console.warn("[工作区] 切换权限档失败", error);
  });
}

function handleShiftWheel(event: WheelEvent) {
  if (!event.shiftKey) return;
  event.preventDefault();
  const sections = conversationDisplaySections.value;
  const orderedItems = sections.flatMap((section) => section.items);
  if (orderedItems.length === 0) return;
  const currentId = String(props.activeConversationId || "").trim();
  const currentIndex = orderedItems.findIndex((item) => String(item.conversationId || "").trim() === currentId);
  if (currentIndex < 0) return;
  const direction = event.deltaY > 0 ? 1 : -1;
  const target = orderedItems[currentIndex + direction];
  if (!target) return;
  emit("switchConversation", {
    conversationId: String(target.conversationId || "").trim(),
    kind: target.kind,
    remoteContactId: String(target.remoteContactId || "").trim() || undefined,
  });
}

// ==================== link / copy ====================

async function openChatMessageImagePreview(payload: {
  mime?: string;
  bytesBase64?: string;
  dataUrl?: string;
  localPath?: string;
  src?: string;
  alt?: string;
}) {
  const mime = String(payload?.mime || "").trim() || "image/png";
  const dataUrl = String(payload?.dataUrl || payload?.src || "").trim();
  const bytesBase64 = String(payload?.bytesBase64 || "").trim();
  const localPath = String(payload?.localPath || "").trim();
  if (dataUrl) {
    openImagePreview({ mime, dataUrl, localPath });
    return;
  }
  if (bytesBase64) {
    openImagePreview({ mime, bytesBase64, localPath });
    return;
  }
  if (localPath) {
    if (isAssistantSpacePath(localPath)) {
      try {
        const result = await readTransportChatImage({ path: localPath, mime, original: true });
        const originalDataUrl = String(result?.dataUrl || "").trim();
        if (originalDataUrl) {
          openImagePreview({ mime: result?.mime || mime, dataUrl: originalDataUrl, localPath });
        }
      } catch (error) {
        console.warn("[预览] Assistant Space 图片原图加载失败", { path: localPath, error });
      }
      return;
    }
    openImagePreview({ mime, dataUrl: resolveLocalFileUrl(localPath), localPath });
  }
}

/**
 * 输入卡里的待发图片缩略图：只有 512px 预览，放大要用磁盘上那份原图。
 * 读不到原图（文件被挪走/宿主读不了）时回退到缩略图本身，别让点击没反应。
 */
async function openComposerAttachmentImagePreview(payload: {
  mime?: string;
  dataUrl?: string;
  localPath?: string;
}) {
  const mime = String(payload?.mime || "").trim() || "image/png";
  const localPath = String(payload?.localPath || "").trim();
  const dataUrl = String(payload?.dataUrl || "").trim();
  if (localPath) {
    try {
      const result = await readTransportChatImage({ path: localPath, mime, original: true });
      const originalDataUrl = String(result?.dataUrl || "").trim();
      if (originalDataUrl) {
        openImagePreview({ mime: result?.mime || mime, dataUrl: originalDataUrl, localPath });
        return;
      }
    } catch (error) {
      console.warn("[预览] 待发附件原图加载失败，回退缩略图", { path: localPath, error });
    }
  }
  if (dataUrl) {
    openImagePreview({ mime, dataUrl, localPath });
  }
}

async function handleAssistantLinkClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  const localImage = target?.closest("[data-local-image-path]") as HTMLElement | null;
  if (localImage) {
    const rawPath = localImage.getAttribute("data-local-image-path") || "";
    let path = normalizeLocalLinkHref(rawPath);
    if (!path) return;
    if (!isAssistantSpacePath(path) && !isAbsoluteLocalPath(path)) {
      const root = String(props.currentWorkspaceRootPath || "").trim().replace(/\\/g, "/").replace(/\/$/, "");
      if (root) path = `${root}/${path.replace(/^\.\//, "")}`;
    }
    event.preventDefault(); event.stopPropagation();
    if (!isAssistantSpacePath(path) && await openTransportLocalFileReference(path)) {
      return;
    }
    if (await notifyIfLocalFileMissing(path)) return;
    try {
      const result = await readTransportChatImage({ path, mime: "image/png", original: true });
      const dataUrl = String(result?.dataUrl || "").trim();
      if (!dataUrl) return;
      openImagePreview({ mime: result?.mime || "image/png", dataUrl, localPath: path });
      linkOpenErrorText.value = "";
    } catch (error) {
      linkOpenErrorText.value = t("status.openLinkFailed", { err: String(error) });
    }
    return;
  }
  const anchor = target?.closest("a") as HTMLAnchorElement | null;
  if (!anchor) return;
  const rawHref = anchor.getAttribute("data-href") || anchor.getAttribute("href")?.trim() || "";
  let href = normalizeLocalLinkHref(rawHref);
  if (!href || href === "#") return;
  // 相对路径：基于当前工作目录解析为绝对路径
  if (!isAbsoluteLocalPath(href) && !href.startsWith("http://") && !href.startsWith("https://")) {
    const root = String(props.currentWorkspaceRootPath || "").trim().replace(/\\/g, "/").replace(/\/$/, "");
    if (root) {
      href = `${root}/${href}`;
    }
  }
  const localReference = parseLocalFileReference(href);
  const localPath = localReference?.path || href;
  if (isAbsoluteLocalPath(localPath)) {
    event.preventDefault(); event.stopPropagation();
    if (await openTransportLocalFileReference(href)) {
      return;
    }
    if (await notifyIfLocalFileMissing(localPath)) return;
    try {
      if (canOpenInFileReader(localPath) || !fileExtensionFromPath(localPath)) {
        if (!fileExtensionFromPath(localPath)) {
          // 无扩展名：先按目录展开，失败由上层回退按文件读（如 Makefile）
          openLocalDirectoryInChatReader(localPath, localReference?.line);
        } else {
          await openLocalFileInChatReader(localPath, localReference?.line);
        }
      }
      else { await openTransportLocalDirectory(localPath); }
      linkOpenErrorText.value = "";
    } catch (error) { linkOpenErrorText.value = t("status.openLinkFailed", { err: String(error) }); }
    return;
  }
  if (href.startsWith("http://") || href.startsWith("https://")) {
    event.preventDefault(); event.stopPropagation();
    try { await openTransportExternalUrl(href); linkOpenErrorText.value = ""; }
    catch (error) { linkOpenErrorText.value = t("status.openLinkFailed", { err: String(error) }); }
    return;
  }
  // 既不是绝对路径也不是外链：相对路径没能解析出可打开的绝对路径。
  // 以前这里直接返回，点了毫无反应，也看不到原因——至少把落空的路径说出来。
  event.preventDefault(); event.stopPropagation();
  linkOpenErrorText.value = t("status.openLinkFailed", { err: href });
}

/**
 * 点链接之前问一次存在性：不存在就什么都不开，只给一条会自己消失的 info。
 *
 * 只在用户点的那一刻问，渲染时一律不碰后端——渲染是纯的，问了就是每个字符一次 IPC。
 */
async function notifyIfLocalFileMissing(path: string): Promise<boolean> {
  if (!fileExtensionFromPath(path)) return false;
  try {
    const stat = await invokeTauri<{ exists?: boolean }>("fileReader.statFile", { path });
    if (stat?.exists) return false;
  } catch {
    // 探测失败不拦路：交给后面的打开流程按真实错误处理。
    return false;
  }
  const normalized = String(path || "").replace(/\\/g, "/");
  const name = normalized.slice(normalized.lastIndexOf("/") + 1) || normalized;
  showTransientNotice(t("status.openLinkMissing", { name }), "info", true);
  return true;
}

function openLocalFileInChatReader(path: string, line?: number) {
  emit("openChatReaderFile", path, line);
}function openLocalDirectoryInChatReader(path: string, line?: number) {
  emit("openChatReaderDirectory", path, line);
}

// Markdown 文件链接的右键菜单：命中判定与菜单状态由共享组合式函数管理。
const { state: fileLinkMenuState, close: closeFileLinkMenu } = useFileLinkContextMenu({
  workspaceRoot: () => props.currentWorkspaceRootPath,
});

/** 菜单「在侧边打开」：与左键点击同一套打开口径。 */
function handleFileLinkOpenInSidebar(payload: { path: string; line?: number }) {
  const path = String(payload?.path || "").trim();
  if (!path) return;
  void openFileLinkReferenceInReader(path, payload?.line);
}

async function openFileLinkReferenceInReader(path: string, line?: number) {
  if (await notifyIfLocalFileMissing(path)) return;
  try {
    if (canOpenInFileReader(path) || !fileExtensionFromPath(path)) {
      if (!fileExtensionFromPath(path)) {
        // 无扩展名：先按目录展开，失败由上层回退按文件读（如 Makefile）
        openLocalDirectoryInChatReader(path, line);
      } else {
        await openLocalFileInChatReader(path, line);
      }
      linkOpenErrorText.value = "";
    } else {
      await openTransportLocalDirectory(path);
    }
  } catch (error) {
    linkOpenErrorText.value = t("status.openLinkFailed", { err: String(error) });
  }
}

async function openFileInReader(path: string, line?: number) {
  const panel = chatReaderPanelRef.value;
  if (!panel) {
    throw new Error("文件阅读面板尚未就绪");
  }
  // 面板首次挂载会异步恢复上次会话，等它完成再打开目标文件，避免旧文件后落回把当前文档冲掉
  await panel.whenSessionRestored?.();
  const opened = await panel.openPath(path, { targetLine: line });
  if (!opened) {
    throw new FileReaderMissingFileError(path);
  }
  // 从聊天跳转打开文件后收起左侧文件夹/Git 栏，让内容区占满（目录内双击打开不受影响）
  panel.closeDirectoryTree();
}

/** 目录展开成功返回 true；失败时关闭目录树并返回 false，由调用方回退按文件打开。 */
async function openDirectoryInReader(path: string): Promise<boolean> {
  const panel = chatReaderPanelRef.value;
  if (!panel) {
    return false;
  }
  // 面板首次挂载时会异步恢复会话（可能把目录根切回旧会话目录），等它完成再展开目标目录
  await panel.whenSessionRestored?.();
  const opened = await panel.openDirectoryTree(path);
  if (!opened) {
    panel.closeDirectoryTree();
  }
  return opened;
}

// ==================== lifecycle ====================

let unlistenFileReaderAddToChat: (() => void) | null = null;

let stopShortcutHandlers: (() => void) | null = null;

onMounted(() => {
  void nextTick(() => chatScrollbarRef.value?.updateThumb());
  document.addEventListener("pointerdown", closeCompactionSummaryContextMenu);
  document.addEventListener("keydown", handleCompactionSummaryContextMenuKeydown);
  // 文件阅读器只向主 chat 窗口广播引用；侧面板（追问/队员）是同一份组件的第二实例，
  // 若也订阅就会各挂一份引用并各自抢焦点，导致引用同时进入两个会话。
  if (props.composerScope !== "side") {
    unlistenFileReaderAddToChat = onTransportNotification<IdeContextReferenceItem>("fileReader.addToChat", (payload) => {
      handleAddFileReaderContextReference(payload);
    });
    // 快捷键：只由主聊天视图注册，侧面板实例不抢这些全局动作。
    stopShortcutHandlers = registerShortcutHandlers({
      "new-conversation": {
        run: () => window.dispatchEvent(new CustomEvent("easy-call:open-draft-conversation")),
      },
      "search-conversation": { run: openConversationSearch },
      "next-conversation": { run: () => switchAdjacentConversation(1) },
      "prev-conversation": { run: () => switchAdjacentConversation(-1) },
      "branch-conversation": {
        run: () => emit("branchConversationFromCurrent"),
        isEnabled: () => !!String(props.activeConversationId || "").trim(),
      },
      "archive-conversation": {
        run: () => {
          const activeId = String(props.activeConversationId || "").trim();
          if (activeId) handleConversationArchive(activeId);
        },
        isEnabled: () => !!String(props.activeConversationId || "").trim(),
      },
      "open-side-chat": {
        run: () => emit("openSideChatPanel"),
        isEnabled: () => !!props.sideChatPanelEnabled,
      },
      "focus-composer": {
        run: () => composerPanelRef.value?.focusInput(),
      },
      "attach-file": { run: () => emit("pickAttachments") },
      "attach-image": { run: () => emit("pickAttachments", "image") },
      "toggle-left-sidebar": {
        run: () => emit("sideConversationListVisibleChange", !props.sideConversationListVisible),
      },
      "toggle-right-panel": {
        run: () => emit("toolReviewPanelOpenChange", !effectiveToolReviewPanelOpen.value),
      },
    });
  }
});

onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", closeCompactionSummaryContextMenu);
  document.removeEventListener("keydown", handleCompactionSummaryContextMenuKeydown);
  stopShortcutHandlers?.();
  stopShortcutHandlers = null;
  unlistenFileReaderAddToChat?.();
  unlistenFileReaderAddToChat = null;
  if (transientNoticeTimer) window.clearTimeout(transientNoticeTimer);
  panesCleanupFns.forEach((fn) => fn());
  stopAudioPlayback();
});
</script>

<style scoped>
/* 聊天区底色：有气泡模式与无气泡模式各取一个变量值，目前两档同为 base-200，
   变量分开保留是为了以后单独调无气泡模式时不用动结构。
   变量挂在内容容器（中容器 + 右容器）上，聊天区与输入区都继承它，不必各自判断模式。 */
.pai-chat-surface {
  background-color: var(--pai-chat-surface-color, var(--app-chat-surface));
}

.pai-chat-surface[data-bubble-background="off"] {
  --pai-chat-surface-color: var(--app-chat-surface-plain);
}

.pai-chat-scroll-container {
  overflow-anchor: none;
}

/* 消息项作为宽度容器：气泡与正文据此决定是贴头像左缘（窄屏）还是让出头像列、对齐名字（宽屏） */
.pai-elastic-item-shell {
  container-type: inline-size;
}

/* 会话内分割线：1px 双向柔化渐变细线 + 与消息行对称的上下留白 */
.pai-chat-divider {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  margin-top: 0.25rem;
  margin-bottom: 1.125rem;
  padding-inline: 1.5rem;
  font-size: 0.75rem;
  line-height: 1;
  user-select: none;
}

.pai-chat-history-flow-mobile .pai-chat-divider {
  padding-inline: 0.5rem;
}

.pai-chat-divider::before,
.pai-chat-divider::after {
  content: "";
  flex: 1 1 0%;
  height: 1px;
  min-width: 1.5rem;
}

.pai-chat-divider::before {
  background: linear-gradient(
    to right,
    transparent 0%,
    color-mix(in oklab, var(--color-base-content) 10%, transparent) 38%,
    color-mix(in oklab, var(--color-base-content) 14%, transparent) 82%,
    transparent 100%
  );
}

.pai-chat-divider::after {
  background: linear-gradient(
    to left,
    transparent 0%,
    color-mix(in oklab, var(--color-base-content) 10%, transparent) 38%,
    color-mix(in oklab, var(--color-base-content) 14%, transparent) 82%,
    transparent 100%
  );
}

.pai-chat-divider-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 0.375rem;
  height: 1.625rem;
  padding-inline: 0.7rem;
  flex-shrink: 0;
  border-radius: 9999px;
  border: 1px solid color-mix(in oklab, var(--color-base-content) 8%, transparent);
  background-color: color-mix(in oklab, var(--color-base-200) 45%, var(--color-base-100));
  color: color-mix(in oklab, var(--color-base-content) 56%, transparent);
  font-size: 0.75rem;
  font-weight: 450;
  letter-spacing: 0.01em;
  cursor: pointer;
  transition:
    background-color 160ms ease,
    border-color 160ms ease,
    color 160ms ease,
    box-shadow 160ms ease,
    transform 120ms ease;
}

.pai-chat-divider-action:hover {
  border-color: color-mix(in oklab, var(--color-base-content) 15%, transparent);
  background-color: color-mix(in oklab, var(--color-base-200) 78%, var(--color-base-100));
  color: color-mix(in oklab, var(--color-base-content) 85%, transparent);
  box-shadow: 0 1px 2px color-mix(in oklab, var(--color-base-content) 6%, transparent);
}

.pai-chat-divider-action:active {
  transform: scale(0.98);
}

.pai-chat-divider-action:focus-visible {
  outline: 2px solid color-mix(in oklab, var(--color-primary) 45%, transparent);
  outline-offset: 2px;
}

.pai-chat-divider-icon {
  opacity: 0.72;
  transition: opacity 160ms ease;
}

.pai-chat-divider-action:hover .pai-chat-divider-icon {
  opacity: 1;
}

.pai-chat-divider-pill {
  display: inline-flex;
  align-items: center;
  height: 1.5rem;
  padding-inline: 0.65rem;
  flex-shrink: 0;
  border-radius: 9999px;
  border: 1px solid color-mix(in oklab, var(--color-base-content) 8%, transparent);
  background-color: color-mix(in oklab, var(--color-base-200) 35%, var(--color-base-100));
  color: color-mix(in oklab, var(--color-base-content) 52%, transparent);
  font-size: 0.75rem;
  letter-spacing: 0.01em;
}

.pai-chat-divider-label {
  display: inline-flex;
  max-width: min(70%, 24rem);
  align-items: center;
  gap: 0.375rem;
  padding-inline: 0.25rem;
  color: color-mix(in oklab, var(--color-base-content) 50%, transparent);
  font-size: 0.75rem;
  letter-spacing: 0.01em;
}

@media (prefers-reduced-motion: reduce) {
  .pai-chat-divider-action,
  .pai-chat-divider-icon {
    transition: none;
  }

  .pai-chat-divider-action:active {
    transform: none;
  }
}

/* 切页进入动画已提到全局样式（src/style.css 的 .pai-panel-enter）：
   它只该作用在内容区，作用在整块面板上会把标签条一起缩放淡入。 */

.chat-status-banner-enter-active,
.chat-status-banner-leave-active {
  transition: opacity 160ms ease-out, transform 160ms ease-out;
}

.chat-status-banner-enter-from,
.chat-status-banner-leave-to {
  opacity: 0;
  transform: translateY(6px);
}

.pai-timeline-rail-enter-active,
.pai-timeline-rail-leave-active {
  transition: opacity 200ms ease, transform 200ms ease, width 200ms ease, min-width 200ms ease;
  overflow: hidden;
}
.pai-timeline-rail-enter-from,
.pai-timeline-rail-leave-to {
  opacity: 0;
  transform: translateX(-8px);
  width: 0 !important;
  min-width: 0 !important;
}

@media (prefers-reduced-motion: reduce) {
  .pai-timeline-rail-enter-active,
  .pai-timeline-rail-leave-active {
    transition: none;
  }
  .pai-timeline-rail-enter-from,
  .pai-timeline-rail-leave-to {
    opacity: 1;
    transform: none;
    width: 0 !important;
    min-width: 0 !important;
  }
}

.pai-timeline-preview-enter-active,
.pai-timeline-preview-leave-active {
  transition: opacity 180ms ease, transform 180ms ease;
}
.pai-timeline-preview-enter-from,
.pai-timeline-preview-leave-to {
  opacity: 0;
  transform: translateX(6px) scale(0.98);
}
@media (prefers-reduced-motion: reduce) {
  .pai-timeline-preview-enter-active,
  .pai-timeline-preview-leave-active {
    transition: none;
  }
}
</style>
