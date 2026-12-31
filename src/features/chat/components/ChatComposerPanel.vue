<template>
  <div v-touch-tap class="pai-theme-composer-shell" data-onboarding-anchor="composer">
    <ChatSelectionActionPanel
      v-if="selectionModeEnabled"
      :show-conversation-actions="showConversationActions"
      :selected-message-count="selectedMessageCount"
      :active-conversation-id="activeConversationId"
      :unarchived-conversation-items="unarchivedConversationItems"
      :remote-im-contact-conversations="remoteImContactConversations"
      @exit-selection-mode="emit('exitSelectionMode')"
      @selection-action-branch="emit('selectionActionBranch')"
      @selection-action-forward="emit('selectionActionForward', $event)"
      @selection-action-copy="emit('selectionActionCopy')"
      @selection-action-share="emit('selectionActionShare', $event)"
    />
    <template v-else>
    <div v-if="systemNotificationMode" class="flex flex-wrap items-center justify-center gap-2">
      <button
        type="button"
        class="btn btn-md gap-1.5"
        :disabled="frozen || busy"
        @click="emit('openDelegateSelection')"
      >
        <AppIcon name="task-02" class="h-4 w-4" />
        {{ t("chat.conversationMenu.groupDelegate") }}
      </button>
      <button
        type="button"
        class="btn btn-md gap-1.5"
        :disabled="frozen || busy"
        @click="emit('openTimerCreate')"
      >
        <AppIcon name="clock" class="h-4 w-4" />
        {{ t("chat.newTimer") }}
      </button>
      <button
        type="button"
        class="btn btn-md gap-1.5"
        :disabled="frozen || busy"
        @click="openCreateConversationDialog"
      >
        <AppIcon name="plus" class="h-4 w-4" />
        {{ t("chat.newConversation") }}
      </button>
    </div>
    <DoubleDeckCard
      v-else-if="remoteContactMode"
      :extra-visible="false"
      :is-rounded="!!isRounded"
      bg="chat-surface"
    >
      <template #main>
        <InputPanelToolbar>
          <template #left>
            <div class="flex min-w-0 flex-wrap items-center gap-2">
              <template v-if="externalAgentActive">
                <ChatModelPicker
                  v-if="externalModelProviders.length > 0"
                  variant="chip"
                  class="min-w-0 max-w-full"
                  :model-value="externalPickerModelValue"
                  :api-providers="externalModelProviders"
                  model-reasoning-efforts
                  :placeholder="t('chat.externalAgentModelCliDefault')"
                  @update:model-value="onExternalModelPicked"
                />
                <span v-else class="badge badge-ghost badge-sm">
                  {{ externalModelLoading ? t("chat.externalAgentModelLoading") : t("chat.externalAgentModelUnavailable") }}
                </span>
              </template>
              <ChatModelPicker
                v-else
                variant="chip"
                class="min-w-0 max-w-full"
                :model-value="activeModelDisplayId"
                :api-providers="apiProviders"
                :theme="teleportTheme"
                @update:model-value="selectConversationPreferredModel"
              />
              <button
                type="button"
                class="btn btn-md gap-1.5"
                :disabled="frozen || busy"
                @click="emit('openDelegateSelection')"
              >
                <AppIcon name="task-02" class="h-4 w-4" />
                {{ t("chat.conversationMenu.groupDelegate") }}
              </button>
            </div>
          </template>
          <template #right>
            <ChatContextUsageRing
              :chat-usage-percent="props.chatUsagePercent"
              :active-conversation-id="props.activeConversationId"
              :conversation-call-primary-api-config-id="props.conversationCallPrimaryApiConfigId"
              :active-model-id="activeModelDisplayId"
              :chat-model-options="props.chatModelOptions"
              :unarchived-conversation-items="props.unarchivedConversationItems"
              :default-create-conversation-agent-id="props.defaultCreateConversationAgentId"
              :persona-name="props.personaName"
              :external-agent-session="externalAgentActive"
              :clear-context-disabled="frozen || busy"
              @trim-conversation="forwardTrimConversation"
            />
          </template>
        </InputPanelToolbar>
      </template>
    </DoubleDeckCard>
    <template v-else>
    <InputPanelDock
      :deck-extra-visible="!!wheelchairSuggestion || !!questionActive"
      :queue-events="queueEnabled && !systemNotificationMode && !remoteContactMode ? visibleQueueEvents : []"
      :user-persona-name="queueUserPersonaName"
      :queue-visible="props.queueVisible ?? true"
      :queue-reorder-disabled="externalAgentActive"
      :held-action-error="heldActionError"
      :is-rounded="!!isRounded"
      dock-bg="chat-surface"
      @recall-to-input="handleRecallToInput"
      @mark-guided="handleQueueMarkGuided"
      @set-held="handleQueueSetHeld"
      @move-queue-event="handleQueueMoveEvent"
    >
        <template #deck-extra>
          <!-- 提问卡：放在底盘露头层，底卡多出来的这一截装问题，面卡仍是输入面板。
               这样两层同时在屏：上面答题，下面照旧可以打字、附件、发送。
               收起后不消失，缩成一条 info 窄条占住露头，点它重新展开。 -->
          <template v-if="questionActive">
            <slot v-if="questionExpanded" name="question" />
            <div v-else class="mx-auto w-full max-w-2xl p-2">
              <button
                type="button"
                class="flex w-full items-center gap-2 rounded-lg bg-info px-3 py-1.5 text-xs text-info-content transition-opacity hover:opacity-90"
                @click="emit('toggleQuestion')"
              >
                <AppIcon name="help-circle" class="h-4 w-4 shrink-0" aria-hidden="true" />
                <span class="min-w-0 flex-1 truncate text-left">{{ t("chat.questionPanel.pendingCount", { count: questionPendingCount }) }}</span>
                <AppIcon name="chevron-up" class="h-3 w-3 shrink-0" aria-hidden="true" />
              </button>
            </div>
          </template>
          <!-- 护航建议：贴在底盘露头层，与队列同层，不进输入卡内部 -->
          <div
            v-if="wheelchairSuggestion"
            class="flex items-start gap-2 px-2 py-1 text-xs"
          >
            <template v-if="wheelchairSuggestion.type === 'suggest'">
              <!-- 单条建议是给用户读的点评，不是可以直接发出去的话，所以只展示不填入 -->
              <span class="min-w-0 flex-1 text-sm">{{ wheelchairSuggestion.text }}</span>
            </template>
            <template v-else-if="wheelchairSuggestion.type === 'options'">
              <div class="flex min-w-0 flex-1 flex-wrap gap-1">
                <button
                  v-for="(opt, idx) in wheelchairSuggestion.options"
                  :key="idx"
                  type="button"
                  class="inline-flex max-w-full items-start gap-1.5 rounded-lg border border-base-300 bg-base-100 px-3 py-2 text-left text-sm transition-colors hover:border-primary hover:text-primary"
                  @click="fillWheelchairSuggestion(opt)"
                >
                  <span class="shrink-0 tabular-nums text-primary">{{ idx + 1 }}.</span>
                  <span class="min-w-0">{{ opt }}</span>
                </button>
              </div>
            </template>
            <button
              type="button"
              class="mt-0.5 inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-base-content/50 transition hover:bg-base-300 hover:text-base-content"
              :title="t('common.close')"
              :aria-label="t('common.close')"
              @click="emit('dismissWheelchairSuggestion')"
            >
              <AppIcon name="close" class="h-3 w-3" />
            </button>
          </div>
        </template>
        <template #deck-top>
          <div v-if="showLegacyActionRow" class="flex items-center gap-1 pb-1 pl-1">
            <button type="button" class="btn btn-md btn-ghost btn-square" :title="t('chat.composerMentionTitle')">
              <AppIcon name="at-sign" class="h-4 w-4" />
            </button>
            <button type="button" class="btn btn-md btn-ghost btn-square" :title="t('chat.composerReferenceTitle')">
              <AppIcon name="hash" class="h-4 w-4" />
            </button>
            <button type="button" class="btn btn-md btn-ghost btn-square" :title="t('chat.openImage')">
              <AppIcon name="image" class="h-4 w-4" />
            </button>
            <button
              type="button"
              class="btn btn-md btn-ghost btn-square"
              :title="t('chat.attach')"
              @pointerdown.prevent
              @mousedown.prevent
              @click="emit('pickAttachments')"
            >
              <AppIcon name="folder" class="h-4 w-4" />
            </button>
          </div>
        </template>
        <template #attachments>
          <div v-if="attachedSlashCommandList.length > 0" class="mb-2 flex flex-wrap gap-1">
            <!-- 悬停看注入正文：Teleport 浮层，伪元素会被输入面板的裁剪容器吃掉 -->
            <HoverTip
              v-for="item in attachedSlashCommandList"
              :key="`slash-command-${item.key}`"
              :text="slashCommandChipTip(item)"
            >
              <span
                class="badge badge-sm gap-1 border-transparent bg-base-300 px-2 text-xs text-base-content"
              >
                <AppIcon :name="item.icon" class="h-3 w-3 shrink-0" aria-hidden="true" />
                <span class="max-w-56 truncate font-mono leading-none">{{ item.name }}</span>
                <button
                  type="button"
                  class="ml-0.5 inline-flex h-4 w-4 items-center justify-center rounded-full text-base-content transition hover:bg-error hover:text-error-content"
                  :title="t('chat.slashCommands.remove')"
                  @click.stop="removeSlashCommandChip(item.key)"
                >
                  <AppIcon name="close" class="h-3 w-3" />
                </button>
              </span>
            </HoverTip>
          </div>
          <div v-if="attachedIssueReferences.length > 0" class="mb-2 flex flex-wrap gap-1">
            <span
              v-for="item in attachedIssueReferences"
              :key="`issue-ref-${item.number}`"
              class="badge badge-sm gap-1 border-transparent bg-base-300 px-2 text-xs text-base-content"
            >
              <span class="max-w-56 truncate leading-none">{{ buildKanbanIssueReferenceLabel(item) }}</span>
              <button
                type="button"
                class="ml-0.5 inline-flex h-4 w-4 items-center justify-center rounded-full text-base-content transition hover:bg-error hover:text-error-content"
                :title="t('chat.kanban.removeIssueReference')"
                @click.stop="removeIssueReference(item.number)"
              >
                <AppIcon name="close" class="h-3 w-3" />
              </button>
            </span>
          </div>
          <div v-if="selectedMentions.length > 0" class="mb-2 flex flex-wrap gap-1">
            <span
              v-for="item in selectedMentions"
              :key="item.agentId"
              class="badge badge-sm gap-1 border-transparent bg-base-300 px-2 text-xs text-base-content"
            >
              <span class="max-w-40 truncate leading-none">@{{ mentionDisplayLabel(item) }}</span>
              <button
                type="button"
                class="ml-0.5 inline-flex h-4 w-4 items-center justify-center rounded-full text-base-content transition hover:bg-error hover:text-error-content"
                @click.stop="removeSelectedMention(item)"
              >
                <AppIcon name="close" class="h-3 w-3" />
              </button>
            </span>
          </div>
          <InputPanelAttachments
            :images="panelAttachmentImages"
            :files="panelAttachmentFiles"
            :bridges="panelBridgeItems"
            @preview-image="previewPanelAttachmentImage($event)"
            @remove-image="removeClipboardImageAt($event)"
            @remove-file="removePanelAttachmentFile($event)"
            @toggle-bridge="togglePanelBridge($event)"
          />
        </template>
        <template #body>
          <!-- 普通输入：提问卡展开时不再让位，它已移到露头层，面卡这一层照旧可用。 -->
          <div ref="composerRootRef" class="relative h-input">
            <Transition name="pai-dropdown-up">
              <div
                v-if="quickPhrasePanelOpen"
                class="absolute bottom-full left-0 z-30 mb-1.5 max-w-full"
              >
                <ChatQuickPhrasePanel
                  :phrases="quickPhrases"
                  :active-index="quickPhraseFocusIndex"
                  @select="selectQuickPhraseByIndex"
                  @create="handleCreateQuickPhrase"
                  @update="handleUpdateQuickPhrase"
                  @remove="handleRemoveQuickPhrase"
                  @request-input-focus="focusChatInputAtEnd"
                />
              </div>
            </Transition>
            <Transition name="pai-dropdown-up">
              <div
                v-if="slashPanelOpen"
                data-slash-panel
                class="absolute bottom-full left-0 right-0 z-30 mb-1.5 overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl"
              >
                <div
                  ref="slashPanelScrollRef"
                  class="max-h-56 overflow-y-auto overscroll-contain p-1"
                >
                  <div
                    v-for="group in slashCommandGroups"
                    :key="group.kind"
                    class="flex flex-col gap-0.5"
                  >
                    <button
                      v-for="row in group.items"
                      :key="row.command.key"
                      type="button"
                      :data-slash-option-index="row.index"
                      class="flex min-h-0 w-full items-center gap-1.5 rounded-lg px-2 py-1 text-left text-base-content transition-colors"
                      :class="slashFocusIndex === row.index ? 'bg-base-200' : 'hover:bg-base-200/80'"
                      @click="applySlashCommand(row.command)"
                    >
                      <AppIcon
                        :name="row.command.icon"
                        class="h-3 w-3 shrink-0 text-base-content/60"
                        aria-hidden="true"
                      />
                      <span
                        class="max-w-[9rem] shrink-0 truncate font-mono text-xs leading-4"
                      >
                        <span
                          v-for="(part, partIndex) in slashCommandNameParts(row.command)"
                          :key="partIndex"
                          :class="part.hit ? 'text-primary' : ''"
                        >{{ part.text }}</span>
                      </span>
                      <span
                        v-if="slashCommandDescription(row.command)"
                        class="min-w-0 flex-1 truncate text-xs leading-4 text-base-content/60"
                      >
                        {{ slashCommandDescription(row.command) }}
                      </span>
                      <span
                        v-if="row.command.kind === 'skill'"
                        class="badge badge-ghost badge-sm shrink-0 opacity-70"
                      >{{ t("chat.slashCommands.skillBadge") }}</span>
                    </button>
                  </div>
                  <div v-if="filteredSlashCommands.length === 0" class="px-2.5 py-2 text-xs opacity-60">
                    {{ t("chat.slashCommands.empty") }}
                  </div>
                </div>
              </div>
            </Transition>
            <Transition name="pai-dropdown-up">
              <div
                v-if="mentionPanelOpen"
                data-mention-panel
                class="absolute bottom-full left-0 z-30 mb-1.5 w-max max-w-[min(80vw,20rem)] overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl"
              >
                <div
                  ref="mentionPanelScrollRef"
                  class="max-h-[min(56vh,24rem)] overflow-y-auto overscroll-contain p-1"
                >
                  <ul class="flex flex-col gap-1">
                    <li
                      v-for="(item, index) in filteredMentionOptions"
                      :key="item.agentId"
                    >
                      <button
                        type="button"
                        :data-mention-option-index="index"
                        class="flex min-h-0 w-full items-start gap-2 rounded-xl px-2 py-1.5 text-left text-base-content transition-colors"
                        :class="[
                          mentionFocusIndex === index ? 'bg-base-200' : '',
                          item.mentionable ? 'hover:bg-base-200/80' : 'opacity-65',
                        ]"
                        :disabled="!item.mentionable"
                        @click="applyMention(item)"
                      >
                        <div class="indicator shrink-0">
                          <span
                            v-if="isMentionSelected(item)"
                            class="indicator-item inline-flex h-4 w-4 items-center justify-center rounded-full bg-primary text-xs font-bold text-primary-content"
                          >
                            @
                          </span>
                          <div class="avatar">
                            <div class="w-7 rounded-full">
                              <img
                                v-if="item.avatarUrl"
                                :src="item.avatarUrl"
                                :alt="item.agentName"
                                class="w-7 h-7 rounded-full object-cover"
                              />
                              <div v-else class="bg-neutral text-neutral-content w-7 h-7 rounded-full flex items-center justify-center text-xs">
                                {{ avatarInitial(item.agentName) }}
                              </div>
                            </div>
                          </div>
                        </div>
                        <div class="min-w-0 flex-1 pr-0.5">
                          <div class="truncate text-sm leading-5">@{{ mentionDisplayLabel(item) }}</div>
                          <div
                            v-if="!item.mentionable && item.unavailableReason"
                            class="truncate text-xs leading-4 text-base-content/60"
                          >
                            {{ item.unavailableReason }}
                          </div>
                        </div>
                      </button>
                    </li>
                  </ul>
                  <div v-if="filteredMentionOptions.length === 0" class="px-2.5 py-2 text-sm opacity-60">
                    {{ t("chat.noMentionCandidates") }}
                  </div>
                </div>
              </div>
            </Transition>
            <Transition name="pai-dropdown-up">
              <div
                v-if="issuePanelOpen"
                data-issue-panel
                class="absolute bottom-full left-0 z-30 mb-1.5 w-max max-w-[min(80vw,20rem)] overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl"
              >
                <div
                  ref="issuePanelScrollRef"
                  class="max-h-[min(56vh,24rem)] overflow-y-auto overscroll-contain p-1"
                >
                  <div class="flex flex-col gap-1">
                    <div v-for="group in issueOptionGroups" :key="group.status">
                      <div class="px-2 pb-0.5 pt-1 text-xs text-base-content/45">{{ group.label }}</div>
                      <ul class="flex flex-col gap-1">
                        <li
                          v-for="{ issue: item, index } in group.items"
                          :key="item.number"
                        >
                          <button
                            type="button"
                            :data-issue-option-index="index"
                            class="flex min-h-0 w-full items-center gap-2 rounded-xl px-2 py-1.5 text-left text-base-content transition-colors"
                            :class="issueFocusIndex === index ? 'bg-base-200' : 'hover:bg-base-200/80'"
                            @click="applyIssueOption(item)"
                          >
                            <span class="shrink-0 font-mono text-xs tabular-nums text-base-content/55">#{{ item.number }}</span>
                            <span class="min-w-0 flex-1 truncate text-sm leading-5">{{ item.title }}</span>
                          </button>
                        </li>
                      </ul>
                    </div>
                  </div>
                </div>
              </div>
            </Transition>
            <div v-if="readOnly" class="px-2 pt-1 text-xs text-base-content/55">
              {{ t("chat.readOnlySecretaryHint") }}
            </div>
            <textarea
              ref="chatInputRef"
              v-model="localChatInput"
              class="pai-chat-composer-input block w-full resize-none bg-transparent px-2 py-1 text-sm leading-6 outline-none chat-input-no-focus"
            rows="1"
            :disabled="frozen || readOnly"
            :readonly="readOnly"
            :placeholder="effectiveChatInputPlaceholder"
            @input="handleChatInputInput"
            @compositionstart="handleChatInputCompositionStart"
            @compositionend="handleChatInputCompositionEnd"
            @keydown="handleChatInputKeydown"
            @focus="handleChatInputFocus"
            @blur="handleChatInputBlur"
          ></textarea>
            <FloatingScrollbar v-if="chatInputRef" :target="chatInputRef" />
          </div>
        </template>
        <template #footer>
          <InputPanelToolbar>
            <template #left>
              <div class="flex min-w-0 items-center gap-1">
                <PaiDropdown
                  v-model="plusPanelOpen"
                  teleport
                  placement="top"
                  :match-trigger-width="false"
                  root-class="w-auto min-w-0"
                  panel-class="w-48"
                >
                  <template #trigger="{ toggle }">
                    <button
                      type="button"
                      class="btn btn-md btn-ghost btn-square"
                      data-composer-more
                      :title="t('chat.moreActions')"
                      @click="toggle"
                    >
                      <AppIcon name="plus" class="h-4 w-4" />
                    </button>
                  </template>
                  <template #default="{ close }">
                    <ul class="menu w-full p-1">
                      <li>
                        <button type="button" @click="close(); emit('pickAttachments', 'image')">
                          <AppIcon name="image" class="h-4 w-4 shrink-0" />
                          <span class="min-w-0 flex-1 truncate">{{ t("chat.openImage") }}</span>
                        </button>
                      </li>
                      <li>
                        <button type="button" @click="close(); emit('pickAttachments')">
                          <AppIcon name="folder" class="h-4 w-4 shrink-0" />
                          <span class="min-w-0 flex-1 truncate">{{ t("chat.openFile") }}</span>
                        </button>
                      </li>
                      <li>
                        <button
                          type="button"
                          data-reference-issue
                          :disabled="externalAgentActive"
                          :title="externalAgentActive ? t('chat.externalAgentUnsupported') : undefined"
                          @click="close(); insertChatInputTrigger('#')"
                        >
                          <AppIcon name="hash" class="h-4 w-4 shrink-0" />
                          <span class="min-w-0 flex-1 truncate">{{ t("chat.referenceIssue") }}</span>
                        </button>
                      </li>
                    </ul>
                  </template>
                </PaiDropdown>
                <PaiDropdown
                  v-model="modePanelOpen"
                  teleport
                  placement="top"
                  :match-trigger-width="false"
                  root-class="w-auto min-w-0"
                  panel-class="w-56 overflow-visible!"
                >
                  <template #trigger="{ toggle }">
                    <button
                      type="button"
                      data-mode-trigger
                      class="btn btn-md btn-square"
                      :class="modeButtonClass"
                      :disabled="externalAgentActive"
                      :title="externalAgentActive ? t('chat.externalAgentUnsupported') : t('chat.mode.buttonTitle')"
                      @click="toggle"
                    >
                      <AppIcon :name="modeButtonIcon" class="h-4 w-4" />
                    </button>
                  </template>
                  <template #default="{ close }">
                  <ul class="menu w-full p-1">
                    <li>
                      <button
                        type="button"
                        class="tooltip tooltip-right"
                        :data-tip="t('chat.plan.modeHint', { personaName })"
                        @click="close(); togglePlanMode()"
                      >
                        <AppIcon
                          name="quill-write-02"
                          class="h-4 w-4 shrink-0"
                          :class="planModeEnabled ? 'text-info' : ''"
                        />
                        <span class="min-w-0 flex-1 truncate">{{ t("chat.plan.mode") }}</span>
                        <span v-if="planModeEnabled" class="badge badge-sm shrink-0 badge-info">
                          {{ t("chat.plan.exitMode") }}
                        </span>
                      </button>
                    </li>
                    <li>
                      <button
                        type="button"
                        class="tooltip tooltip-right"
                        :data-tip="t('chat.wheelchair.modeHint')"
                        @click="close(); toggleWheelchairMode()"
                      >
                        <AppIcon
                          name="wheelchair"
                          class="h-4 w-4 shrink-0"
                          :class="wheelchairModeEnabled ? 'text-warning' : ''"
                        />
                        <span class="min-w-0 flex-1 truncate">{{ t("chat.wheelchair.mode") }}</span>
                        <span v-if="wheelchairModeEnabled" class="badge badge-sm shrink-0 badge-warning">
                          {{ t("chat.wheelchair.exitMode") }}
                        </span>
                      </button>
                    </li>
                  </ul>
                  <div class="my-1 border-t border-base-300" />
                  <ul class="menu w-full p-1">
                    <li>
                      <button
                        type="button"
                        class="tooltip tooltip-right"
                        :data-tip="t('chat.goal.modeHint', { personaName })"
                        @click="toggleGoalSection()"
                      >
                        <AppIcon
                          name="target"
                          class="h-4 w-4 shrink-0"
                          :class="goalActive ? 'text-primary' : ''"
                        />
                        <span class="min-w-0 flex-1 truncate">{{ t("chat.goal.goalLabel") }}</span>
                        <span v-if="goalActive" class="badge badge-sm shrink-0 badge-primary">
                          {{ t("chat.goal.activeBadge") }}
                        </span>
                        <AppIcon
                          name="chevron-down"
                          class="h-3 w-3 shrink-0 transition-transform"
                          :class="goalSectionOpen ? 'rotate-180' : ''"
                        />
                      </button>
                    </li>
                  </ul>
                  <div
                    class="grid transition-[grid-template-rows] duration-200 ease-out"
                    :class="goalSectionOpen ? 'grid-rows-[1fr]' : 'grid-rows-[0fr]'"
                  >
                    <div class="min-h-0 overflow-hidden">
                      <div class="px-2 pb-2">
                        <div v-if="goalActive" class="flex flex-col gap-1.5">
                          <template v-if="goalEditing">
                            <textarea
                              v-model="goalObjectiveDraft"
                              class="textarea textarea-bordered w-full text-sm"
                              rows="3"
                              :placeholder="t('chat.goal.goalPlaceholder')"
                              :disabled="frozen"
                              @keydown.enter.exact.prevent="submitGoalObjective"
                            ></textarea>
                            <div class="flex items-center gap-1">
                              <button
                                type="button"
                                class="btn btn-md btn-ghost flex-1"
                                :disabled="frozen"
                                @click="cancelGoalEdit"
                              >{{ t("common.cancel") }}</button>
                              <button
                                type="button"
                                class="btn btn-md btn-primary flex-1"
                                :disabled="!goalObjectiveDraft.trim() || frozen || goalDisabled"
                                @click="submitGoalObjective"
                              >{{ t("chat.goal.updateAction") }}</button>
                            </div>
                          </template>
                          <template v-else>
                            <div class="whitespace-pre-wrap break-words text-xs leading-5 text-base-content/75">
                              {{ goalObjective }}
                            </div>
                            <div class="flex items-center gap-1">
                              <button
                                type="button"
                                class="btn btn-md gap-1 flex-1"
                                :disabled="frozen"
                                @click="startGoalEdit"
                              >
                                <AppIcon name="edit" class="h-4 w-4" aria-hidden="true" />
                                <span>{{ t("common.edit") }}</span>
                              </button>
                              <button
                                type="button"
                                class="btn btn-md btn-error flex-1"
                                :disabled="frozen"
                                @click="emit('stopGoalTask')"
                              >{{ t("chat.goal.stopAction") }}</button>
                            </div>
                          </template>
                        </div>
                        <template v-else>
                          <textarea
                            v-model="goalObjectiveDraft"
                            class="textarea textarea-bordered w-full text-sm"
                            rows="3"
                            :placeholder="t('chat.goal.goalPlaceholder')"
                            @keydown.enter.exact.prevent="submitGoalObjective"
                          ></textarea>
                          <button
                            type="button"
                            class="btn btn-md btn-primary mt-2 w-full"
                            :disabled="!goalObjectiveDraft.trim() || frozen || goalDisabled"
                            @click="submitGoalObjective"
                          >{{ t("chat.goal.createAction") }}</button>
                        </template>
                      </div>
                    </div>
                  </div>
                  </template>
                </PaiDropdown>
                <template v-if="externalAgentActive">
                  <ChatModelPicker
                    v-if="externalModelProviders.length > 0"
                    variant="chip"
                    class="min-w-0 max-w-full"
                    :model-value="externalPickerModelValue"
                    :api-providers="externalModelProviders" model-reasoning-efforts
                    :theme="teleportTheme"
                    :placeholder="t('chat.externalAgentModelCliDefault')"
                    @update:model-value="onExternalModelPicked"
                  />
                  <span v-else class="badge badge-ghost badge-sm">
                    {{ externalModelLoading ? t("chat.externalAgentModelLoading") : t("chat.externalAgentModelUnavailable") }}
                  </span>
                </template>
                <ChatModelPicker
                  v-else
                  variant="chip"
                  class="min-w-0 max-w-full"
                  :model-value="activeModelDisplayId"
                  :api-providers="apiProviders"
                  :theme="teleportTheme"
                  @update:model-value="selectConversationPreferredModel"
                />
              </div>
            </template>
            <template #right>
              <ChatContextUsageRing
                :chat-usage-percent="props.chatUsagePercent"
                :active-conversation-id="props.activeConversationId"
                :conversation-call-primary-api-config-id="props.conversationCallPrimaryApiConfigId"
                :active-model-id="activeModelDisplayId"
                :chat-model-options="props.chatModelOptions"
                :unarchived-conversation-items="props.unarchivedConversationItems"
                :default-create-conversation-agent-id="props.defaultCreateConversationAgentId"
                :persona-name="props.personaName"
                :external-agent-session="externalAgentActive"
                :clear-context-disabled="frozen || busy"
                @trim-conversation="forwardTrimConversation"
              />
              <button
                v-if="showStopAction"
                type="button"
                class="btn btn-circle btn-error btn-md shrink-0 pai-theme-stop transition-transform duration-150 ease-out active:scale-90"
                :aria-label="t('chat.stop')"
                :disabled="frozen"
                :title="`${t('chat.stop')} / ${t('chat.stopReplying')}`"
                @pointerdown.prevent
                @mousedown.prevent
                @click="emit('stopChat')"
              >
                <AppIcon name="square" class="h-4 w-4 fill-current" />
              </button>
              <div v-if="!composerInputBlank || !showStopAction" ref="sendModeMenuRef" class="pai-theme-send-wrap relative flex shrink-0">
                <button
                  type="button"
                  class="btn btn-circle btn-md shrink-0 transition-transform duration-150 ease-out active:scale-90"
                  :class="composerInputBlank || readOnly ? 'bg-base-300' : 'btn-success'"
                  :disabled="readOnly || (!composerInputBlank && (frozen || busy))"
                  :aria-label="readOnly ? t('chat.readOnlySecretaryHint') : (composerInputBlank ? t('chat.sendModeMenu') : t('chat.send'))"
                  :title="readOnly ? t('chat.readOnlySecretaryHint') : (composerInputBlank ? t('chat.sendModeMenu') : t('chat.send'))"
                  @pointerdown.prevent
                  @mousedown.prevent
                  @click="readOnly ? undefined : (composerInputBlank ? (sendModeMenuOpen = !sendModeMenuOpen) : handleSendChat())"
                  @contextmenu.prevent="readOnly ? undefined : (sendModeMenuOpen = !sendModeMenuOpen)"
                >
                  <AppIcon name="arrow-up" class="h-4 w-4" />
                </button>
                <div
                  v-if="sendModeMenuOpen"
                  class="absolute bottom-full right-0 z-50 mb-1.5 min-w-52 overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl"
                >
                  <div class="flex flex-col p-1">
                    <button
                      type="button"
                      class="flex min-h-8 w-full items-center justify-between gap-3 rounded-lg px-2.5 text-left text-sm transition-colors hover:bg-base-200"
                      @pointerdown.prevent
                      @mousedown.prevent
                      @click="setSendMode('enter')"
                    >
                      <span>{{ t("chat.sendModeEnter") }}</span>
                      <AppIcon name="check" v-if="sendMode === 'enter'" class="h-4 w-4 shrink-0 text-primary" />
                    </button>
                    <button
                      type="button"
                      class="flex min-h-8 w-full items-center justify-between gap-3 rounded-lg px-2.5 text-left text-sm transition-colors hover:bg-base-200"
                      @pointerdown.prevent
                      @mousedown.prevent
                      @click="setSendMode('ctrl_enter')"
                    >
                      <span>{{ t("chat.sendModeCtrlEnter") }}</span>
                      <AppIcon name="check" v-if="sendMode === 'ctrl_enter'" class="h-4 w-4 shrink-0 text-primary" />
                    </button>
                    <div class="px-2.5 pt-1 pb-0.5 text-xs opacity-50">{{ t("chat.sendModeAltS") }}</div>
                  </div>
                </div>
              </div>
            </template>
          </InputPanelToolbar>
        </template>
    </InputPanelDock>
    </template>
    </template>
  </div>
</template>

<script setup lang="ts">
import "../../../themes/scholar/chat-dialog.css";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useTeleportTheme } from "../../../themes/use-teleport-theme";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import type { ApiConfigItem, ApiProviderConfigItem, ChatConversationOverviewItem, ChatMentionEntry, ChatMentionTarget, ConversationForwardTarget, ExternalAgentModelOption, IdeContextReferenceItem, IdeContextWorkspaceGroup, RemoteImContactConversationOption } from "../../../types/app";
import ChatSelectionActionPanel from "./ChatSelectionActionPanel.vue";
import ChatQuickPhrasePanel from "./ChatQuickPhrasePanel.vue";
import ChatModelPicker from "../../config/components/ApiConfigPicker.vue";
import FloatingScrollbar from "../../shell/components/FloatingScrollbar.vue";
import ChatContextUsageRing from "./input-panel/ChatContextUsageRing.vue";
import InputPanelAttachments from "./input-panel/InputPanelAttachments.vue";
import DoubleDeckCard from "./input-panel/DoubleDeckCard.vue";
import InputPanelDock from "./input-panel/InputPanelDock.vue";
import InputPanelToolbar from "./input-panel/InputPanelToolbar.vue";
import {
  buildRecalledAttachmentNotices,
  buildRecalledClipboardImages,
  isUserVisibleQueueEvent,
  splitRecalledImageAttachments,
  useChatQueue,
  type ChatQueueEvent,
} from "../composables/use-chat-queue";
import { readTransportChatImage } from "../../../services/tauri-api";
import {
  buildQuickPhraseInput,
  useChatQuickPhrases,
  type QuickPhrase,
  type QuickPhraseDraft,
} from "../composables/use-chat-quick-phrases";
import { isMobileDevice } from "../../shared/utils/mobile-device";
import { imeEnterConfirmsComposition } from "../../shared/ime/ime-enter";
import { applyAfterDelete, applyNumberedListKeydown } from "../editor/numbered-list";
import { clearChatComposerFocus, registerChatComposerFocus } from "../composables/chat-composer-focus";
import { vTouchTap } from "../../shared/touch/touch-tap";
import PaiDropdown from "../../shared/components/PaiDropdown.vue";
import HoverTip from "../../shared/components/HoverTip.vue";
import type { AppIconName } from "../../shared/icons/icon-map";
import { ideContextReferenceDisplayParts } from "../utils/ide-context-reference-display";
import { mergeComposerIdeContextGroups } from "../utils/ide-context-reference-groups";
import {
  buildKanbanIssueReferenceLabel,
  filterKanbanIssueOptions,
  findKanbanIssueTrigger,
  groupKanbanIssueOptions,
  sortKanbanIssueOptions,
  type KanbanIssueReference,
} from "../composables/use-kanban-issue-references";
import type { KanbanIssue } from "../composables/use-kanban-board";
import {
  filterSlashCommands,
  findSlashCommandTrigger,
  groupSlashCommands,
  splitSlashCommandMatch,
  type ChatSlashCommand,
} from "../composables/use-chat-slash-commands";

type BinaryAttachment = { mime: string; bytesBase64: string; previewDataUrl?: string; name?: string; savedPath?: string; browserSourceKey?: string };
type QueuedAttachmentNotice = { id: string; fileName: string; path: string; mime: string; pending?: boolean };
type MentionOptionView = {
  agentId: string;
  agentName: string;
  avatarUrl?: string;
  mentionable: boolean;
  hidden?: boolean;
  unavailableReason?: string;
};

const props = withDefaults(defineProps<{
  composerScope?: "main" | "side";
  selectionModeEnabled: boolean;
  selectedMessageCount: number;
  chatInput: string;
  /** `/` 菜单候选：内置 8 项在前、skill 在后；空数组时敲 `/` 不弹面板 */
  slashCommands?: ChatSlashCommand[];
  /** 已挂成文本附件的指令；只有上层那一份是真源，发送时并进 extraTextBlocks */
  attachedSlashCommands?: ChatSlashCommand[];
  mentionEntries: ChatMentionEntry[];
  selectedMentions: ChatMentionTarget[];
  clipboardImages: BinaryAttachment[];  queuedAttachmentNotices: QueuedAttachmentNotice[];
  conversationCallPrimaryApiConfigId: string;
  preferredChatModelId?: string;
  chatModelOptions: ApiConfigItem[];
  /**
   * 当前会话的执行者是外部智能体：模型由它自己决定，
   * 所以这里摆它自己的清单，而不是 PAI 内部模型。
   */
  externalAgentActive?: boolean;
  /** 外部智能体自报的模型清单；空数组表示它没给出清单，此时不给控件 */
  externalModelOptions?: Array<Pick<ExternalAgentModelOption, "id" | "label"> & { isDefault?: boolean }>;
  /** 当前选中的外部模型 id；空串/null 表示用外部智能体自己的默认 */
  externalModelValue?: string | null;
  /** 清单正在取：先给一句进度，避免看起来像「不支持」 */
  externalModelLoading?: boolean;
  /** 模型选择器的嵌套配置 */
  apiProviders: ApiProviderConfigItem[];
  workspaceAccess?: "approval" | "full_access" | "";
  planModeEnabled: boolean;
  wheelchairModeEnabled?: boolean;
  wheelchairSuggestion?: { type: "suggest" | "options"; text: string; options: string[] } | null;
  chatting: boolean;
  /** 提交期：发送请求尚未返回。此时停止入口也应可见并可用。 */
  submitPending?: boolean;
  frontendRoundPhase?: "idle" | "queued" | "waiting" | "streaming";
  busy: boolean;
  frozen: boolean;
  goalActive: boolean;
  /** 进行中目标的正文：露头层直接展示，避免目标只藏在模式菜单里看不到 */
  goalObjective?: string;
  goalDisabled?: boolean;
  systemNotificationMode?: boolean;
  remoteContactMode?: boolean;
  showSideConversationList: boolean;
  activeConversationId: string;
  unarchivedConversationItems: ChatConversationOverviewItem[];
  remoteImContactConversations: RemoteImContactConversationOption[];
  userAlias: string;
  userAvatarUrl: string;
  personaName: string;
  personaNameMap: Record<string, string>;
  defaultCreateConversationAgentId: string;
  ideContextGroups: IdeContextWorkspaceGroup[];
  attachedIdeContextReferences: IdeContextReferenceItem[];
  /** `#` 候选只列当前会话的议题，空数组时按 `#` 不弹面板。 */
  kanbanIssues?: KanbanIssue[];
  /** 已挂上的议题引用：磁贴点击与 `#` 选中都写进这一份。 */
  attachedIssueReferences?: KanbanIssueReference[];
  currentTheme?: string;
  showConversationActions?: boolean;
  /** 附件入口独立于会话操作：追问面板没有会话操作，但同样要能加附件。 */
  showAttachAction?: boolean;
  chatUsagePercent?: number;
  isRounded?: boolean;
  queueEventsOverride?: ChatQueueEvent[] | null;
  queueVisible?: boolean;
  /** 当前会话是否有待回答的问题（会话提问或终端审批）。有则右下角显示问题图标并高亮。 */
  questionActive?: boolean;
  /** 待回答的题目数：收起时窄条上显示「有 N 个问题等待确认」 */
  questionPendingCount?: number;
  /** 输入卡内部当前显示的是提问内容还是普通输入 */
  questionExpanded?: boolean;
  /** 秘书会话只读态：禁用输入与发送，并提示只记录群聊流水 */
  readOnly?: boolean;
}>(), {
  /** Vue 会把未传的可选布尔 prop 转成 false 而不是 undefined，必须显式默认显示，否则生产面板队列永远隐藏 */
  queueVisible: true,
  externalAgentActive: false,
  externalModelLoading: false,
});

const emit = defineEmits<{
  (e: "exitSelectionMode"): void;
  (e: "selectionActionBranch"): void;
  (e: "selectionActionForward", target: ConversationForwardTarget): void;
  (e: "selectionActionCopy"): void;
  (e: "selectionActionShare", format: "html" | "png" | "copyPng"): void;
  (e: "update:chatInput", value: string): void;
  (e: "addMention", value: ChatMentionTarget): void;
  (e: "removeMention", value: string | { agentId: string }): void;
  (e: "removeClipboardImage", index: number): void;
  (e: "previewAttachmentImage", payload: { mime: string; dataUrl: string; localPath: string }): void;
  (e: "removeQueuedAttachmentNotice", index: number): void;
  (e: "pickAttachments", kind?: "image" | "file"): void;
  (e: "update:conversationPreferredApiConfigId", value: string): void;
  /**
   * 换了外部智能体的模型。第二个参数是档位：`null` 表示不覆盖、用外部智能体自己的默认。
   * 两段一起给，因为选择器的端点 id 本来就是「供应商::模型::档位」三段。
   */
  (e: "update:externalModel", value: string | null, thinkingLevel: string | null): void;
  (e: "update:workspaceAccess", value: "approval" | "full_access"): void;
  (e: "update:planModeEnabled", value: boolean): void;
  (e: "update:wheelchairModeEnabled", value: boolean): void;
  (e: "dismissWheelchairSuggestion"): void;
  (e: "attachIdeContextReference", value: IdeContextReferenceItem): void;
  (e: "removeIdeContextReference", value: string): void;
  /** 磁贴 `#N` 与 `#` 候选选中走同一个入口：只上报议题，引用由上层那份列表收口。 */
  (e: "attachKanbanIssueReference", issue: KanbanIssue): void;
  (e: "removeKanbanIssueReference", number: number): void;
  /** `/` 菜单选中：只上报指令，输入框文本保持原样 */
  (e: "attachSlashCommand", command: ChatSlashCommand): void;
  (e: "removeSlashCommand", key: string): void;
  /** 敲 `/` 时向上层要一次 skill 列表；已取到过就不再要 */
  (e: "requestSlashCommands"): void;
  (e: "sendChat"): void;
  (e: "stopChat"): void;
  (e: "openDelegateSelection"): void;
  (e: "openTimerCreate"): void;
  /** 模式面板里直接填目标内容启动，不走完整的目标弹窗 */
  (e: "startGoalTask", objective: string): void;
  (e: "stopGoalTask"): void;
  /** 点目标条上的编辑：打开目标编辑弹窗 */
  (e: "openGoalTask"): void;
  (e: "open-conversation-list"): void;
  (e: "open-settings"): void;
  (e: "trim-conversation"): void;
  (e: "queueRecall", event: ChatQueueEvent): void;
  (e: "queueMarkGuided", eventId: string): void;
  (e: "queueSetHeld", payload: { eventId: string; held: boolean }): void;
  (e: "queueMoveEvent", payload: { eventId: string; beforeEventId: string | null }): void;
  (e: "createConversation", input?: { agentId?: string }): void;
  /** 点输入卡右下角的问题图标：在提问内容与普通输入之间切换 */
  (e: "toggleQuestion"): void;
}>();

const { t } = useI18n();
const queueEnabled = computed(() => true);
const showConversationActions = computed(() => props.showConversationActions ?? true);
const showAttachAction = computed(() => props.showAttachAction ?? (props.showConversationActions ?? true));
const systemNotificationMode = computed(() => !!props.systemNotificationMode);
const remoteContactMode = computed(() => !!props.remoteContactMode);

/** 输入区无可发送内容（无文字、无图片、无待发附件）时，发送按钮降级为菜单入口。 */
const composerInputBlank = computed(() => {
  if (String(props.chatInput || "").trim()) return false;
  return props.clipboardImages.length === 0 && props.queuedAttachmentNotices.length === 0;
});

/** 计划类请求关键词：命中时显示可点击的「计划」按钮（base-200），点击进入计划模式。 */
const PLAN_SUGGESTION_KEYWORDS = ["计划", "方案", "plan", "design"];
const planSuggestionVisible = computed(() => {
  if (props.planModeEnabled) return false;
  const text = String(props.chatInput || "").toLowerCase();
  if (!text) return false;
  return PLAN_SUGGESTION_KEYWORDS.some((keyword) => text.includes(keyword.toLowerCase()));
});

// Product rule: an in-flight assistant reply must not lock the input toolbar.
// Users can keep typing while streaming, so do not use `chatting` as the disabled
// condition for attach/record/command/task/delegate actions. Only gate on real
// hard blockers such as frozen state, explicit busy flows, permissions, or action-specific prerequisites.
const teleportTheme = useTeleportTheme(() => props.currentTheme);

function openCreateConversationDialog() {
  if (typeof window === "undefined") {
    emit("createConversation");
    return;
  }
  window.dispatchEvent(new CustomEvent("easy-call:open-draft-conversation"));
}

const menuOpen = ref(false);
const menuTriggerRef = ref<HTMLButtonElement | null>(null);
const menuWrapperRef = ref<HTMLDivElement | null>(null);

function closeMenu() {
  menuOpen.value = false;
}

function handleOpenHistory() {
  closeMenu();
  emit('open-conversation-list');
}

function handleOpenConfig() {
  closeMenu();
  emit('open-settings');
}

function onMenuOutsideClick(event: MouseEvent) {
  const target = event.target as Node | null;
  if (menuOpen.value) {
    if (menuWrapperRef.value && menuWrapperRef.value.contains(target)) return;
    closeMenu();
  }
  if (sendModeMenuOpen.value) {
    const sendModeRoot = sendModeMenuRef.value;
    if (sendModeRoot && sendModeRoot.contains(target)) return;
    sendModeMenuOpen.value = false;
  }
  if (slashPanelOpen.value) {
    const root = composerRootRef.value;
    if (!root || !root.contains(target)) {
      closeSlashPanel();
    }
  }
  if (mentionPanelOpen.value) {
    const mentionRoot = mentionPanelScrollRef.value;
    const inputEl = chatInputRef.value;
    const insideMention = !!mentionRoot && mentionRoot.contains(target);
    const insideInput = !!inputEl && inputEl.contains(target);
    const insideComposer = !!composerRootRef.value && composerRootRef.value.contains(target);
    if (!insideMention && !insideInput && !insideComposer) {
      closeMentionPanel();
    }
  }
  if (issuePanelOpen.value) {
    const root = composerRootRef.value;
    if (!root || !root.contains(target)) closeIssuePanel();
  }
}

onMounted(() => {
  document.addEventListener('pointerdown', onMenuOutsideClick);
});
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onMenuOutsideClick);
});

const { queueEvents, refreshQueue, recallQueueEvent, markGuided, setHeld, moveQueueEvent, heldActionError } = useChatQueue({
  enabled: queueEnabled,
});

// 切会话回来时补拉一次队列：在他会话期间本会话队列发出去了，
// 期间那次快照推送浏览器可能没接住，不补就会看到历史已刷出、队列还挂着。
watch(
  () => String(props.activeConversationId || "").trim(),
  (next, prev) => {
    if (!next || next === prev) return;
    void refreshQueue();
  },
);

const visibleQueueEvents = computed(() => {
  if (props.queueEventsOverride !== undefined && props.queueEventsOverride !== null) {
    return props.queueEventsOverride;
  }
  const activeConversationId = String(props.activeConversationId || "").trim();
  if (!activeConversationId) return [];
  return queueEvents.value.filter((event) =>
    isUserVisibleQueueEvent(event, activeConversationId),
  );
});

const queueUserPersonaName = computed(() =>
  String(props.personaNameMap["user-persona"] || props.userAlias || "").trim(),
);

/** 输入框占位文案：按忙碌/队列/引导状态切换，忙碌态嵌入人格名。 */
const effectiveChatInputPlaceholder = computed(() => {
  if (props.readOnly) {
    return t("chat.readOnlySecretaryHint");
  }
  const personaName = String(props.personaName || "").trim();
  if (visibleQueueEvents.value.some((event) => event.queueMode === "guided")) {
    return t("chat.placeholderGuided", { personaName });
  }
  if (visibleQueueEvents.value.length > 0) {
    return t("chat.placeholderBusyQueued", { personaName });
  }
  if (props.busy || props.chatting) {
    return t("chat.placeholderBusyIdle", { personaName });
  }
  return t("chat.placeholder", { personaName });
});

let lastEmittedChatInput: string | null = null;
const localChatInput = computed({
  get: () => props.chatInput,
  set: (value: string) => {
    lastEmittedChatInput = value;
    emit("update:chatInput", value);
  },
});
const CHAT_INPUT_HISTORY_STORAGE_KEY = "easy_call.chat_input_history.v1";
const CHAT_INPUT_HISTORY_LIMIT = 100;
const SEND_MODE_STORAGE_KEY = "easy_call.send_mode.v1";
type SendMode = "enter" | "ctrl_enter";
const composerRootRef = ref<HTMLDivElement | null>(null);
const chatInputRef = ref<HTMLTextAreaElement | null>(null);
const chatInputComposing = ref(false);
const chatInputCompositionEndedAt = ref(0);

const sendMode = ref<SendMode>("enter");
const sendModeMenuOpen = ref(false);
const sendModeMenuRef = ref<HTMLDivElement | null>(null);

/** 手机窄屏（触摸）下的单行输入条：默认收起为单行，展开为完整输入模式。 */
function loadSendMode() {
  try {
    const raw = window.localStorage.getItem(SEND_MODE_STORAGE_KEY);
    if (raw === "ctrl_enter") sendMode.value = "ctrl_enter";
  } catch {
    // ignore storage failures
  }
}

function setSendMode(mode: SendMode) {
  sendMode.value = mode;
  sendModeMenuOpen.value = false;
  try {
    window.localStorage.setItem(SEND_MODE_STORAGE_KEY, mode);
  } catch {
    // ignore persistence failures
  }
}

const chatInputHistory = ref<string[]>([]);
const chatInputHistoryCursor = ref(-1);
const chatInputHistoryDraft = ref("");
const chatInputHistoryApplying = ref(false);

const slashPanelOpen = ref(false);
const slashFocusIndex = ref(0);
const slashQuery = ref("");
const slashRange = ref<{ start: number; end: number } | null>(null);
const slashPanelScrollRef = ref<HTMLDivElement | null>(null);

// 快捷短语：Tab 弹出的候选列表，选中后把正文拼进输入框（旧版语义）。
const {
  phrases: quickPhrases,
  load: loadQuickPhrases,
  add: addQuickPhrase,
  update: updateQuickPhrase,
  remove: removeQuickPhrase,
} = useChatQuickPhrases();
const quickPhrasePanelOpen = ref(false);
const quickPhraseFocusIndex = ref(0);
const modePanelOpen = ref(false);
const plusPanelOpen = ref(false);

function forwardTrimConversation() {
  emit("trim-conversation");
}

/** 旧的 deck-top 操作行：默认隐藏，保留实现以便随时切回 */
const showLegacyActionRow = ref(false);
const goalSectionOpen = ref(false);
const goalEditing = ref(false);
const goalObjectiveDraft = ref("");
const mentionPanelOpen = ref(false);
const mentionQuery = ref("");
const mentionFocusIndex = ref(0);
const mentionRange = ref<{ start: number; end: number } | null>(null);
const mentionPanelScrollRef = ref<HTMLDivElement | null>(null);
const issuePanelOpen = ref(false);
const issueQuery = ref("");
const issueFocusIndex = ref(0);
const issueRange = ref<{ start: number; end: number } | null>(null);
const issuePanelScrollRef = ref<HTMLDivElement | null>(null);

const slashCommandList = computed<ChatSlashCommand[]>(() =>
  Array.isArray(props.slashCommands) ? props.slashCommands : [],
);
const attachedSlashCommandList = computed<ChatSlashCommand[]>(() =>
  Array.isArray(props.attachedSlashCommands) ? props.attachedSlashCommands : [],
);
const filteredSlashCommands = computed(() =>
  filterSlashCommands(
    slashCommandList.value,
    slashQuery.value,
    // 中英文都能搜：中文名与描述来自 i18n，只有界面这一层拿得到 `t()`。
    (command) => `${slashCommandLabel(command)} ${slashCommandDescription(command)}`,
  ),
);
/** 渲染用分组：内置一段、skill 一段；键盘导航走 filteredSlashCommands 的扁平下标。 */
const slashCommandGroups = computed(() => groupSlashCommands(filteredSlashCommands.value));

/**
 * 行首标签：内置项显示 i18n 名，skill 只显示英文技能名。
 *
 * skill 名不是斜杠指令——斜杠是输入框的触发符，选中后挂成文本附件，
 * 所以 skill 行不再拼 `/`；它真的能被键入的 `/名称` 只属于内置项，那一段单独用等宽字体标出来。
 */
function slashCommandLabel(command: ChatSlashCommand): string {
  if (command.kind === "builtin" && command.labelKey) return t(command.labelKey);
  return command.name;
}

function slashCommandDescription(command: ChatSlashCommand): string {
  if (command.kind === "builtin" && command.descriptionKey) return t(command.descriptionKey);
  return String(command.description || "").trim();
}

/** 行首名称按当前输入拆段：命中的那几个字染主题色，内置与 skill 一律显示英文名。 */
function slashCommandNameParts(command: ChatSlashCommand): { text: string; hit: boolean }[] {
  return splitSlashCommandMatch(command.name, slashQuery.value);
}

const localModelOptionId = ref("");

function modelOptionIdFromProps(): string {
  return String(props.preferredChatModelId || "").trim()
    || String(props.conversationCallPrimaryApiConfigId || "").trim();
}

watch(
  () => String(props.activeConversationId || "").trim(),
  () => {
    localModelOptionId.value = modelOptionIdFromProps();
  },
  { immediate: true },
);

watch(
  () => [
    String(props.preferredChatModelId || "").trim(),
    String(props.conversationCallPrimaryApiConfigId || "").trim(),
  ].join("|"),
  () => {
    localModelOptionId.value = modelOptionIdFromProps();
  },
);

// 传给 ChatModelPicker 的当前模型 id：本地选择为空时回退会话主模型
/** 外部清单在选择器里的供应商前缀：与 PAI 自己的 api 配置分开，不撞 id。 */
const EXTERNAL_PICKER_PROVIDER_PREFIX = "external-cli";
/** 选择器的端点 id 是 `供应商::模型` 两段。 */
const EXTERNAL_PICKER_SEPARATOR = "::";
/** 清单里没写供应商的模型（如 agy 的 `gemini-3-pro-preview`）归到这一组。 */
const EXTERNAL_PICKER_FALLBACK_PROVIDER = "cli";

/** `provider/model` 拆两段；没有斜杠时整串就是模型名。 */
function splitExternalModelId(id: string): { providerId: string; modelName: string } {
  const slash = id.indexOf("/");
  if (slash <= 0) {
    return { providerId: EXTERNAL_PICKER_FALLBACK_PROVIDER, modelName: id };
  }
  return { providerId: id.slice(0, slash), modelName: id.slice(slash + 1) };
}

/**
 * 备注名只在外部智能体真的报了名字时才带：`label` 与 `id` 相同说明对端没给 `name`，
 * 后端已按 id 回退，这时没有备注名，留空让选择器按模型 id 显示。
 */
function externalModelDisplayName(option: { id: string; label?: string }): string | undefined {
  const label = String(option?.label || "").trim();
  const id = String(option?.id || "").trim();
  return label && label !== id ? label : undefined;
}

/**
 * 把外部智能体自报的清单包成模型选择器吃的那棵树：按 `provider/model` 的前缀分供应商。
 *
 * 复用同一个 `ChatModelPicker`，不另造控件——外部会话的模型选择与内置会话
 * 在交互上该是同一个东西，只换数据来源。
 */
const externalModelProviders = computed<ApiProviderConfigItem[]>(() => {
  const groups = new Map<string, Array<{ modelName: string; displayName?: string }>>();
  for (const option of props.externalModelOptions || []) {
    const id = String(option?.id || "").trim();
    if (!id) continue;
    const { providerId, modelName } = splitExternalModelId(id);
    const bucket = groups.get(providerId) ?? [];
    bucket.push({ modelName, displayName: externalModelDisplayName({ id, label: option?.label }) });
    groups.set(providerId, bucket);
  }
  return [...groups.entries()].map(([providerId, modelEntries]) => ({
    id: `${EXTERNAL_PICKER_PROVIDER_PREFIX}-${providerId}`,
    name: providerId,
    requestFormat: "openai" as const,
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: false,
    baseUrl: "",
    apiKeys: [],
    cachedModelOptions: [],
    models: modelEntries.map(({ modelName, displayName }) => ({
      model: modelName,
      // 备注名：外部智能体自报的商品名（如 `Qwen4-Max`），选择器优先显示它而不是内部模型键
      displayName,
      enableImage: false,
      enableTools: false,
      temperature: 0,
      contextWindowTokens: 0,
      // 外部智能体的档位由它自己管，这里只留「默认」哨兵，避免 raw 分支因空档位把模型整条过滤掉
      reasoningEfforts: [EXTERNAL_PICKER_DEFAULT_EFFORT],
    })),
  }));
});

/**
 * 选择器的端点 id 是 `供应商::模型::档位` 三段，档位缺省是 `default`。
 * 外部智能体的档位由它自己的配置决定，这里统一按缺省段拼，保证能按 id 命中。
 */
const EXTERNAL_PICKER_DEFAULT_EFFORT = "default";

/** 当前选中值在选择器里的端点 id；没选时留空，触发器显示「用外部智能体默认模型」。 */
const externalPickerModelValue = computed(() => {
  const selected = String(props.externalModelValue || "").trim();
  if (!selected) return "";
  const { providerId, modelName } = splitExternalModelId(selected);
  return [
    `${EXTERNAL_PICKER_PROVIDER_PREFIX}-${providerId}`,
    modelName,
    EXTERNAL_PICKER_DEFAULT_EFFORT,
  ].join(EXTERNAL_PICKER_SEPARATOR);
});

/**
 * 换外部智能体的模型：空值表示「用外部智能体自己的默认」，不是某个空模型。
 * 选中值由上层写进该智能体的配置，这里只上报。
 */
function onExternalModelPicked(value: string) {
  const text = String(value || "");
  const separator = text.indexOf(EXTERNAL_PICKER_SEPARATOR);
  if (separator < 0) {
    emit("update:externalModel", text.trim() ? text.trim() : null, null);
    return;
  }
  const parts = text.split(EXTERNAL_PICKER_SEPARATOR);
  const providerPart = parts[0] || "";
  const modelName = String(parts[1] || "").trim();
  const effortPart = String(parts[2] || "").trim();
  const prefix = `${EXTERNAL_PICKER_PROVIDER_PREFIX}-`;
  const providerId = providerPart.startsWith(prefix) ? providerPart.slice(prefix.length) : providerPart;
  const modelId = providerId === EXTERNAL_PICKER_FALLBACK_PROVIDER ? modelName : `${providerId}/${modelName}`;
  // `default` 是选择器为「三段齐全」补的占位档位，不是用户选的档位：它要落成「不覆盖」。
  const thinkingLevel = effortPart && effortPart !== EXTERNAL_PICKER_DEFAULT_EFFORT ? effortPart : null;
  emit("update:externalModel", modelId.trim() ? modelId.trim() : null, thinkingLevel);
}

const activeModelDisplayId = computed(() =>
  localModelOptionId.value || String(props.conversationCallPrimaryApiConfigId || "").trim());
const attachedIdeContextReferenceIds = computed(() => new Set((props.attachedIdeContextReferences || []).map((item) => item.id)));
const mergedIdeContextGroups = computed<IdeContextWorkspaceGroup[]>(() => mergeComposerIdeContextGroups(
  props.ideContextGroups || [],
  props.attachedIdeContextReferences || [],
));
function normalizedComposerPathKey(value: string): string {
  return String(value || "").trim().replace(/\\/g, "/").toLowerCase();
}
const mergedIdeContextPathKeys = computed(() => new Set(
  mergedIdeContextGroups.value
    .flatMap((group) => group.references || [])
    .map((item) => normalizedComposerPathKey(item.filePath || item.relativePath || ""))
    .filter(Boolean),
));
const visibleQueuedAttachmentNotices = computed(() =>
  (Array.isArray(props.queuedAttachmentNotices) ? props.queuedAttachmentNotices : []).filter((item) => {
    const pathKey = normalizedComposerPathKey(item.path || "");
    return !pathKey || !mergedIdeContextPathKeys.value.has(pathKey);
  }),
);

function isIdeContextAttached(referenceId: string): boolean {
  return attachedIdeContextReferenceIds.value.has(referenceId);
}

function toggleIdeContextReference(item: IdeContextReferenceItem) {
  if (isIdeContextAttached(item.id)) {
    emit("removeIdeContextReference", item.id);
  } else {
    emit("attachIdeContextReference", item);
  }
  void nextTick(() => focusInput({ preventScroll: true }));
}

/** 输入卡附件适配：图片 / 文件 / IDE 桥胶囊。 */
const panelAttachmentImages = computed(() =>
  (Array.isArray(props.clipboardImages) ? props.clipboardImages : []).map((img, idx) => ({
    mime: String(img?.mime || ""),
    label: t("chat.image", { index: idx + 1 }),
    previewDataUrl: clipboardImagePreviewSrc(img),
    /** 缩略图只有 512px，点开放大时优先读这份原图 */
    localPath: String(img?.savedPath || "").trim(),
  })),
);
const panelAttachmentFiles = computed(() =>
  visibleQueuedAttachmentNotices.value.map((file) => ({
    id: String(file.id || ""),
    fileName: String(file.fileName || ""),
    pending: !!file.pending,
  })),
);
const panelBridgeItems = computed(() =>
  mergedIdeContextGroups.value.flatMap((group) => group.references || []).map((item) => {
    const parts = ideContextReferenceDisplayParts(item);
    return {
      id: String(item.id || ""),
      fileName: String(parts.fileName || ""),
      lineSuffix: String(parts.lineSuffix || ""),
      title: ideContextReferenceTitle(item),
      attached: isIdeContextAttached(item.id),
    };
  }),
);

function removePanelAttachmentFile(index: number) {
  const target = panelAttachmentFiles.value[index];
  if (!target) return;
  const realIndex = (Array.isArray(props.queuedAttachmentNotices) ? props.queuedAttachmentNotices : [])
    .findIndex((item) => String(item.id || "") === String(target.id || ""));
  if (realIndex < 0) return;
  emit("removeQueuedAttachmentNotice", realIndex);
  void nextTick(() => focusInput({ preventScroll: true }));
}

function togglePanelBridge(id: string) {
  const targetId = String(id || "").trim();
  if (!targetId) return;
  const target = mergedIdeContextGroups.value
    .flatMap((group) => group.references || [])
    .find((item) => String(item.id || "") === targetId);
  if (!target) return;
  toggleIdeContextReference(target);
}

function ideContextReferenceTitle(item: IdeContextReferenceItem): string {
  const relativePath = String(item.relativePath || "").trim();
  const startLine = Number(item.startLine || 0);
  const endLine = Number(item.endLine || 0);
  if (!relativePath) return String(item.displayLabel || "").trim();
  if (startLine > 0 && endLine > startLine) {
    return `${relativePath}:${startLine}-${endLine}`;
  }
  if (startLine > 0) {
    return `${relativePath}:${startLine}`;
  }
  return relativePath;
}

// 停止入口的存在与否只取决于「这一轮是否还在进行」。
// 不再要求输入框为空：用户正在打字时同样有权随时打断。
const showStopAction = computed(() =>
  props.chatting
  || !!props.submitPending
  || ["queued", "waiting", "streaming"].includes(String(props.frontendRoundPhase || "idle")),
);
const selectedMentions = computed(() =>
  (Array.isArray(props.selectedMentions) ? props.selectedMentions : [])
    .map((item) => ({
      agentId: String(item?.agentId || "").trim(),
      agentName: String(item?.agentName || "").trim(),
      avatarUrl: String(item?.avatarUrl || "").trim() || undefined,
    }))
    .filter((item) => !!item.agentId && !!item.agentName),
);
const filteredMentionOptions = computed<MentionOptionView[]>(() => {
  const query = mentionQuery.value.trim().toLowerCase();
  return (Array.isArray(props.mentionEntries) ? props.mentionEntries : [])
    .map((item) => ({
      agentId: String(item?.agentId || "").trim(),
      agentName: String(item?.agentName || "").trim(),
      avatarUrl: String(item?.avatarUrl || "").trim() || undefined,
      mentionable: !!item?.mentionable,
      hidden: !!item?.hidden,
      unavailableReason: String(item?.unavailableReason || "").trim() || undefined,
    }))
    .filter((item) => !!item.agentId && !!item.agentName && !item.hidden)
    .filter((item) => {
      if (!query) return true;
      if (item.agentName.toLowerCase().includes(query)) return true;
      return false;
    });
});

const planModeToggleAllowed = computed(() => !props.frozen);

function loadChatInputHistory() {
  try {
    const raw = window.localStorage.getItem(CHAT_INPUT_HISTORY_STORAGE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return;
    const normalized: string[] = [];
    const seen = new Set<string>();
    for (const item of parsed) {
      const text = String(item || "").trim();
      if (!text || seen.has(text)) continue;
      seen.add(text);
      normalized.push(text);
      if (normalized.length >= CHAT_INPUT_HISTORY_LIMIT) break;
    }
    chatInputHistory.value = normalized;
  } catch {
    chatInputHistory.value = [];
  }
}

function saveChatInputHistory() {
  try {
    window.localStorage.setItem(CHAT_INPUT_HISTORY_STORAGE_KEY, JSON.stringify(chatInputHistory.value));
  } catch {
    // ignore persistence failures
  }
}

function pushChatInputHistory(rawText: string) {
  const text = String(rawText || "").trim();
  if (!text) return;
  chatInputHistory.value = [text, ...chatInputHistory.value.filter((item) => item !== text)].slice(0, CHAT_INPUT_HISTORY_LIMIT);
  saveChatInputHistory();
  chatInputHistoryCursor.value = -1;
  chatInputHistoryDraft.value = "";
}

function closeSlashPanel() {
  slashPanelOpen.value = false;
  slashQuery.value = "";
  slashRange.value = null;
}

function closeQuickPhrasePanel() {
  quickPhrasePanelOpen.value = false;
}

/**
 * Tab 打开：先把别的浮层都收掉——一个输入框上方同时挂两三个面板，
 * 键盘到底在操作哪一个就说不清了。
 */
async function openQuickPhrasePanel() {
  closeSlashPanel();
  closeMentionPanel();
  closeIssuePanel();
  sendModeMenuOpen.value = false;
  quickPhrasePanelOpen.value = true;
  quickPhraseFocusIndex.value = 0;
  await loadQuickPhrases();
  const total = quickPhrases.value.length;
  quickPhraseFocusIndex.value = total > 0 ? 0 : -1;
}

function toggleQuickPhrasePanel() {
  if (quickPhrasePanelOpen.value) {
    closeQuickPhrasePanel();
    return;
  }
  void openQuickPhrasePanel();
}

function moveQuickPhraseFocus(delta: number) {
  const total = quickPhrases.value.length;
  if (total === 0) return;
  // 到头绕回去：只有两条时，↑ 从第一条也能到第二条，不用先往下走。
  const current = Math.max(0, Math.min(total - 1, quickPhraseFocusIndex.value));
  quickPhraseFocusIndex.value = (current + delta + total) % total;
  nextTick(() => {
    document
      .querySelector<HTMLElement>(`[data-quick-phrase-option-index="${quickPhraseFocusIndex.value}"]`)
      ?.scrollIntoView({ block: "nearest" });
  });
}

/** 选中一条：按旧语义拼进输入框（已有文本时空行续一段），光标落到末尾。 */
function applyQuickPhrase(item: QuickPhrase | undefined) {
  if (!item) return;
  const nextValue = buildQuickPhraseInput(localChatInput.value, item.prompt);
  if (!nextValue.trim()) return;
  localChatInput.value = nextValue;
  closeQuickPhrasePanel();
  nextTick(() => {
    const el = chatInputRef.value;
    if (!el) return;
    el.focus({ preventScroll: true });
    el.setSelectionRange(nextValue.length, nextValue.length);
  });
}

function selectQuickPhraseByIndex(index: number) {
  const list = quickPhrases.value;
  if (list.length === 0) return;
  const nextIndex = Math.max(0, Math.min(list.length - 1, index));
  quickPhraseFocusIndex.value = nextIndex;
  applyQuickPhrase(list[nextIndex]);
}

async function handleCreateQuickPhrase(draft: QuickPhraseDraft) {
  const created = await addQuickPhrase(draft);
  if (created) quickPhraseFocusIndex.value = Math.max(0, quickPhrases.value.length - 1);
}

async function handleUpdateQuickPhrase(payload: { id: string } & QuickPhraseDraft) {
  await updateQuickPhrase(payload.id, { name: payload.name, prompt: payload.prompt });
}

async function handleRemoveQuickPhrase(id: string) {
  await removeQuickPhrase(id);
  const total = quickPhrases.value.length;
  quickPhraseFocusIndex.value = total > 0 ? Math.min(quickPhraseFocusIndex.value, total - 1) : -1;
}

/** 表单收起后把焦点交回输入框：接着按上下键还能选，Enter 直接插入。 */
function focusChatInputAtEnd() {
  nextTick(() => {
    const el = chatInputRef.value;
    if (!el) return;
    el.focus({ preventScroll: true });
    const end = el.value.length;
    el.setSelectionRange(end, end);
  });
}

function closeMentionPanel() {
  mentionPanelOpen.value = false;
  mentionQuery.value = "";
  mentionFocusIndex.value = 0;
  mentionRange.value = null;
}

function removeSlashCommandChip(key: string) {
  emit("removeSlashCommand", String(key || "").trim());
}

/**
 * `/` 选中：吃掉输入框里的 `/词元`，指令本身交给上层挂成文本附件。
 * 指令不进输入框是口径——它是附件，不是草稿文本的一部分。
 */
/**
 * 胶囊的悬停提示：把这条指令真正要注入的正文原样摊开。
 *
 * 胶囊上只显示 `/名称`，用户没法判断这条到底会往对话里塞什么；
 * 悬停就能看到原文，包括内置项的英文正文与 skill 的注入文本。
 */
function slashCommandChipTip(command: ChatSlashCommand): string {
  // 悬停只看这条指令真正会附加进对话的正文，不再复述名字——胶囊里已经有名字了。
  return String(command.prompt || "").trim();
}

function applySlashCommand(command: ChatSlashCommand | undefined) {
  if (!command) return;
  const range = slashRange.value;
  const current = String(localChatInput.value || "");
  const before = range ? current.slice(0, range.start) : current;
  const after = range ? current.slice(range.end) : "";
  const nextValue = `${before}${after}`;
  if (range) localChatInput.value = nextValue;
  // 直接动作类指令点下就发生，不挂附件：挂上去反而要用户再点一次发送才会执行。
  if (command.action === "compact") {
    emit("trim-conversation");
  } else if (command.action === "planMode") {
    // 切换而不是打开：已经是计划模式时再选一次就是退出。
    emit("update:planModeEnabled", !props.planModeEnabled);
  } else if (command.action === "wheelchair") {
    emit("update:wheelchairModeEnabled", !props.wheelchairModeEnabled);
  } else {
    emit("attachSlashCommand", command);
  }
  closeSlashPanel();
  nextTick(() => {
    const el = chatInputRef.value;
    if (!el) return;
    el.focus({ preventScroll: true });
    const cursor = Math.min(before.length, nextValue.length);
    el.setSelectionRange(cursor, cursor);
  });
}

function selectSlashCommandByIndex(index: number) {
  const list = filteredSlashCommands.value;
  if (list.length === 0) return;
  const nextIndex = Math.max(0, Math.min(list.length - 1, index));
  slashFocusIndex.value = nextIndex;
  applySlashCommand(list[nextIndex]);
}

function moveSlashFocus(delta: number) {
  const list = filteredSlashCommands.value;
  if (list.length === 0) return;
  const next = slashFocusIndex.value + delta;
  slashFocusIndex.value = Math.max(0, Math.min(list.length - 1, next));
  nextTick(() => {
    const container = slashPanelScrollRef.value;
    if (!container) return;
    container
      .querySelector<HTMLElement>(`[data-slash-option-index="${slashFocusIndex.value}"]`)
      ?.scrollIntoView({ block: "nearest" });
  });
}

/**
 * `/` 触发：只在空行开头或空白之后算，路径与 URL 里的斜杠不弹面板。
 * skill 段是异步的，敲 `/` 时向上层要一次清单，到货后菜单自然变长，输入不受阻。
 */
function updateSlashCommandState() {
  const el = chatInputRef.value;
  if (!el || el.selectionStart !== el.selectionEnd) {
    closeSlashPanel();
    return;
  }
  // 读 DOM 上的值而不是受控 prop：输入法预输入期间 Vue 的 v-model 不回流，
  // prop 还是上屏前的旧文本，按它匹配等于「中文一打预输入，菜单就死了」。
  const value = String(el.value || "");
  const cursor = el.selectionStart ?? value.length;
  const trigger = findSlashCommandTrigger(value, cursor);
  if (!trigger) {
    closeSlashPanel();
    return;
  }
  slashRange.value = { start: trigger.start, end: trigger.end };
  slashQuery.value = trigger.query;
  slashFocusIndex.value = 0;
  if (filteredSlashCommands.value.length === 0) {
    closeSlashPanel();
    return;
  }
  slashPanelOpen.value = true;
  closeQuickPhrasePanel();
  emit("requestSlashCommands");
}

function removeSelectedMention(item: ChatMentionTarget | undefined) {
  if (!item) return;
  emit("removeMention", {
    agentId: String(item.agentId || "").trim(),
  });
  closeMentionPanel();
}

function applyMention(item: MentionOptionView | undefined) {
  if (!item || !item.mentionable || !mentionRange.value) return;
  const current = String(localChatInput.value || "");
  const before = current.slice(0, mentionRange.value.start);
  const after = current.slice(mentionRange.value.end);
  const nextValue = `${before}${after}`;
  localChatInput.value = nextValue;
  if (selectedMentions.value.some((entry) =>
    String(entry.agentId || "").trim() === String(item.agentId || "").trim()
  )) {
    emit("removeMention", {
      agentId: String(item.agentId || "").trim(),
    });
  } else {
    emit("addMention", {
      agentId: String(item.agentId || "").trim(),
      agentName: String(item.agentName || "").trim(),
      avatarUrl: String(item.avatarUrl || "").trim() || undefined,
    });
  }
  closeMentionPanel();
  nextTick(() => {
    const el = chatInputRef.value;
    if (!el) return;
    const cursor = Math.min(before.length, nextValue.length);
    el.focus();
    el.setSelectionRange(cursor, cursor);
  });
}

function selectMentionByIndex(index: number) {
  const list = filteredMentionOptions.value;
  if (list.length === 0) return;
  const nextIndex = Math.max(0, Math.min(list.length - 1, index));
  const target = list[nextIndex];
  if (!target.mentionable) return;
  mentionFocusIndex.value = nextIndex;
  applyMention(target);
}

function moveMentionFocus(delta: number) {
  const list = filteredMentionOptions.value;
  if (list.length === 0) return;
  let next = mentionFocusIndex.value + delta;
  while (next >= 0 && next < list.length && !list[next].mentionable) {
    next += delta;
  }
  if (next < 0 || next >= list.length) return;
  mentionFocusIndex.value = next;
  scrollMentionFocusIntoView();
}

function scrollMentionFocusIntoView() {
  nextTick(() => {
    const container = mentionPanelScrollRef.value;
    if (!container) return;
    const active = container.querySelector<HTMLElement>(`[data-mention-option-index="${mentionFocusIndex.value}"]`);
    active?.scrollIntoView({ block: "nearest" });
  });
}

function updateMentionState() {
  // 外部智能体会话里 @ 人格与引用议题都不适用：这套提示词由外部智能体自己拼，PAI 不参与
  if (props.externalAgentActive) {
    closeMentionPanel();
    return;
  }
  const el = chatInputRef.value;
  if (!el || el.selectionStart !== el.selectionEnd) {
    closeMentionPanel();
    return;
  }
  const value = String(el.value || "");
  const cursor = el.selectionStart ?? value.length;
  const beforeCursor = value.slice(0, cursor);
  const match = beforeCursor.match(/(?:^|\s)@([^\s@]*)$/);
  if (!match) {
    closeMentionPanel();
    return;
  }
  const query = match[1];
  mentionQuery.value = query;
  const atStart = cursor - 1 - query.length;
  mentionRange.value = { start: atStart, end: cursor };
  mentionPanelOpen.value = true;
  closeQuickPhrasePanel();
  const firstMentionable = filteredMentionOptions.value.findIndex((item) => item.mentionable);
  mentionFocusIndex.value = firstMentionable >= 0 ? firstMentionable : 0;
}

const filteredIssueOptions = computed(() =>
  sortKanbanIssueOptions(filterKanbanIssueOptions(props.kanbanIssues || [], issueQuery.value)),
);
/** 渲染用分组：组序按用户优先级，组内最新在上；每项带扁平下标，键盘导航仍走 filteredIssueOptions。 */
const issueOptionGroups = computed(() => groupKanbanIssueOptions(filteredIssueOptions.value));
const attachedIssueReferences = computed<KanbanIssueReference[]>(() =>
  Array.isArray(props.attachedIssueReferences) ? props.attachedIssueReferences : [],
);

function closeIssuePanel() {
  issuePanelOpen.value = false;
  issueQuery.value = "";
  issueFocusIndex.value = 0;
  issueRange.value = null;
}

function removeIssueReference(number: number) {
  emit("removeKanbanIssueReference", Number(number || 0));
  closeIssuePanel();
}

/** `#` 候选选中：吃掉输入框里的 `#词元`，再把议题交给上层那份引用列表。 */
function applyIssueOption(item: KanbanIssue | undefined) {
  if (!item) return;
  const range = issueRange.value;
  const current = String(localChatInput.value || "");
  const before = range ? current.slice(0, range.start) : current;
  const after = range ? current.slice(range.end) : "";
  if (range) localChatInput.value = `${before}${after}`;
  emit("attachKanbanIssueReference", item);
  closeIssuePanel();
  nextTick(() => {
    const el = chatInputRef.value;
    if (!el) return;
    const cursor = Math.min(before.length, `${before}${after}`.length);
    el.focus({ preventScroll: true });
    el.setSelectionRange(cursor, cursor);
  });
}

function selectIssueOptionByIndex(index: number) {
  const list = filteredIssueOptions.value;
  if (list.length === 0) return;
  const nextIndex = Math.max(0, Math.min(list.length - 1, index));
  issueFocusIndex.value = nextIndex;
  applyIssueOption(list[nextIndex]);
}

function moveIssueFocus(delta: number) {
  const list = filteredIssueOptions.value;
  if (list.length === 0) return;
  const next = issueFocusIndex.value + delta;
  issueFocusIndex.value = Math.max(0, Math.min(list.length - 1, next));
  nextTick(() => {
    const container = issuePanelScrollRef.value;
    if (!container) return;
    container
      .querySelector<HTMLElement>(`[data-issue-option-index="${issueFocusIndex.value}"]`)
      ?.scrollIntoView({ block: "nearest" });
  });
}

/** `#` 与 `@` 各按自己的词元判定，谁不匹配谁关面板，两个面板不会同时开着。 */
function updateIssueState() {
  // 外部智能体会话里不引用议题：那套上下文由外部智能体自己拼，PAI 议题传不进去
  if (props.externalAgentActive) {
    closeIssuePanel();
    return;
  }
  const el = chatInputRef.value;
  const options = props.kanbanIssues || [];
  if (!el || el.selectionStart !== el.selectionEnd || options.length === 0) {
    closeIssuePanel();
    return;
  }
  const value = String(el.value || "");
  const cursor = el.selectionStart ?? value.length;
  const trigger = findKanbanIssueTrigger(value, cursor);
  if (!trigger) {
    closeIssuePanel();
    return;
  }
  issueRange.value = { start: trigger.start, end: trigger.end };
  issueQuery.value = trigger.query;
  issueFocusIndex.value = 0;
  // 议题列表为空、或过滤后一条不剩时都不弹空面板。
  issuePanelOpen.value = filteredIssueOptions.value.length > 0;
  if (!issuePanelOpen.value) issueRange.value = null;
  if (issuePanelOpen.value) closeQuickPhrasePanel();
}

function selectConversationPreferredModel(id: string) {
  const nextId = String(id || "").trim();
  if (!nextId || nextId === activeModelDisplayId.value) return;
  localModelOptionId.value = nextId;
  emit("update:conversationPreferredApiConfigId", nextId);
}

function togglePlanMode() {
  if (!planModeToggleAllowed.value) return;
  const next = !props.planModeEnabled;
  emit("update:planModeEnabled", next);
  // 三种模式互斥：开一个就关掉另外两个
  if (next) {
    if (props.wheelchairModeEnabled) emit("update:wheelchairModeEnabled", false);
    if (props.goalActive) emit("stopGoalTask");
  }
  closeSlashPanel();
}

/** 模式按钮底色跟随当前生效的模式，没开模式时是普通幽灵按钮。 */
const modeButtonClass = computed(() => {
  if (props.goalActive) return "btn-primary";
  if (props.planModeEnabled) return "btn-ghost bg-info/15 text-info";
  if (props.wheelchairModeEnabled) return "btn-ghost bg-warning/15 text-warning";
  return "btn-ghost";
});

/** 模式按钮图标跟着生效的模式走：空模式是 ai-swap，开了哪个模式就用哪个图标。 */
const modeButtonIcon = computed<AppIconName>(() => {
  if (props.planModeEnabled) return "quill-write-02";
  if (props.wheelchairModeEnabled) return "wheelchair";
  if (props.goalActive) return "target";
  return "ai-art";
});

function toggleGoalSection() {
  goalSectionOpen.value = !goalSectionOpen.value;
}

watch(
  () => props.goalActive,
  (active) => {
    if (active) return;
    goalEditing.value = false;
    goalObjectiveDraft.value = "";
  },
);

function startGoalEdit() {
  if (props.frozen) return;
  goalObjectiveDraft.value = String(props.goalObjective || "").trim();
  goalEditing.value = true;
}

function cancelGoalEdit() {
  goalObjectiveDraft.value = "";
  goalEditing.value = false;
}

function submitGoalObjective() {
  const objective = goalObjectiveDraft.value.trim();
  if (!objective || props.frozen || props.goalDisabled) return;
  emit("startGoalTask", objective);
  goalObjectiveDraft.value = "";
  goalEditing.value = false;
  goalSectionOpen.value = false;
}

function toggleWheelchairMode() {
  const next = !props.wheelchairModeEnabled;
  emit("update:wheelchairModeEnabled", next);
  // 三种模式互斥：开一个就关掉另外两个
  if (next) {
    if (props.planModeEnabled) emit("update:planModeEnabled", false);
    if (props.goalActive) emit("stopGoalTask");
  }
  closeSlashPanel();
}

function fillWheelchairSuggestion(text: string) {
  const current = props.chatInput.trim();
  const next = current ? `${current}\n${text}` : text;
  emit("update:chatInput", next);
  emit("dismissWheelchairSuggestion");
}

function handleChatInputInput(event?: Event) {
  // 若浏览器在丢掉 compositionend 后继续派发非组合 input，主动自愈清掉卡死的 composing
  if (chatInputComposing.value && event && "isComposing" in event && (event as InputEvent).isComposing === false) {
    chatInputComposing.value = false;
  }
  updateMentionState();
  updateIssueState();
  updateSlashCommandState();
  applyNumberedListAfterDelete(event);
}

/**
 * 把一次纯文本编辑写进 textarea：只替换新旧文本的差异区间（公共前缀/后缀之外），
 * 优先用 execCommand('insertText') 写，这样编辑和光标移动都进浏览器原生
 * 撤销栈、且 @input 自然触发 v-model 同步；命令不可用时回退到直写响应式模型，
 * 并在 nextTick 恢复选区（直写会丢原生撤销记录，仅兜底时接受）。
 */
function applyNumberedListTextEdit(el: HTMLTextAreaElement, oldText: string, newText: string, cursor: number) {
  let prefixEnd = 0;
  const maxShared = Math.min(oldText.length, newText.length);
  while (prefixEnd < maxShared && oldText[prefixEnd] === newText[prefixEnd]) prefixEnd += 1;
  let suffixStartOld = oldText.length;
  let suffixStartNew = newText.length;
  while (
    suffixStartOld > prefixEnd &&
    suffixStartNew > prefixEnd &&
    oldText[suffixStartOld - 1] === newText[suffixStartNew - 1]
  ) {
    suffixStartOld -= 1;
    suffixStartNew -= 1;
  }
  const replacement = newText.slice(prefixEnd, suffixStartNew);
  el.setSelectionRange(prefixEnd, suffixStartOld);
  let applied = false;
  try {
    applied = document.execCommand("insertText", false, replacement);
  } catch {
    applied = false;
  }
  if (applied) {
    el.setSelectionRange(cursor, cursor);
    return;
  }
  localChatInput.value = newText;
  nextTick(() => {
    const target = chatInputRef.value;
    if (target) target.setSelectionRange(cursor, cursor);
  });
}

/**
 * 删除类输入（退格/向前删除）后：当前列表块自当前行起重排序号。
 * 只处理 deleteContentBackward/Forward——粘贴（insertFromPaste）、
 * 程序直写、组字期间的删除都不参与；execCommand 写回时触发的 insertText
 * 输入事件同样被这里跳过，不会递归。
 */
function applyNumberedListAfterDelete(event?: Event) {
  if (chatInputComposing.value) return;
  if (!event || !("inputType" in event)) return;
  const inputType = (event as InputEvent).inputType;
  if (inputType !== "deleteContentBackward" && inputType !== "deleteContentForward") return;
  const el = chatInputRef.value;
  if (!el || props.frozen) return;
  const result = applyAfterDelete({
    text: el.value,
    cursor: el.selectionStart ?? el.value.length,
    allowed: !chatInputComposing.value,
  });
  if (!result.handled || result.text === el.value) return;
  applyNumberedListTextEdit(el, el.value, result.text, result.cursor);
}

/** 从加号菜单往输入框光标处插入触发字符（@ / #），复用已有输入处理流程 */
function insertChatInputTrigger(char: string) {
  const el = chatInputRef.value;
  const value = localChatInput.value;
  const start = el?.selectionStart ?? value.length;
  const end = el?.selectionEnd ?? start;
  localChatInput.value = value.slice(0, start) + char + value.slice(end);
  nextTick(() => {
    const target = chatInputRef.value;
    if (target) {
      const pos = start + char.length;
      target.focus();
      target.setSelectionRange(pos, pos);
    }
    handleChatInputInput();
  });
}

function handleChatInputCompositionStart() {
  chatInputComposing.value = true;
}

function handleChatInputCompositionEnd() {
  chatInputComposing.value = false;
  chatInputCompositionEndedAt.value = performance.now();
}

function applyChatInputHistoryValue(value: string) {
  chatInputHistoryApplying.value = true;
  localChatInput.value = value;
  nextTick(() => {
    chatInputHistoryApplying.value = false;
    const el = chatInputRef.value;
    if (!el) return;
    const cursor = value.length;
    el.setSelectionRange(cursor, cursor);
  });
}

function canNavigateHistory(el: HTMLTextAreaElement, direction: "up" | "down"): boolean {
  if (el.selectionStart !== el.selectionEnd) return false;
  if (direction === "up") return el.selectionStart === 0;
  return el.selectionStart === el.value.length;
}

function navigateChatInputHistory(direction: "up" | "down"): boolean {
  const list = chatInputHistory.value;
  if (list.length === 0) return false;
  if (direction === "up") {
    if (chatInputHistoryCursor.value === -1) {
      chatInputHistoryDraft.value = localChatInput.value;
      chatInputHistoryCursor.value = 0;
      applyChatInputHistoryValue(list[0]);
      return true;
    }
    if (chatInputHistoryCursor.value < list.length - 1) {
      chatInputHistoryCursor.value += 1;
      applyChatInputHistoryValue(list[chatInputHistoryCursor.value]);
      return true;
    }
    return false;
  }
  if (chatInputHistoryCursor.value === -1) return false;
  if (chatInputHistoryCursor.value === 0) {
    chatInputHistoryCursor.value = -1;
    const draft = chatInputHistoryDraft.value;
    chatInputHistoryDraft.value = "";
    applyChatInputHistoryValue(draft);
    return true;
  }
  chatInputHistoryCursor.value -= 1;
  applyChatInputHistoryValue(list[chatInputHistoryCursor.value]);
  return true;
}

function recordSentTextIfNeeded(rawText: string) {
  const text = String(rawText || "").trim();
  if (!text) return;
  setTimeout(() => {
    if (String(props.chatInput || "").trim()) return;
    pushChatInputHistory(text);
  }, 0);
}

function handleSendChat() {
  if (props.readOnly) return;
  const plainText = String(localChatInput.value || "").trim();
  emit("sendChat");
  recordSentTextIfNeeded(plainText);
  closeSlashPanel();
  closeMentionPanel();
  closeIssuePanel();
  // 手机端回车/点发送后收起软键盘：桌面端保持聚焦，方便连着打字。
  if (isMobileDevice()) {
    chatInputRef.value?.blur();
  }
}

function handleWindowKeydown(event: KeyboardEvent) {
  if (props.readOnly || event.defaultPrevented || event.isComposing || event.repeat) return;
  // 快捷短语面板的键盘导航挂在窗口上：用鼠标点过某一项、或刚关掉表单让焦点落回 body 之后，
  // 上下键与 Enter 仍要能选，不能只有「焦点恰好在输入框里」才响应。
  // 面板表单里打字时除外——那里的上下键与 Enter 属于编辑内容。
  if (quickPhrasePanelOpen.value) {
    const target = event.target instanceof HTMLElement ? event.target : null;
    if (!target?.closest("[data-quick-phrase-form]")) {
      if (event.key === "ArrowUp" || event.key === "ArrowDown") {
        event.preventDefault();
        moveQuickPhraseFocus(event.key === "ArrowUp" ? -1 : 1);
        return;
      }
      if (event.key === "Enter" && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
        event.preventDefault();
        selectQuickPhraseByIndex(quickPhraseFocusIndex.value);
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        closeQuickPhrasePanel();
        focusChatInputAtEnd();
        return;
      }
      // 点过列表项之后焦点在面板里的按钮上，Tab 也要能关面板，而不是把焦点一路 tab 出去。
      if (event.key === "Tab" && !event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey) {
        event.preventDefault();
        closeQuickPhrasePanel();
        focusChatInputAtEnd();
        return;
      }
    }
  }
  if (event.key !== "Tab" || !event.shiftKey || event.ctrlKey || event.altKey || event.metaKey) return;
  if (!planModeToggleAllowed.value) return;
  const activeElement = document.activeElement;
  const textareaFocused = !!chatInputRef.value && activeElement === chatInputRef.value;
  const composerFocused = !!composerRootRef.value && activeElement === composerRootRef.value;
  if (!textareaFocused && !composerFocused) return;
  event.preventDefault();
  togglePlanMode();
}

function handleChatInputFocus() {
  if (props.composerScope) {
    registerChatComposerFocus(props.composerScope);
  }
}

function handleChatInputBlur() {
  chatInputComposing.value = false;
  chatInputCompositionEndedAt.value = 0;
  if (props.composerScope) {
    clearChatComposerFocus(props.composerScope);
  }
}

function handleChatInputKeydown(event: KeyboardEvent) {
  const hasUnsyncedDomValue = Boolean(chatInputRef.value && chatInputRef.value.value !== localChatInput.value);
  if (
    imeEnterConfirmsComposition(
      event,
      chatInputComposing.value,
      chatInputCompositionEndedAt.value,
      performance.now(),
      hasUnsyncedDomValue,
    )
  ) {
    return;
  }
  if (event.key === "Escape") {
    const hadMention = mentionPanelOpen.value;
    const hadIssue = issuePanelOpen.value;
    const hadSlash = slashPanelOpen.value;
    const hadQuickPhrase = quickPhrasePanelOpen.value;
    const hadSendMode = sendModeMenuOpen.value;
    if (hadMention || hadIssue || hadSlash || hadQuickPhrase || hadSendMode) {
      event.preventDefault();
      if (hadMention) closeMentionPanel();
      if (hadIssue) closeIssuePanel();
      if (hadSlash) closeSlashPanel();
      if (hadQuickPhrase) closeQuickPhrasePanel();
      if (hadSendMode) sendModeMenuOpen.value = false;
      return;
    }
  }
  if (issuePanelOpen.value) {
    if (event.key === "ArrowUp") {
      event.preventDefault();
      moveIssueFocus(-1);
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveIssueFocus(1);
      return;
    }
    if (event.key === "Enter" && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
      event.preventDefault();
      selectIssueOptionByIndex(issueFocusIndex.value);
      return;
    }
  }
  if (mentionPanelOpen.value) {
    if (event.key === "Escape") {
      event.preventDefault();
      closeMentionPanel();
      closeSlashPanel();
      sendModeMenuOpen.value = false;
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      moveMentionFocus(-1);
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveMentionFocus(1);
      return;
    }
    if (event.key === "Enter" && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
      event.preventDefault();
      selectMentionByIndex(mentionFocusIndex.value);
      return;
    }
  }
  // Tab：打开快捷短语面板。裸 Tab 在输入框里本来没有别的用途（Shift+Tab 走计划模式那条独立分支）。
  if (event.key === "Tab" && !event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey) {
    event.preventDefault();
    toggleQuickPhrasePanel();
    return;
  }
  if (quickPhrasePanelOpen.value) {
    if (event.key === "ArrowUp") {
      event.preventDefault();
      moveQuickPhraseFocus(-1);
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveQuickPhraseFocus(1);
      return;
    }
    if (event.key === "Enter" && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
      event.preventDefault();
      selectQuickPhraseByIndex(quickPhraseFocusIndex.value);
      return;
    }
  }
  if (slashPanelOpen.value) {
    if (event.key === "ArrowUp") {
      event.preventDefault();
      moveSlashFocus(-1);
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveSlashFocus(1);
      return;
    }
    if (event.key === "Enter" && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
      event.preventDefault();
      selectSlashCommandByIndex(slashFocusIndex.value);
      return;
    }
  }
  if (event.key === "Escape" && showStopAction.value) {
    event.preventDefault();
    emit("stopChat");
    return;
  }
  const ctrlEnterPressed = event.key === "Enter" && event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
  const plainEnterPressed = event.key === "Enter" && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
  // Alt+S 兜底发送：无论当前发送模式，始终可用（输入法组合中除外）
  const altSPressed = event.key.toLowerCase() === "s" && event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.isComposing;
  if (altSPressed) {
    if (props.frozen) return;
    event.preventDefault();
    handleSendChat();
    return;
  }
  // 序号列表自动补充（纯函数在 ../editor/numbered-list）：裸 Enter 在列表项内续号、
  // 空项回车清前缀，这两种情况消费掉按键。两种发送模式都拦：Ctrl+Enter 模式下裸 Enter
  // 本来就是换行，换成「换行 + 下一个序号」正是自动补充要的效果，Ctrl+Enter 发送不受影响。
  // 退格紧跟前缀末尾时整段删前缀退出列表。
  const numberedListAllowed = !chatInputComposing.value && !event.isComposing;
  const numberedListEl = chatInputRef.value;
  if (plainEnterPressed && numberedListEl && !props.frozen) {
    const result = applyNumberedListKeydown({
      text: numberedListEl.value,
      selectionStart: numberedListEl.selectionStart ?? numberedListEl.value.length,
      selectionEnd: numberedListEl.selectionEnd ?? numberedListEl.selectionStart ?? numberedListEl.value.length,
      key: "Enter",
      allowed: numberedListAllowed,
    });
    if (result.handled) {
      event.preventDefault();
      applyNumberedListTextEdit(numberedListEl, numberedListEl.value, result.text, result.cursor);
      return;
    }
  }
  if (
    event.key === "Backspace" &&
    !event.ctrlKey &&
    !event.altKey &&
    !event.metaKey &&
    numberedListEl &&
    !props.frozen
  ) {
    const result = applyNumberedListKeydown({
      text: numberedListEl.value,
      selectionStart: numberedListEl.selectionStart ?? numberedListEl.value.length,
      selectionEnd: numberedListEl.selectionEnd ?? numberedListEl.selectionStart ?? numberedListEl.value.length,
      key: "Backspace",
      allowed: numberedListAllowed,
    });
    if (result.handled) {
      event.preventDefault();
      applyNumberedListTextEdit(numberedListEl, numberedListEl.value, result.text, result.cursor);
      return;
    }
  }
  if (sendMode.value === "ctrl_enter") {
    if (ctrlEnterPressed) {
      if (props.frozen) return;
      event.preventDefault();
      handleSendChat();
      return;
    }
    // Ctrl+Enter 模式：普通 Enter 保留为换行
    if (plainEnterPressed) return;
  } else if (plainEnterPressed) {
    if (props.frozen) return;
    event.preventDefault();
    handleSendChat();
    return;
  }
  if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
  if (event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return;
  const el = chatInputRef.value;
  if (!el) return;
  const direction = event.key === "ArrowUp" ? "up" : "down";
  if (!canNavigateHistory(el, direction)) return;
  if (navigateChatInputHistory(direction)) {
    event.preventDefault();
  }
}

function clipboardImagePreviewSrc(image: BinaryAttachment): string {
  const previewDataUrl = String(image?.previewDataUrl || "").trim();
  if (previewDataUrl.startsWith("data:image/")) return previewDataUrl;
  const mime = String(image?.mime || "").trim().toLowerCase();
  const bytesBase64 = String(image?.bytesBase64 || "").trim();
  if (!mime.startsWith("image/") || !bytesBase64) return "";
  return `data:${mime};base64,${bytesBase64}`;
}

/** 点开缩略图：图片放大这件事只在上层有一份实现，这里只上报名单里的那一张 */
function previewPanelAttachmentImage(index: number) {
  const item = panelAttachmentImages.value[index];
  if (!item) return;
  emit("previewAttachmentImage", {
    mime: item.mime,
    dataUrl: item.previewDataUrl,
    localPath: item.localPath,
  });
}

function removeClipboardImageAt(index: number) {
  emit("removeClipboardImage", index);
  void nextTick(() => focusInput({ preventScroll: true }));
}

function avatarInitial(name: string): string {
  const text = String(name || "").trim();
  if (!text) return "?";
  return text[0].toUpperCase();
}

function mentionDisplayLabel(target: Pick<ChatMentionTarget, "agentName">): string {
  return String(target?.agentName || "").trim();
}

function isMentionSelected(target: Pick<ChatMentionTarget, "agentId"> | undefined): boolean {
  const agentId = String(target?.agentId || "").trim();
  if (!agentId) return false;
  return selectedMentions.value.some((item) =>
    String(item.agentId || "").trim() === agentId
  );
}

const recallInFlightEventIds = new Set<string>();
const recallHandledEventIds = new Set<string>();

async function handleRecallToInput(event: {
  source?: string;
  messagePreview?: string;
  messageText?: string;
  id?: string;
  queueMode?: "normal" | "guided" | "reminder";
}) {
  if (props.queueEventsOverride !== undefined && props.queueEventsOverride !== null) {
    emit("queueRecall", event as ChatQueueEvent);
    nextTick(() => focusInput({ preventScroll: true }));
    return;
  }
  if (event.source === "user" && event.queueMode !== "guided" && event.id) {
    const eventId = event.id;
    if (recallHandledEventIds.has(eventId) || recallInFlightEventIds.has(eventId)) return;
    recallInFlightEventIds.add(eventId);
    try {
      const result = await recallQueueEvent(eventId);
      if (result.removed) {
        recallHandledEventIds.add(eventId);
        localChatInput.value = result.messageText || event.messageText || event.messagePreview || "";
        const recalledImages = await splitRecalledImageAttachments(result.attachments, async (path) => {
          const data = await readTransportChatImage({ path, original: true });
          return String(data?.dataUrl || "");
        });
        props.clipboardImages.push(
          ...buildRecalledClipboardImages(result.images),
          ...recalledImages.images,
        );
        props.queuedAttachmentNotices.push(...buildRecalledAttachmentNotices(recalledImages.attachments));
        nextTick(() => focusInput({ preventScroll: true }));
      }
    } finally {
      recallInFlightEventIds.delete(eventId);
    }
  }
}

function handleQueueMarkGuided(eventId: string) {
  if (props.queueEventsOverride !== undefined && props.queueEventsOverride !== null) {
    emit("queueMarkGuided", eventId);
    nextTick(() => focusInput({ preventScroll: true }));
    return;
  }
  markGuided(eventId);
  nextTick(() => focusInput({ preventScroll: true }));
}

function handleQueueSetHeld(payload: { eventId: string; held: boolean }) {
  const eventId = String(payload?.eventId || "").trim();
  if (!eventId) return;
  if (props.queueEventsOverride !== undefined && props.queueEventsOverride !== null) {
    emit("queueSetHeld", { eventId, held: payload.held });
    nextTick(() => focusInput({ preventScroll: true }));
    return;
  }
  setHeld(eventId, payload.held);
  nextTick(() => focusInput({ preventScroll: true }));
}

function handleQueueMoveEvent(payload: { eventId: string; beforeEventId: string | null }) {
  const eventId = String(payload?.eventId || "").trim();
  if (!eventId) return;
  const beforeEventId = payload.beforeEventId ? String(payload.beforeEventId).trim() : null;
  if (props.queueEventsOverride !== undefined && props.queueEventsOverride !== null) {
    emit("queueMoveEvent", { eventId, beforeEventId });
    return;
  }
  void moveQueueEvent(eventId, beforeEventId);
}

function focusInput(options?: FocusOptions) {
  chatInputRef.value?.focus(options);
}

defineExpose({
  focusInput,
});

onMounted(() => {
  loadChatInputHistory();
  loadSendMode();
  window.addEventListener("keydown", handleWindowKeydown);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleWindowKeydown);
});

watch(
  () => props.chatInput,
  (nextValue, prevValue) => {
    if (!chatInputHistoryApplying.value && nextValue !== prevValue && chatInputHistoryCursor.value !== -1) {
      chatInputHistoryCursor.value = -1;
      chatInputHistoryDraft.value = "";
    }
    // 自身 input/paste 触发的回声已在 handleChatInputInput 更新过提及状态，跳过重复 DOM 读取
    if (lastEmittedChatInput !== null && nextValue === lastEmittedChatInput) {
      lastEmittedChatInput = null;
      return;
    }
    lastEmittedChatInput = null;
    nextTick(() => {
      updateMentionState();
    });
  },
);

watch(
  () => props.activeConversationId,
  () => {
    closeSlashPanel();
    closeMentionPanel();
  },
);

watch(
  () => slashCommandList.value.map((item) => item.key).join("|"),
  () => {
    const list = filteredSlashCommands.value;
    if (list.length === 0) {
      slashFocusIndex.value = 0;
      slashPanelOpen.value = false;
      return;
    }
    if (slashFocusIndex.value >= list.length) {
      slashFocusIndex.value = list.length - 1;
    }
  },
);

watch(
  () => props.selectedMentions.map((item) => item.agentId).join("|"),
  () => {
    closeMentionPanel();
  },
);
</script>

<style scoped>
/* 指令胶囊的悬停提示：正文是多行英文，daisyUI 默认 white-space: normal 会把换行压平，
   这里放开换行并左对齐，长句才读得下去。 */
/* 高度由浏览器在正常排版里算：不置 auto、不读 scrollHeight，
   打字时不再触发强制同步布局。上下限写死，超出在框内滚动。 */
.pai-chat-composer-input {
  field-sizing: content;
  min-height: 24px;
  max-height: 160px;
  overflow-y: auto;
}

/* 老引擎没有 field-sizing 时退化成固定三行 + 框内滚动：
   宁可不能自动增高，也不回到每键强制布局。 */
@supports not (field-sizing: content) {
  .pai-chat-composer-input {
    min-height: 72px;
  }
}

.chat-input-no-focus::-webkit-scrollbar {
  display: none;
}
.chat-input-no-focus {
  scrollbar-width: none;
}
</style>
