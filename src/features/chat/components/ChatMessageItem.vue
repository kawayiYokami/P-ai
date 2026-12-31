<template>
  <div
    ref="messageRootRef"
    :data-message-id="String(block.id || '')"
    :data-message-role="isOwnMessage(block) ? 'user' : block.role"
    :data-active-turn-user="activeTurnUser ? 'true' : undefined"
    :class="[
      'pai-chat-message-row group/user-turn relative rounded-2xl transition-colors',
      mobileView ? 'pai-chat-message-row-mobile' : (assistantBubbleBackgroundEnabled ? 'px-5' : 'px-8'),
      isOwnMessage(block) ? 'pai-chat-message-row-own' : 'pai-chat-message-row-other',
      isOwnMessage(block) && compactWithPrevious ? 'pai-message-continued' : '',
      selectionModeEnabled ? 'pai-chat-message-row-selectable' : '',
      selectionModeEnabled && selected ? 'pai-message-selected bg-neutral/10 ring-1 ring-neutral/20 shadow-sm' : '',
    ]"
    @click="handleSelectionRowClick"
    @contextmenu="openContextMenu($event)"
  >
    <div
      v-if="selectionModeEnabled"
      :class="[
        'pai-message-selection-control',
        isOwnMessage(block) ? 'pai-message-selection-control-right' : 'pai-message-selection-control-left',
      ]"
    >
      <button
        type="button"
        data-selection-ignore="true"
        class="inline-flex h-4 w-4 items-center justify-center rounded-sm border transition-colors"
        :class="selected
          ? 'border-primary bg-primary text-primary-content'
          : 'border-base-300 bg-base-100 text-transparent hover:border-primary/60'"
        :title="selected ? t('chat.messageItem.cancelSelect') : t('chat.messageItem.selectMessage')"
        @click.stop="emit('toggleMessageSelected', selectionKey)"
      >
        <span class="text-xs leading-none">✓</span>
      </button>
    </div>
    <ChatBubbleShell
      class="pai-theme-dialog"
      :data-pai-theme-empty="bubbleContentEmpty(block) || undefined"
      :tone="messageShellTone(block)"
      :name="displayName"
      :avatar-url="avatarUrl"
      :avatar-placeholder="!!block.remoteImOrigin"
      :streaming="!!remoteImHeaderStatusText"
      :streaming-text="remoteImHeaderStatusText"
      :wide="assistantNeedsWideBubble"
      :content-empty="bubbleContentEmpty(block)"
      :show-activity="showActivitySummary(block)"
      :plain-body="!assistantBubbleBackgroundEnabled"
    >
      <!-- activity 插槽必须常驻。流式结束那一帧 showActivitySummary 会从 false 翻 true
           （纯正文回答没有思考与工具，走的是 `return !block.isStreaming` 分支），
           用 template v-if 会让气泡容器在那一帧增删子节点，Blink 从公共祖先往下重算
           整棵子树样式，markdown 全文节点全要走一遍——18K 实测单帧 55.9ms。
           显隐交给 ChatBubbleShell 的 showActivity，只切 display。 -->
      <template #activity>
        <div
          v-memo="activityPanelMemoKey(block)"
          class="flex flex-col opacity-90"
        >
          <button
            type="button"
            class="group flex min-h-0 w-full items-center gap-1.5 px-0 py-0.5 text-left text-xs font-normal text-base-content/55"
            :class="showActivityPanel(block) ? 'cursor-pointer' : 'cursor-default pointer-events-none'"
            :aria-expanded="showActivityPanel(block) ? activityPanelOpen(block) : undefined"
            data-selection-ignore="true"
            @click="toggleActivityPanel(block)"
          >
              <!-- 内容不设 flex-1：箭头要紧跟文字后面，而不是被推到行尾 -->
              <span class="flex min-w-0 items-center gap-1.5">
                <!-- 外壳常驻：盒子几何与字体度量全在外壳上，只有「运行中」挂胶囊修饰类。
                     两态共用同一套度量，所以从运行中切到完成时高度不变、下面的正文不跳。 -->
                <span
                  class="pai-status-capsule"
                  :class="{ 'pai-status-capsule--streaming': block.isStreaming }"
                >
                  <!-- 流式中：已思考（X）· 用时 N · 当前状态，三段固定在一行，只有第三段随状态换 -->
                  <template v-if="block.isStreaming">
                    <AppLoading size="0.62rem" />
                    <span class="pai-status-capsule-text shrink-0">{{ t("chat.messageItem.thought") }}{{ streamingReasoningText }}</span>
                    <span v-if="statusElapsedText" class="pai-status-capsule-text shrink-0">·</span>
                    <span v-if="statusElapsedText" class="pai-status-capsule-text shrink-0">{{ statusElapsedText }}</span>
                    <span v-if="streamingStepText" class="pai-status-capsule-text shrink-0">·</span>
                    <span v-if="streamingStepText" class="pai-status-capsule-text shrink-0">{{ streamingStepText }}</span>
                    <span v-if="statusMainText" class="pai-status-capsule-text shrink-0">·</span>
                    <span v-if="statusMainText" class="pai-status-capsule-text">{{ statusMainText }}</span>
                  </template>
                  <!-- 完成后：回到原来的过程条，形态不变 -->
                  <template v-else>
                    <span v-if="hasActivityReasoning(block)" class="shrink-0 tabular-nums">
                      {{ t("chat.messageItem.thought") }} <AnimatedCountText :target="block.activityReasoningCharCount || 0" />
                    </span>
                    <span v-else-if="!activityToolCountsLabel(block)" class="shrink-0">
                      {{ t("chat.messageItem.notThought") }}
                    </span>
                    <span v-if="hasActivityReasoning(block) && activityToolCountsLabel(block)" class="shrink-0 text-base-content/40">·</span>
                    <span
                      v-if="activityToolCountsLabel(block)"
                      class="pai-status-capsule-text text-base-content/55"
                    >
                      {{ activityToolCountsLabel(block) }}
                    </span>
                  </template>
                </span>
              </span>
              <!-- 箭头只在悬停这一行时露出来，平时不占视觉 -->
              <AppIcon
                name="chevron-right"
                v-if="showActivityPanel(block)"
                class="h-3.5 w-3.5 shrink-0 opacity-0 transition-all duration-150 group-hover:opacity-60"
                :class="{ 'rotate-90': activityPanelOpen(block) }"
              />
          </button>
        </div>
      </template>
      <template #activity-panel>
        <div v-memo="activityPanelMemoKey(block)" class="min-w-0">
          <!-- 展开/收起走纯 CSS grid 行轨道过渡（与 CollapsibleGroup 同款）：
               快速连点只切换目标类，浏览器从当前帧原地反转，不需要 rAF 或定时器兜底。 -->
          <div
            v-if="showActivityPanel(block)"
            class="pai-activity-panel-shell"
            :class="{ 'is-open': activityPanelOpen(block) }"
            @transitionend="onActivityPanelTransitionEnd"
          >
            <div class="pai-activity-panel-inner">
              <div
                v-if="activityPanelOpen(block) || activityClosing"
                class="px-0 pb-1 text-xs text-base-content"
                @click="emit('assistantLinkClick', $event)"
              >
                <!-- 按钮锚在这块盒子底部（absolute），不再 sticky 到外层滚动容器：
                     流式期间盒子高度、贴底滚动、虚拟列表每帧都在变，sticky 的参照每帧重算，按钮就跟着跳。
                     盒子加 relative 提供定位参照；`span` 里的变量既给时间线留出按钮高度的底部留白，
                     也保证「留白 = 按钮实际高」只有一个数字。 -->
                <div class="relative flex flex-col [--pai-activity-collapse-h:2rem]" data-activity-panel-box>
                  <ActivityTimeline
                    class="pb-[var(--pai-activity-collapse-h)]"
                    :style="activityMaskStyle"
                    :items="presentedActivityItems"
                    :dark="markdownIsDark"
                    :state="activityTimelineState"
                    :selection-mode="props.selectionModeEnabled"
                    :conversation-id="props.activeConversationId"
                    :message-id="activityMessageId"
                    :agent-name-map="props.agentNameMap"
                    :follow-height="props.block.isStreaming === true"
                    :force-tool-body="props.forceActivityExpanded === true"
                    @item-expanded="onTimelineItemExpanded"
                    @open-image-preview="handleOpenImagePreview"
                  />
                  <div class="absolute inset-x-0 bottom-0 z-10 px-1">
                    <button
                      type="button"
                      class="flex h-7 w-full items-center justify-center rounded-full border border-base-content/10 bg-base-200 text-xs text-base-content/60 transition-colors hover:border-base-content/20 hover:bg-base-300 hover:text-base-content"
                      data-selection-ignore="true"
                      @pointerdown.stop.prevent="closeActivityPanel"
                      @click.stop
                    >
                      {{ t("common.collapse") }}
                    </button>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </template>

      <template v-if="!isOwnMessage(block)">
        <div
          v-if="!showAssistantPreStreamingDots(block)"
          ref="assistantBubbleRef"
          class="assistant-markdown pai-assistant-bubble max-w-full"
          :class="{ 'pai-assistant-bubble-wide': assistantNeedsWideBubble }"
          :data-bubble-background="assistantBubbleBackgroundEnabled ? 'on' : 'off'"
        >
          <div v-if="assistantRenderedText">
            <div
              v-if="plainMarkdownDebugEnabled"
              @click="emit('assistantLinkClick', $event)"
            >
              <PlainMarkdownRenderer :text="assistantRenderedText" />
            </div>
            <div v-else ref="markdownContainerRef">
              <div class="pai-assistant-segment-list">
                <div class="pai-assistant-segment pai-assistant-segment-text">
                  <AppMarkdownRenderer
                    class="pai-markdown-content max-w-none"
                    :text="assistantRenderedText"
                    :is-dark="markdownIsDark"
                    :streaming="!!block.isStreaming"
                    :local-image-base-path="currentWorkspaceRootPath"
                    :message-id="markdownMessageId"
                    @math-context-menu="openMathContextMenu"
                    @open-image-preview="handleOpenImagePreview"
                    @click="handleAssistantLinkClick"
                  />
                </div>
              </div>
            </div>
          </div>
          <div v-if="block.images.length > 0" :class="block.taskTrigger || block.text ? 'mt-2 grid gap-1' : 'grid gap-1'">
            <template v-for="(img, idx) in effectiveImages" :key="`${block.id}-img-${idx}`">
              <img
                v-if="isImageMime(img.mime) && resolvedImageSrc(img, idx)"
                :src="resolvedImageSrc(img, idx)"
                loading="lazy"
                decoding="async"
                class="rounded max-h-28 object-contain bg-base-100/40 cursor-zoom-in"
                @click.stop="openResolvedImagePreview(img, idx)"
              />
              <button
                v-else-if="isImageMime(img.mime) && img.remoteMediaUrl"
                type="button"
                class="flex h-28 w-28 flex-col items-center justify-center gap-1 rounded border border-dashed border-base-300 bg-base-200/50 px-2 text-center text-xs text-base-content/60 transition-colors hover:bg-base-200/80 hover:text-base-content/80 disabled:opacity-70"
                :title="img.remoteMediaUrl"
                :disabled="remoteImageStatus(idx) === 'downloading'"
                @click.stop="downloadRemoteImage(img, idx)"
              >
                <AppIcon
                  :name="remoteImageStatus(idx) === 'failed' ? 'refresh-cw' : 'download'"
                  class="size-4"
                  aria-hidden="true"
                />
                <span class="leading-tight">{{ remoteImageDraftText(idx) }}</span>
              </button>
              <div
                v-else-if="isImageMime(img.mime)"
                class="flex h-28 w-28 items-center justify-center rounded bg-base-200/70 text-xs text-base-content/55"
              >
                <AppLoading size="xs" class="mr-2" />
                <span>{{ t('chat.messageItem.imageLoading') }}</span>
              </div>
              <ChatAttachmentItem
                v-else-if="isPdfMime(img.mime)"
                :attachment="{ kind: 'file', label: 'PDF' }"
              />
            </template>
          </div>
          <div v-if="block.audios.length > 0" :class="block.taskTrigger || block.text || block.images.length > 0 ? 'mt-2 flex flex-col gap-1' : 'flex flex-col gap-1'">
            <template v-for="(aud, idx) in effectiveAudios" :key="`${block.id}-aud-${idx}`">
              <ChatAttachmentItem
                v-if="aud.remoteMediaUrl"
                :attachment="{ kind: 'audio', label: aud.name ? displayFileName(aud.name) : t('chat.voice', { index: idx + 1 }), detail: remoteAudioDraftText(idx) }"
                :interactive="true"
                :title="aud.remoteMediaUrl"
                @activate="downloadRemoteAudio(aud, idx)"
              >
                <template #leading>
                  <AppIcon
                    :name="remoteAudioStatus(idx) === 'failed' ? 'refresh-cw' : 'download'"
                    class="size-3.5"
                    aria-hidden="true"
                  />
                </template>
              </ChatAttachmentItem>
              <ChatAttachmentItem
                v-else
                :attachment="{ kind: 'audio', label: aud.name ? displayFileName(aud.name) : t('chat.voice', { index: idx + 1 }) }"
                :interactive="true"
                :playing="playingAudioId === `${block.id}-aud-${idx}`"
                @activate="emit('toggleAudioPlayback', { id: `${block.id}-aud-${idx}`, audio: aud })"
              />
            </template>
          </div>
          <div
            v-if="block.attachmentFiles.length > 0"
            :class="block.taskTrigger || block.text || block.images.length > 0 || block.audios.length > 0 ? 'mt-2 flex flex-wrap gap-1' : 'flex flex-wrap gap-1'"
          >
            <ChatAttachmentItem
              v-for="(file, idx) in block.attachmentFiles"
              :key="`${block.id}-file-${idx}`"
              :attachment="{ kind: 'file', label: displayFileName(file.fileName, file.path) }"
              :interactive="true"
              :title="file.path"
              @activate="openAttachmentPath(file.path)"
            />
          </div>
        </div>
      </template>

      <template v-else>
        <div class="pai-user-message-content">
          <div
            v-if="!!ownMessageDisplayText(block).trim()"
            class="whitespace-pre-wrap break-all"
            style="overflow-wrap: anywhere;"
          >{{ ownMessageDisplayText(block) }}</div>
          <div
            v-if="block.extraTextReferences && block.extraTextReferences.length > 0"
            :class="block.text ? 'mt-2 flex flex-wrap justify-end gap-1' : 'flex flex-wrap justify-end gap-1'"
          >
            <ChatAttachmentItem
              v-for="(reference, idx) in block.extraTextReferences"
              :key="`${block.id}-extra-ref-${idx}`"
              :attachment="{ kind: 'context', label: extraTextReferenceDisplayParts(reference.text).fileName, detail: extraTextReferenceDisplayParts(reference.text).lineSuffix, icon: slashCommandIconFromText(reference.text) }"
            />
          </div>
          <div v-if="block.images.length > 0" :class="block.taskTrigger || block.text ? 'mt-2 grid justify-items-end gap-1' : 'grid justify-items-end gap-1'">
            <template v-for="(img, idx) in effectiveImages" :key="`${block.id}-img-${idx}`">
              <img
                v-if="isImageMime(img.mime) && resolvedImageSrc(img, idx)"
                :src="resolvedImageSrc(img, idx)"
                loading="lazy"
                decoding="async"
                class="rounded max-h-28 object-contain bg-base-100/40 cursor-zoom-in"
                @click.stop="openResolvedImagePreview(img, idx)"
              />
              <button
                v-else-if="isImageMime(img.mime) && img.remoteMediaUrl"
                type="button"
                class="flex h-28 w-28 flex-col items-center justify-center gap-1 rounded border border-dashed border-base-300 bg-base-200/50 px-2 text-center text-xs text-base-content/60 transition-colors hover:bg-base-200/80 hover:text-base-content/80 disabled:opacity-70"
                :title="img.remoteMediaUrl"
                :disabled="remoteImageStatus(idx) === 'downloading'"
                @click.stop="downloadRemoteImage(img, idx)"
              >
                <AppIcon
                  :name="remoteImageStatus(idx) === 'failed' ? 'refresh-cw' : 'download'"
                  class="size-4"
                  aria-hidden="true"
                />
                <span class="leading-tight">{{ remoteImageDraftText(idx) }}</span>
              </button>
              <div
                v-else-if="isImageMime(img.mime)"
                class="flex h-28 w-28 items-center justify-center rounded bg-base-200/70 text-xs text-base-content/55"
              >
                <AppLoading size="xs" class="mr-2" />
                <span>{{ t('chat.messageItem.imageLoading') }}</span>
              </div>
              <ChatAttachmentItem
                v-else-if="isPdfMime(img.mime)"
                :attachment="{ kind: 'file', label: 'PDF' }"
              />
            </template>
          </div>
          <div v-if="block.audios.length > 0" :class="block.taskTrigger || block.text || block.images.length > 0 ? 'mt-2 flex flex-col items-end gap-1' : 'flex flex-col items-end gap-1'">
            <template v-for="(aud, idx) in effectiveAudios" :key="`${block.id}-aud-${idx}`">
              <ChatAttachmentItem
                v-if="aud.remoteMediaUrl"
                :attachment="{ kind: 'audio', label: aud.name ? displayFileName(aud.name) : t('chat.voice', { index: idx + 1 }), detail: remoteAudioDraftText(idx) }"
                :interactive="true"
                :title="aud.remoteMediaUrl"
                @activate="downloadRemoteAudio(aud, idx)"
              >
                <template #leading>
                  <AppIcon
                    :name="remoteAudioStatus(idx) === 'failed' ? 'refresh-cw' : 'download'"
                    class="size-3.5"
                    aria-hidden="true"
                  />
                </template>
              </ChatAttachmentItem>
              <ChatAttachmentItem
                v-else
                :attachment="{ kind: 'audio', label: aud.name ? displayFileName(aud.name) : t('chat.voice', { index: idx + 1 }) }"
                :interactive="true"
                :playing="playingAudioId === `${block.id}-aud-${idx}`"
                @activate="emit('toggleAudioPlayback', { id: `${block.id}-aud-${idx}`, audio: aud })"
              />
            </template>
          </div>
          <div
            v-if="block.attachmentFiles.length > 0"
            :class="block.taskTrigger || block.text || block.images.length > 0 || block.audios.length > 0 ? 'mt-2 flex flex-wrap justify-end gap-1' : 'flex flex-wrap justify-end gap-1'"
          >
            <ChatAttachmentItem
              v-for="(file, idx) in block.attachmentFiles"
              :key="`${block.id}-file-${idx}`"
              :attachment="{ kind: 'file', label: displayFileName(file.fileName, file.path) }"
              :interactive="true"
              :title="file.path"
              @activate="openAttachmentPath(file.path)"
            />
          </div>
        </div>
      </template>

      <template v-if="hasMessageCards" #cards>
        <div
          v-if="showPlanCard && block.planCard"
          class="pai-message-card pai-plan-card rounded-xl border border-base-300/80 bg-base-100/90 p-4 shadow-xs"
          data-selection-ignore="true"
        >
          <p class="text-sm leading-6 text-base-content/70">
            {{ t("chat.plan.sidebarHint") }}
          </p>
          <div class="mt-2" @click="emit('assistantLinkClick', $event)">
            <a
              :href="block.planCard.path"
              class="link link-primary text-sm font-medium break-all"
              :title="block.planCard.path"
            >{{ t("chat.plan.linkLabel") }}{{ block.planCard.path.split(/[/\\]/).filter(Boolean).pop() }}</a>
          </div>
          <div
            v-if="block.providerMeta?.planCard && block.planCard.action === 'present'"
            class="mt-3 flex flex-wrap items-center gap-2.5"
          >
            <button
              type="button"
              class="pai-plan-confirm-action btn btn-md btn-neutral font-medium"
              :disabled="chatting || busy || frozen || !canConfirmPlan"
              @click="emit('confirmPlan', { messageId: block.sourceMessageId || block.id })"
            >
              {{ t("chat.plan.confirmAction") }}
            </button>
            <span class="text-xs text-base-content/55">{{ t("chat.plan.confirmHint") }}</span>
          </div>
        </div>
        <div
          v-if="showWrapUpCard && block.wrapUpCard"
          class="pai-message-card pai-wrap-up-card rounded-xl border border-base-300/80 bg-base-100/90 p-4 shadow-xs"
          data-selection-ignore="true"
        >
          <div class="flex items-start justify-between gap-3">
            <p class="min-w-0 flex-1 text-sm leading-6 text-base-content/70 whitespace-pre-wrap break-words">
              {{ block.wrapUpCard.recap }}
            </p>
            <button
              v-if="!block.wrapUpCard.answered"
              type="button"
              class="btn btn-ghost btn-xs btn-circle shrink-0 text-base-content/50 hover:text-base-content"
              :title="t('common.close')"
              :aria-label="t('common.close')"
              @click="dismissWrapUpCard"
            >
              <AppIcon name="close" class="h-3.5 w-3.5" />
            </button>
          </div>
          <div v-if="block.wrapUpCard.ask" class="mt-3 text-sm font-medium text-base-content">
            {{ block.wrapUpCard.ask }}
          </div>
          <div
            v-if="block.wrapUpCard.answered"
            class="mt-1.5 text-sm text-base-content/55 whitespace-pre-wrap break-words line-clamp-3"
          >
            {{ block.wrapUpCard.answeredText }}
          </div>
          <div v-else-if="block.wrapUpCard.actions?.length" class="mt-3 flex flex-wrap items-center gap-2">
            <button
              v-for="(actionText, idx) in block.wrapUpCard.actions"
              :key="`${idx}-${actionText}`"
              type="button"
              class="btn btn-md font-medium"
              :class="idx === 0 ? 'btn-neutral' : 'btn-ghost bg-base-200/80 hover:bg-base-300/80'"
              :disabled="chatting || busy || frozen"
              @click="handleWrapUpActionClick(actionText)"
            >
              {{ actionText }}
            </button>
          </div>
        </div>
        <ConversationTodoDropdown
          v-if="showTodoCard && conversationTodos"
          :todos="conversationTodos"
        />
      </template>

      <template v-if="showMessageFooterActions(block)" #footer>
        <button
          type="button"
          class="pai-message-footer-action inline-flex h-6 w-6 items-center justify-center rounded text-base-content/55 hover:text-base-content"
          :title="t('chat.copy')"
          @click="emit('copyMessage', block)"
        >
          <AppIcon name="copy" class="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          class="pai-message-footer-action inline-flex h-6 w-6 items-center justify-center rounded text-base-content/55 hover:text-base-content"
          :title="t('chat.selection.copyImageAsImage')"
          :disabled="copyMessageImageBusy"
          @click="copyCurrentMessageAsImage"
        >
          <AppIcon name="image" class="h-3.5 w-3.5" />
        </button>
        <button
          v-if="canRecallBlock(block)"
          type="button"
          class="pai-message-footer-action inline-flex h-6 w-6 items-center justify-center rounded text-base-content/55 hover:text-base-content"
          :title="t('chat.recall')"
          :disabled="selectionModeEnabled || busy"
          @click="emit('recallTurn', { turnId: recallTurnId(block) })"
        >
          <AppIcon name="undo" class="h-3.5 w-3.5" />
        </button>
        <!-- 时间与用量同排：时间在前、用量在后，同色同基线 -->
        <span
          v-if="assistantCreatedAtText"
          class="inline-flex h-6 items-center leading-none text-base-content/55"
        >
          {{ assistantCreatedAtText }}
        </span>
        <!-- 用量回显就排在按钮后面：同色、同基线、同隐身，不单独占一层。
             默认不铺底色，只在悬停时出一层浅底，跟 footer 其它交互项同口径。
             按钮只写「用量」两个字，明细与总数全部在展开的浮层里。 -->
        <PaiDropdown
          v-if="block.turnUsage"
          v-model="usagePanelOpen"
          class="inline-flex"
          teleport
          placement="top"
          :match-trigger-width="false"
          panel-class="w-64 p-4"
        >
          <template #trigger="{ toggle }">
            <button
              type="button"
              class="inline-flex h-6 items-center rounded px-1.5 leading-none text-base-content/55 transition-colors hover:bg-base-300/60"
              @click="toggle"
            >
              {{ usageButtonText(block) }}
            </button>
          </template>
          <div class="flex flex-col gap-1.5">
            <div class="flex items-center justify-between gap-3">
              <span class="text-xs font-medium text-base-content/80">{{ t("chat.messageItem.usagePanelTitle") }}</span>
              <span class="text-xs font-medium tabular-nums text-base-content/80">{{ usageTotalTokens(block) }}</span>
            </div>
            <div class="border-t border-base-300/60" />
            <div
              v-for="row in usageDetailRows(block)"
              :key="row.label"
              class="flex items-center justify-between gap-3 text-xs"
            >
              <span class="text-base-content/55">{{ row.label }}</span>
              <span class="tabular-nums text-base-content/80">{{ row.value }}</span>
            </div>
          </div>
        </PaiDropdown>
      </template>
    </ChatBubbleShell>

  </div>

  <Teleport to="body">
    <ul
      v-if="contextMenuOpen"
      ref="contextMenuRef"
      tabindex="0"
      class="menu fixed z-[1200] w-44 rounded-box border border-base-300 bg-base-100 p-1 text-base-content shadow-xl"
      :data-theme="teleportTheme"
      :style="{ left: contextMenuX + 'px', top: contextMenuY + 'px' }"
      @click.stop
      @mousedown.stop
      @keydown.esc.prevent.stop="closeContextMenu"
    >
      <li>
        <button type="button" @click="handleContextMenuAction('select')">
          <AppIcon name="list-check" class="h-4 w-4" />
          <span>{{ t('chat.messageItem.multiSelect') }}</span>
        </button>
      </li>
      <li>
        <button type="button" @click="handleContextMenuAction('copy')">
          <AppIcon name="copy" class="h-4 w-4" />
          <span>{{ t('common.copy') }}</span>
        </button>
      </li>
      <li>
        <button type="button" @click="handleContextMenuAction('copyAsImage')">
          <AppIcon name="image" class="h-4 w-4" />
          <span>{{ t('chat.selection.copyImageAsImage') }}</span>
        </button>
      </li>
      <li v-if="isDevBuild">
        <button type="button" @click="handleContextMenuAction('showRawData')">
          <AppIcon name="braces" class="h-4 w-4" />
          <span>{{ t('chat.showRawMessage') }}</span>
        </button>
      </li>
      <li v-if="mathContextCopyText">
        <button type="button" @click="handleContextMenuAction('copyMath')">
          <AppIcon name="copy" class="h-4 w-4" />
          <span>{{ t('chat.copyMath') }}</span>
        </button>
      </li>
      <li v-if="canRecallBlock(block)">
        <button type="button" @click="handleContextMenuAction('branchFromMessage')">
          <AppIcon name="split" class="h-4 w-4" />
          <span>{{ t('chat.messageItem.branchFromMessage') }}</span>
        </button>
      </li>
      <li v-if="canRecallBlock(block)">
        <button type="button" class="text-error" @click="handleContextMenuAction('recall')">
          <AppIcon name="undo" class="h-4 w-4" />
          <span>{{ t('chat.recall') }}</span>
        </button>
      </li>
    </ul>
  </Teleport>

  <dialog
    ref="rawMessageDialogRef"
    class="modal"
    @close="closeRawMessageData"
    @cancel.prevent="closeRawMessageData"
  >
    <div class="modal-box flex max-h-[85vh] w-full max-w-3xl flex-col p-0 overflow-hidden">
      <header class="flex items-center justify-between border-b border-base-300 px-4 py-3">
        <h2 class="font-semibold">{{ t("chat.rawMessage") }}</h2>
        <button type="button" class="btn btn-ghost btn-md" @click="closeRawMessageData">{{ t("common.close") }}</button>
      </header>
      <!-- 未打开时不渲染：大消息 JSON 有数十万字符，visibility:hidden 仍参与布局 -->
      <pre v-if="rawMessageDataOpen" class="m-0 overflow-auto whitespace-pre-wrap break-all p-4 text-xs leading-relaxed"><code>{{ rawMessageData }}</code></pre>
    </div>
    <form method="dialog" class="modal-backdrop">
      <button @click.prevent="closeRawMessageData">close</button>
    </form>
  </dialog>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, onUpdated, reactive, ref, watch, watchEffect, watchPostEffect } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import AppLoading from "../../shared/components/AppLoading.vue";
import { downloadChatRemoteMedia, invokeTauri, openTransportWorkspaceFile, readTransportChatImage, writeTransportClipboardImage, writeTransportClipboardText } from "../../../services/tauri-api";
import type { ChatActivityItem, ChatMessageAudioEntry, ChatMessageBlock, ChatMessageImageEntry } from "../../../types/app";
import { formatIsoToLocalDateTime } from "../../../utils/time";
import { qqSourceLabel } from "../composables/use-qq-message-tracks";
import { textContentSignature } from "../utils/text-signature";
import { createStatusLabelQueue, type StatusLabelEntry } from "../utils/status-label-queue";
import { useChatMessageAppearance } from "../../shell/composables/use-chat-message-appearance";
import { AppMarkdownRenderer, initKatex } from "../markdown";
import { normalizeLocalLinkHref } from "../utils/local-link";
import { createToolCallPresentation } from "../utils/tool-call-presentation";
import { parseToolCallResultStatus } from "../utils/toolcall-preview";
import { frontendDispatchElapsedByMessageId } from "../composables/use-chat-flow-frontend-dispatch";
import { createGradualHeight, observeGradualContent } from "../composables/use-gradual-height";
import { displayFileName, extraTextReferenceDisplayParts } from "../utils/chat-attachment-display";
import { slashCommandIconFromText } from "../composables/use-chat-slash-commands";
import { formatRecentRelativeTime } from "../../shared/utils/relative-time";
import ChatBubbleShell from "./ChatBubbleShell.vue";
import ChatAttachmentItem from "./ChatAttachmentItem.vue";
import ActivityTimeline from "./ActivityTimeline.vue";
import PlainMarkdownRenderer from "./PlainMarkdownRenderer.vue";
import AnimatedCountText from "./AnimatedCountText.vue";
import ConversationTodoDropdown, { type NormalizedTodo } from "./ConversationTodoDropdown.vue";
import PaiDropdown from "../../shared/components/PaiDropdown.vue";
import { useTeleportTheme } from "../../../themes/use-teleport-theme";

initKatex();

const imageDataUrlCache = new Map<string, string>();
const imageDataUrlPromiseCache = new Map<string, Promise<string>>();
const debugPlainMarkdownRender = typeof window !== "undefined"
  && window.localStorage.getItem("easy-call.debug.chat-plain-markdown") === "1";

const props = defineProps<{
  activeConversationId: string;
  block: ChatMessageBlock;
  selectionKey: string;
  selectionModeEnabled: boolean;
  selected: boolean;
  chatting: boolean;
  busy: boolean;
  frozen: boolean;
  userAlias: string;
  userAvatarUrl: string;
  personaNameMap: Record<string, string>;
  personaAvatarUrlMap: Record<string, string>;
  agentNameMap?: Record<string, string>;
  markdownIsDark: boolean;
  playingAudioId: string;
  activeTurnUser: boolean;
  compactWithPrevious: boolean;
  canRegenerate: boolean;
  canConfirmPlan: boolean;
  currentWorkspaceRootPath?: string;
  currentTheme?: string;
  disableRecallAndBranchActions?: boolean;
  isLastUserMessage?: boolean;
  isLastAssistantMessage?: boolean;
  conversationTodos?: ReadonlyArray<NormalizedTodo>;
  /** 静态渲染（导出）用：活动面板不问自开，折叠内容因此能进 DOM。
      面板开合仍是组件内部状态，这个 prop 只把初始态按到「开」，不接管交互。
      注意它兼任两件事，名字只说了第一件：
      ① 让顶层折叠面板的内容区进 DOM（面板里内容区带 v-if，不展开就没节点）；
      ② 经 ActivityTimeline 的 force-tool-body 让工具行把自身正文也渲染出来。
      只做 ① 的话，静态文件里工具行点开是空的。动它之前先看这两处：
      本组件 activityPanelOpen() 与模板里的 :force-tool-body。 */
  forceActivityExpanded?: boolean;
  /** 手机端使用固定 8px 左右留白，与窗口宽度和气泡背景模式无关。 */
  mobileView?: boolean;
}>();

const emit = defineEmits<{
  (e: "enterSelectionMode", selectionKey: string): void;
  (e: "toggleMessageSelected", selectionKey: string): void;
  (e: "recallTurn", payload: { turnId: string }): void;
  (e: "createConversationBranchFromTurn", payload: { turnId: string }): void;
  (e: "regenerateTurn", payload: { turnId: string }): void;
  (e: "confirmPlan", payload: { messageId: string }): void;
  (e: "wrapUpAction", payload: { text: string }): void;
  (e: "copyMessage", block: ChatMessageBlock): void;
  (e: "copyMessageImageDone"): void;
  (e: "copyMessageImageFailed"): void;
  (e: "openImagePreview", image: { mime?: string; bytesBase64?: string; dataUrl?: string; localPath?: string; src?: string; alt?: string }): void;
  (e: "toggleAudioPlayback", payload: { id: string; audio: ChatMessageAudioEntry }): void;
  (e: "assistantLinkClick", event: MouseEvent): void;
  (e: "activityToggle", payload: { blockId: string; open: boolean }): void;
}>();

const { t } = useI18n();
const wrapUpCardDismissed = ref(false);
watch(() => props.block.id, () => {
  wrapUpCardDismissed.value = false;
});
function dismissWrapUpCard() {
  wrapUpCardDismissed.value = true;
}
function handleWrapUpActionClick(actionText: string) {
  const text = String(actionText || "").trim();
  if (!text) return;
  emit("wrapUpAction", { text });
}
const showPlanCard = computed(() => !isOwnMessage(props.block) && !!props.block.planCard);
const showWrapUpCard = computed(
  () => !isOwnMessage(props.block)
    && !!props.block.wrapUpCard
    && (props.block.wrapUpCard.answered || !wrapUpCardDismissed.value),
);
const showTodoCard = computed(
  () => (props.conversationTodos?.length ?? 0) > 0
    && props.conversationTodos!.some((item) => item.status === "pending" || item.status === "in_progress"),
);
const hasMessageCards = computed(() => showPlanCard.value || showWrapUpCard.value || showTodoCard.value);
const {
  assistantBubbleBackgroundEnabled,
  chatTimeDisplayMode,
} = useChatMessageAppearance();
const {
  toolCallDisplayName,
  toolCallSummaryText,
  toolTimelineText,
} = createToolCallPresentation({
  t: (key, params) => String(t(key, params ?? {})),
  agentName: (agentId) => props.agentNameMap?.[agentId] || agentId,
});
const resolvedImageSrcMap = ref<Record<string, string>>({});
const markdownContainerRef = ref<HTMLElement | null>(null);
const activityExpanded = ref(false);
const activityClosing = ref(false);

// ── 第二行「更新条」：状态条与过程条共用一个出口，FIFO 顺序播放 ──
// 队列本身不依赖 Vue（纯模块，可单测），这里只做接线与渲染。
const displayedStatusEntry = ref<StatusLabelEntry | null>(null);
const statusLabelQueue = createStatusLabelQueue({
  onChange: (entry) => {
    displayedStatusEntry.value = entry;
  },
});
/** 状态条文案（不含耗时）：耗时每秒都在变，进队列的必须是「阶段」本身，否则队列会被每秒灌一条 */
const streamingPhaseLabel = computed(() => normalizedStreamingPhaseLabel(props.block));
/** 过程条的整句文案：供 memo 键与断言使用；渲染时仍走下方带 AnimatedCountText 的组件版本 */
const processLabelText = computed(() => {
  const thought = hasActivityReasoning(props.block)
    ? `${t("chat.messageItem.thought")}${activityReasoningCountLabel(props.block)}`
    : t("chat.messageItem.notThought");
  const tools = activityToolCountsLabel(props.block);
  return tools ? `${thought} · ${tools}` : thought;
});
/** 第二行最终显示的那一句：状态条的耗时是活值（秒数照常走），但不参与「是不是同一条」的判断 */
const displayedStatusText = computed(() => {
  const entry = displayedStatusEntry.value;
  if (!entry) return "";
  if (entry.kind === "process") return processLabelText.value;
  return entry.text;
});
/** 状态条的一句动作文案：换条只认它 */
const statusMainText = computed(() => {
  const entry = displayedStatusEntry.value;
  return entry && entry.kind === "status" ? entry.text : "";
});
/** 状态条后面那个耗时数字：活值，每秒走，但不进 key */
const statusElapsedText = computed(() => {
  const entry = displayedStatusEntry.value;
  if (!entry || entry.kind !== "status") return "";
  return frontendDispatchElapsedLabel(props.block);
});
/** 流式中的思考量：没有也想显示「0」，所以不用会返回空串的 activityReasoningCountLabel */
const streamingReasoningText = computed(
  () => ` ${Number(props.block.activityReasoningCharCount || 0).toLocaleString("zh-CN")}`,
);
/** 本轮已执行的步骤数：一次工具调用算一步，不按工具名合并 */
const streamingStepText = computed(() => {
  const count = props.block.activityItems.filter((item) => item.kind === "tool").length;
  return count > 0 ? t("chat.messageItem.stepCount", { count }) : "";
});
/** 这一条消息是否经历过流式：决定结束时是 300ms 落定（一轮刚跑完）还是立刻定格（历史消息） */
let statusLabelHasStreamed = false;
/** 上一次的 block.id：虚拟列表会复用组件实例，换消息必须当成全新一条处理 */
let statusLabelBlockId = String(props.block.id || "");
watch(
  [() => props.block.id, () => !!props.block.isStreaming],
  ([blockId, streaming]) => {
    const blockChanged = String(blockId || "") !== statusLabelBlockId;
    statusLabelBlockId = String(blockId || "");
    if (streaming) {
      statusLabelHasStreamed = true;
      statusLabelQueue.reset();
      statusLabelQueue.pushStatus(streamingPhaseLabel.value);
      return;
    }
    // 换了消息就不算「刚跑完这一轮」，按历史消息立刻定格
    if (blockChanged) statusLabelHasStreamed = false;
    if (statusLabelHasStreamed) {
      statusLabelHasStreamed = false;
      statusLabelQueue.settle();
      return;
    }
    // 历史消息：只有过程条，没有状态条残留
    statusLabelQueue.reset();
    statusLabelQueue.settle(true);
  },
  { immediate: true },
);
watch(streamingPhaseLabel, (label) => {
  if (!props.block.isStreaming) return;
  statusLabelQueue.pushStatus(label);
});

/**
 * 条目级状态放在消息这一层：顶层面板收起会卸载时间线组件，
 * 状态若跟着组件走，收起再展开时已取回的工具结果会丢。
 * 条目展开态不在此列——面板收起时由 resetTimelineItemExpansion 主动清掉，
 * 重新打开应该回到折叠态，不该留着一个开着滚动的思维链。
 */
const activityTimelineState = reactive({
  expandedOverrides: {} as Record<string, boolean>,
  toolResultOverrides: {} as Record<string, string>,
  toolResultLoading: {} as Record<string, boolean>,
  toolResultErrors: {} as Record<string, string>,
});

/** 收起活动面板时复位条目展开态。工具结果缓存保留：那是取回来的数据，重开不该再请求一次。 */
function resetTimelineItemExpansion(): void {
  if (Object.keys(activityTimelineState.expandedOverrides).length === 0) return;
  activityTimelineState.expandedOverrides = {};
}
/** 工具结果按需加载要的消息定位：优先用源消息 id，回落到块 id。 */
const activityMessageId = computed(() => String(props.block.sourceMessageId || props.block.id || "").trim());
/** markdown 本地图片缓存按消息刷新用的定位：口径同语音/图片下载。 */
const markdownMessageId = computed(() => String(props.block.sourceMessageId || props.block.rawMessage?.id || props.block.id || "").trim());
/** 时间线里点开了某个条目：告诉会话层这条消息的活动面板打开了。
 * 消息之间、条目之间都不互斥，所以不往外传任何收起信号。 */
function onTimelineItemExpanded(payload: { expanded: boolean }): void {
  if (!payload.expanded) return;
  emit("activityToggle", {
    blockId: String(props.block.id || ""),
    open: true,
  });
}

const copyMessageImageBusy = ref(false);
const planMarkdownText = ref("");
const planMarkdownError = ref("");
const planMarkdownLoading = ref(false);
const plainMarkdownDebugEnabled = debugPlainMarkdownRender;
const assistantRenderedText = computed(() => formatAssistantStreamingText(props.block));
const assistantNeedsWideBubble = computed(() => textNeedsWideBubble(assistantRenderedText.value));

const teleportTheme = useTeleportTheme(() => props.currentTheme);
let disposed = false;

const contextMenuOpen = ref(false);
const contextMenuRef = ref<HTMLElement | null>(null);
// 本条消息的根节点：选区归属与右键抑制都要按它判定，不能只看全局选区
const messageRootRef = ref<HTMLElement | null>(null);
const contextMenuX = ref(0);
const contextMenuY = ref(0);
const mathContextCopyText = ref("");
const rawMessageDataOpen = ref(false);
const rawMessageDialogRef = ref<HTMLDialogElement | null>(null);

function syncRawMessageDialog() {
  const d = rawMessageDialogRef.value;
  if (!d) return;
  if (rawMessageDataOpen.value) {
    if (!d.open) d.showModal();
  } else if (d.open) d.close();
}

watch(rawMessageDataOpen, syncRawMessageDialog);
watch(rawMessageDialogRef, syncRawMessageDialog);

const isDevBuild = import.meta.env.DEV;
// 惰性序列化：未打开时不 stringify（大消息 JSON 数十万字符，白耗 CPU）
const rawMessageData = computed(() => {
  if (!rawMessageDataOpen.value) return "";
  try {
    return JSON.stringify(props.block.rawMessage || props.block, null, 2);
  } catch (error) {
    return `无法序列化消息数据：${error instanceof Error ? error.message : String(error)}`;
  }
});
const relativeTimeNowTick = ref(Date.now());
let relativeTimeNowTimer = 0;

watch(
  () => ({
    conversationId: String(props.activeConversationId || "").trim(),
    action: String(props.block.planCard?.action || "").trim(),
    path: String(props.block.planCard?.path || "").trim(),
    blockId: String(props.block.id || "").trim(),
  }),
  async (snapshot, _previous, onCleanup) => {
    let cancelled = false;
    onCleanup(() => {
      cancelled = true;
    });
    planMarkdownText.value = "";
    planMarkdownError.value = "";
    planMarkdownLoading.value = false;
    if (snapshot.action !== "present" || !snapshot.path || !snapshot.conversationId) {
      return;
    }
    planMarkdownLoading.value = true;
    try {
      const input = { conversationId: snapshot.conversationId, path: snapshot.path };
      const content = await invokeTauri<string>("conversation.plan.readFile", input);
      if (cancelled || disposed) return;
      planMarkdownText.value = String(content || "");
    } catch (error) {
      if (cancelled || disposed) return;
      const message =
        error instanceof Error ? error.message : String(error || t('chat.messageItem.readPlanFailed'));
      planMarkdownError.value = message;
    } finally {
      if (!cancelled && !disposed) {
        planMarkdownLoading.value = false;
      }
    }
  },
  { immediate: true },
);

const displayName = computed(() => messageName(props.block));
const avatarUrl = computed(() => messageAvatarUrl(props.block));
const assistantCreatedAtText = computed(() => {
  if (isOwnMessage(props.block) || props.block.isStreaming) return "";
  if (chatTimeDisplayMode.value === "absolute") {
    return formatIsoToLocalDateTime(props.block.createdAt, "");
  }
  return formatRecentRelativeTime(props.block.createdAt, relativeTimeNowTick.value, t);
});
/** 远程 IM 的流式状态仍留在头部，本次只改 assistant 气泡 */
const remoteImHeaderStatusText = computed(() => (
  props.block.remoteImOrigin ? assistantStreamingHeaderStatus(props.block) : ""
));

function messageName(block: ChatMessageBlock): string {
  if (block.remoteImOrigin) {
    const name = block.remoteImOrigin.senderName || block.remoteImOrigin.remoteContactName || "IM";
    const origin = block.providerMeta?.origin as Record<string, unknown> | undefined;
    if (origin?.platform === "qq_official" && ["group", "guild"].includes(block.remoteImOrigin.remoteContactType)) {
      return `QQ · ${qqSourceLabel(block.providerMeta, name)}`;
    }
    return name;
  }
  const id = String(block.speakerAgentId || "").trim();
  if (id && props.personaNameMap[id]) return props.personaNameMap[id];
  if (!id || id === "user-persona") return props.userAlias || t("archives.roleUser");
  return id;
}

function messageAvatarUrl(block: ChatMessageBlock): string {
  if (block.remoteImOrigin) return "";
  const id = String(block.speakerAgentId || "").trim();
  if (id && props.personaAvatarUrlMap[id]) return props.personaAvatarUrlMap[id];
  if (!id || id === "user-persona") return props.userAvatarUrl || "";
  return "";
}

function isOwnMessage(block: ChatMessageBlock): boolean {
  // 远程会话里没有「本机用户」这一侧：入站消息无论私聊还是群聊，发言者都是别人。
  if (block.remoteImOrigin) return false;
  const id = String(block.speakerAgentId || "").trim();
  return !id || id === "user-persona";
}

function messageShellTone(block: ChatMessageBlock): "assistant" | "user" | "system" {
  if (isOwnMessage(block)) return "user";
  if (String(block.role || "").trim().toLowerCase() === "system") return "system";
  if (String(block.speakerAgentId || "").trim() === "system-persona") return "system";
  // 远程入站消息在模型视角是 user，但发言者是别人，不能落回 user 的右对齐气泡
  if (block.remoteImOrigin) return "assistant";
  if (String(block.role || "").trim().toLowerCase() === "user") return "user";
  return "assistant";
}

function recallTurnId(block: ChatMessageBlock): string {
  return String(block.sourceMessageId || block.id || "").trim();
}

function canRecallBlock(block: ChatMessageBlock): boolean {
  if (props.disableRecallAndBranchActions) return false;
  if (block.remoteImOrigin) return false;
  if (block.isStreaming) return false;
  return !!recallTurnId(block);
}

function showMessageFooterActions(block: ChatMessageBlock): boolean {
  return !block.isStreaming && !props.selectionModeEnabled;
}

function ownMessageDisplayText(block: ChatMessageBlock): string {
  const mentions = Array.isArray(block.mentions) ? block.mentions : [];
  const mentionPrefix = mentions
    .map((item) => `@${String(item.agentName || "").trim()}`)
    .filter((item) => item !== "@")
    .join(",");
  const body = String(block.text || "");
  if (!mentionPrefix) return body;
  if (!body.trim()) return mentionPrefix;
  return `${mentionPrefix} ${body}`;
}

function showStreamingUi(block: ChatMessageBlock): boolean {
  return !!block.isStreaming && !isOwnMessage(block);
}

function retryStatusLabel(text: string): string {
  const value = String(text || "").trim();
  if (!value) return "";
  if (!(value.includes("重试") || value.includes("Retrying"))) return "";
  const match = value.match(/\((\d+)\s*\/\s*(\d+)\)/);
  if (match) {
    return t("chat.statusRetrying", { current: match[1], total: match[2] });
  }
  return t("chat.statusRetryingPlain");
}

function normalizedStreamingPhaseLabel(block: ChatMessageBlock): string {
  const providerMeta = (block.providerMeta || {}) as Record<string, unknown>;
  const schedulingState = String((providerMeta as Record<string, unknown>)._schedulingState || "").trim();
  const rawContextPercent = (providerMeta as Record<string, unknown>)._contextUsagePercent;
  const contextUsagePercent = typeof rawContextPercent === "number"
    ? rawContextPercent
    : Number.parseInt(String(rawContextPercent || "").trim(), 10);
  const withWater = (text: string): string => {
    if (schedulingState === "waiting_response" && Number.isFinite(contextUsagePercent) && contextUsagePercent > 0) {
      return `${text}（${contextUsagePercent}%）`;
    }
    return text;
  };
  const toolStatusText = String(providerMeta._toolStatusText || "").trim();
  const retryLabel = retryStatusLabel(toolStatusText);
  if (retryLabel) {
    return retryLabel;
  }
  // 工具真在跑时报具体工具名：后端刻意把 _schedulingState 留在 executing_tool，
  // 只看阶段只能得到笼统的「正在执行工具」。streaming_tool 例外——那时参数还在生成，
  // 说「正在执行」不准确，仍按原分支报「正在生成工具调用」。
  if (schedulingState !== "streaming_tool") {
    const calls = toolCallsForBlock(block);
    const doingToolCall = calls.find((call) => call.status === "doing");
    if (doingToolCall) {
      // 头部直接复用折叠块摘要行那一句：工具名 + 目标 + 行号范围，不另起一套说法，
      // 也不再挂「正在执行：」前缀——头部和折叠头说的是同一件事，就该是同一句话。
      return withWater(toolCallSummaryText(doingToolCall));
    }
    // 阶段还停在 executing_tool、但工具状态已经翻成 done：doing 那一帧常常落在两次投影之间，
    // 快工具尤其抓不到。这时退回最后一条工具的摘要——说的仍是「这一轮在处理的这条工具」，
    // 不再掉回笼统的「正在执行工具」。只在 executing_tool 下退，避免等待模型时错报上一条工具。
    if (schedulingState === "executing_tool" && calls.length > 0) {
      const latestToolCall = calls[calls.length - 1];
      if (latestToolCall) return withWater(toolCallSummaryText(latestToolCall));
    }
  }
  if (schedulingState) {
    switch (schedulingState) {
      case "preparing_context":
        return withWater(t("chat.statusPreparingMessage"));
      case "waiting_response":
        return withWater(t("chat.statusWaitingReply"));
      case "streaming_reasoning":
        return t("chat.statusThinking");
      case "streaming_text":
        return t("chat.statusTypingBody");
      case "streaming_tool":
        return t("chat.statusGeneratingTools");
      case "executing_tool":
        return t("chat.statusExecutingTools");
      case "idle":
        return "";
      default:
        break;
    }
  }
  // Fallback：旧后端无 schedulingState 时，仅读 tool_status，不再以 hasReasoning -> 已阅读消息 推断
  const preStreamingStatusText = String(providerMeta._preStreamingStatusText || "").trim();
  const toolStatusState = String(providerMeta._toolStatusState || "").trim();
  const hasSpeechContent = hasStreamingSpeechContent(block);

  const normalizeRequestPhaseText = (text: string): string => {
    if (!text) return "";
    const retryLabel = retryStatusLabel(text);
    if (retryLabel) {
      return retryLabel;
    }
    if (text.includes("准备调度") || text.includes("处理附件") || text.includes("上下文")) {
      return t("chat.statusPreparingMessage");
    }
    if (
      text.includes("等待回应")
      || text.includes("等待响应")
      || text.includes("进入模型请求阶段")
      || text.includes("重新开始当前调度")
      || text.includes("重新发起")
      || text.includes("调度")
      || text.includes("模型请求")
    ) {
      return t("chat.statusWaitingReply");
    }
    return "";
  };

  if (block.activityStatus === "running_tool") {
    return t("chat.statusExecutingTools");
  }
  if (hasSpeechContent) {
    return t("chat.statusTypingBody");
  }
  if (toolStatusState === "running") {
    const requestPhase = normalizeRequestPhaseText(toolStatusText);
    if (requestPhase) return requestPhase;
  }
  if (preStreamingStatusText) {
    const requestPhase = normalizeRequestPhaseText(preStreamingStatusText);
    if (requestPhase) return requestPhase;
  }
  return t("chat.statusWaitingReply");
}

/** 远程 IM 的头部状态条沿用原实现（本次只改 assistant 气泡） */
function assistantStreamingHeaderStatus(block: ChatMessageBlock): string {
  if (!showStreamingUi(block)) return "";
  const withElapsed = (text: string): string => {
    const elapsed = frontendDispatchElapsedLabel(block);
    return elapsed ? `${elapsed} · ${text}` : text;
  };
  return withElapsed(normalizedStreamingPhaseLabel(block));
}

function showAssistantPreStreamingDots(block: ChatMessageBlock): boolean {
  if (!showStreamingUi(block)) return false;
  const providerMeta = (block.providerMeta || {}) as Record<string, unknown>;
  const preStreamingStatusText = String(providerMeta._preStreamingStatusText || "").trim();
  if (!preStreamingStatusText) return false;
  return !hasStreamingSpeechContent(block)
    && toolCallsForBlock(block).length === 0
    && !showActivityPanel(block)
    && block.images.length === 0
    && block.audios.length === 0
    && block.attachmentFiles.length === 0;
}

function bubbleContentEmpty(block: ChatMessageBlock): boolean {
  const own = isOwnMessage(block);
  const ownHasContent = own ? ownBubbleHasContent(block) : false;
  const assistantDots = !own && showAssistantPreStreamingDots(block);
  const assistantHasContent = !own ? assistantBubbleHasContent(block) : false;
  const empty = own ? !ownHasContent : assistantDots || !assistantHasContent;
  return empty;
}

function ownBubbleHasContent(block: ChatMessageBlock): boolean {
  return !!ownMessageDisplayText(block).trim()
    || (block.extraTextReferences?.length || 0) > 0
    || block.images.length > 0
    || block.audios.length > 0
    || block.attachmentFiles.length > 0;
}

function assistantBubbleHasContent(block: ChatMessageBlock): boolean {
  return hasStreamingSpeechContent(block)
    || block.images.length > 0
    || block.audios.length > 0
    || block.attachmentFiles.length > 0;
}

function hasStreamingSpeechContent(block: ChatMessageBlock): boolean {
  if (stripToolcallMarkers(block.text || "")) return true;
  if (Array.isArray(block.streamSegments) && block.streamSegments.some((item) => stripToolcallMarkers(String(item || "")))) return true;
  if (stripToolcallMarkers(block.streamTail || "")) return true;
  if (stripToolcallMarkers(block.streamAnimatedDelta || "")) return true;
  return false;
}


function toolCallsForBlock(block: ChatMessageBlock): Array<{ name: string; argsText: string; status?: "doing" | "done" }> {
  return block.toolCalls;
}

function showActivityPanel(block: ChatMessageBlock): boolean {
  if (isOwnMessage(block) || block.remoteImOrigin) return false;
  return block.activityItems.some((item) => hasExpandableActivityItem(item));
}

function showActivitySummary(block: ChatMessageBlock): boolean {
  if (isOwnMessage(block) || block.remoteImOrigin) return false;
  // 队伍消息（邮件与通知）都是服务端写死的站内信，没有思考也没有工具，
  // 「即答」这一行只是噪声。按 teamMessage 一刀切，将来加第三种队伍消息也不会漏。
  if (block.providerMeta?.teamMessage === true) return false;
  if (showActivityPanel(block)) return true;
  // 流式中第二行是唯一的状态出口：哪怕还没有思考与工具，也要留这一行播状态条
  if (block.isStreaming) return !!normalizedStreamingPhaseLabel(block);
  return true;
}

function hasExpandableActivityItem(item: ChatActivityItem): boolean {
  if (item.kind === "reasoning") return !!String(item.text || "").trim();
  if (item.kind === "tool") return !!String(item.name || item.argsText || item.resultText || "").trim();
  return false;
}

function resolvedActivityItems(block: ChatMessageBlock): ChatActivityItem[] {
  return block.activityItems;
}

/**
 * 转换层把同一批 running 标到每条上，不能据此区分已闭合与正在生长。
 * 只有最后一条思维还可能继续变长，前面的条目一律视为已闭合。
 */
const presentedActivityItems = computed(() => {
  const items = resolvedActivityItems(props.block);
  if (!props.block.isStreaming) {
    return items.filter((item) => item.kind !== "content");
  }
  if (items.length === 0) return items;
  let liveIndex = -1;
  for (let index = items.length - 1; index >= 0; index -= 1) {
    const kind = items[index].kind;
    if (kind === "reasoning" || kind === "content") {
      liveIndex = index;
      break;
    }
  }
  if (liveIndex < 0) return items;
  return items.map((item, index) => (
    index === liveIndex || item.kind === "tool" ? item : { ...item, running: false }
  ));
});

function activityPanelOpen(block: ChatMessageBlock): boolean {
  void block;
  return activityExpanded.value || props.forceActivityExpanded === true;
}

function prefersReducedMotion(): boolean {
  return typeof window !== "undefined"
    && typeof window.matchMedia === "function"
    && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function toggleActivityPanel(block: ChatMessageBlock): void {
  if (!showActivityPanel(block)) return;
  if (activityExpanded.value) {
    closeActivityPanel();
    return;
  }
  activityClosing.value = false;
  activityExpanded.value = true;
  emit("activityToggle", { blockId: String(props.block.id || ""), open: true });
}

function closeActivityPanel(): void {
  if (!activityExpanded.value) return;
  // 收起过渡期间保留内层 DOM，transitionend 结束后再卸载；降级无动画时直接卸载
  activityClosing.value = !prefersReducedMotion();
  activityExpanded.value = false;
  resetTimelineItemExpansion();
  emit("activityToggle", { blockId: String(props.block.id || ""), open: false });
}

function onActivityPanelTransitionEnd(event: TransitionEvent): void {
  if (event.target !== event.currentTarget || event.propertyName !== "grid-template-rows") return;
  if (!activityExpanded.value) {
    activityClosing.value = false;
  }
}

function hasActivityReasoning(block: ChatMessageBlock): boolean {
  return Number(block.activityReasoningCharCount || 0) > 0;
}

/** 数字标签同时是面板 memo 键的一部分：流式中也必须随字数变化，否则 memo 命中、数字冻结。 */
function activityReasoningCountLabel(block: ChatMessageBlock): string {
  const count = Number(block.activityReasoningCharCount || 0);
  if (count <= 0) return "";
  return ` ${count.toLocaleString("zh-CN")}`;
}

/** 用量浮层的开关；一条消息一个实例，互不干扰。 */
const usagePanelOpen = ref(false);

/** 浮层里给完整数字：22,470 比 22.5K 精确，展开后也没有长度压力。 */
function usageTokenText(value: number): string {
  return `${Math.max(0, Math.round(value)).toLocaleString("zh-CN")} token`;
}

/** 按钮上省位置：千位以上换 K/M，48.3K 这种整数值也不留多余小数。 */
function usageCompactCount(value: number): string {
  const count = Math.max(0, Math.round(value));
  if (count < 1000) return String(count);
  const scale = count < 1_000_000 ? 1000 : 1_000_000;
  const scaled = Math.round((count / scale) * 10) / 10;
  return `${scaled}${scale === 1000 ? "K" : "M"}`;
}

function usageButtonText(block: ChatMessageBlock): string {
  const usage = block.turnUsage;
  if (!usage) return "";
  return `${t("chat.messageItem.usageButtonLabel")} ${usageCompactCount(usage.input + usage.output)}`;
}

function usageTotalTokens(block: ChatMessageBlock): string {
  const usage = block.turnUsage;
  if (!usage) return "";
  return usageTokenText(usage.input + usage.output);
}

/**
 * 用量明细，行序与参考图一致。缓存读取是输入里已经命中缓存的部分，
 * 剩下没命中的那 305 tok 就是这一轮写进缓存的部分——同一个数，只报一次。
 */
function usageDetailRows(block: ChatMessageBlock): Array<{ label: string; value: string }> {
  const usage = block.turnUsage;
  if (!usage) return [];
  const input = Math.max(0, usage.input);
  const cacheRead = Math.max(0, usage.cacheRead || 0);
  const cacheWrite = Math.max(0, input - cacheRead);
  return [
    {
      label: t("chat.messageItem.usagePanelCacheHit"),
      value: usage.cacheHitRate === undefined ? "—" : `${Math.min(99, Math.floor(usage.cacheHitRate * 100))}%`,
    },
    { label: t("chat.messageItem.usagePanelCacheRead"), value: usageTokenText(cacheRead) },
    { label: t("chat.messageItem.usagePanelCacheWrite"), value: usageTokenText(cacheWrite) },
    { label: t("chat.messageItem.usagePanelOutput"), value: usageTokenText(usage.output) },
  ];
}

/** 改文件类动作（写入/更新/删除/移动/补丁）在摘要里合并成一个「编辑」计数。 */
function activityEditGroupLabels(): Set<string> {
  return new Set([
    toolTimelineText("actionWrite"),
    toolTimelineText("actionUpdate"),
    toolTimelineText("actionDelete"),
    toolTimelineText("actionMove"),
    toolTimelineText("actionPatch"),
  ]);
}

/** 同类工具合并成一个类别：改文件、队伍、浏览器、看板、图像、外链工具。 */
function activityToolFamilyLabel(rawName: string, displayName: string, editLabels: Set<string>): string {
  if (editLabels.has(displayName)) return toolTimelineText("actionEdit");
  const connectLabel = toolTimelineText("actionConnectMcp");
  if (displayName.startsWith(`${connectLabel} `)) return toolTimelineText("actionMcp");
  const raw = String(rawName || "").trim().toLowerCase();
  if (raw.startsWith("team_")) return toolTimelineText("actionTeamInfo");
  if (raw.startsWith("browser_")) return toolTimelineText("actionBrowser");
  if (raw.startsWith("kanban_")) return toolTimelineText("actionKanban");
  if (raw.startsWith("image_")) return toolTimelineText("actionImage");
  return displayName;
}

function activityToolCountsLabel(block: ChatMessageBlock): string {
  const counts = new Map<string, number>();
  const order: string[] = [];
  const editLabels = activityEditGroupLabels();
  for (const item of block.activityItems) {
    if (item.kind !== "tool") continue;
    const displayName = toolCallDisplayName(item.name);
    // 收尾只是这一轮结束的记号，不算干过的活，不进摘要
    if (displayName === toolTimelineText("actionWrapUp")) continue;
    let name = activityToolFamilyLabel(item.name, displayName, editLabels);
    const status = parseToolCallResultStatus(item.resultText);
    if (status.isDenied) {
      name = `${name}(${t("chat.toolReview.denied") || "已拒绝"})`;
    } else if (status.isFailed) {
      name = `${name}(${t("chat.toolReview.failed") || "失败"})`;
    }
    if (!counts.has(name)) {
      counts.set(name, 0);
      order.push(name);
    }
    counts.set(name, (counts.get(name) || 0) + 1);
  }
  return order
    .map((name) => {
      const total = counts.get(name) || 0;
      return total > 1 ? `${total} ${name}` : name;
    })
    .join(" · ");
}

function liveActivityTextSignature(text: string): string {
  const length = text.length;
  return `${length}:${length > 0 ? text.charCodeAt(length - 1) : 0}`;
}

/** 已闭合条目只保留身份。正在生长的条目用常量级签名，不哈希全文。 */
function activityOpenPanelSignature(items: ChatActivityItem[]): string {
  return items
    .map((item) => {
      const key = `${item.kind}:${String(item.id || "")}`;
      if (item.kind === "tool") {
        return [
          key,
          String(item.toolCallId || "").trim(),
          String(item.name || "").trim(),
          String(item.status || "").trim(),
          textContentSignature(item.argsText),
          textContentSignature(item.resultText),
        ].join(":");
      }
      const text = item.kind === "content" ? stripToolcallMarkers(item.text) : String(item.text || "");
      if (!item.running) return `${key}:closed`;
      return `${key}:live:${liveActivityTextSignature(text)}`;
    })
    .join("|");
}

function activityPanelMemoKey(block: ChatMessageBlock): unknown[] {
  // 面板壳的开合与摘要文案，加上条目自身活跃签名：
  // 少了最后一项，流式中条目变长时 memo 会命中、子组件收不到新 items，面板就冻在打开那一帧。
  return [
    String(block.id || "").trim(),
    showActivityPanel(block),
    activityExpanded.value,
    activityPanelOpen(block),
    activityClosing.value,
    // 第二行现在是队列驱动的一个出口：不纳入它，流式中摘要行会冻在首帧
    displayedStatusEntry.value?.kind || "",
    displayedStatusText.value,
    // 耗时是活值：不进 key，但必须进 memo 依赖，否则秒数会被 v-memo 挡住不重绘
    statusElapsedText.value,
    streamingStepText.value,
    activityReasoningCountLabel(block),
    activityToolCountsLabel(block),
    // 用量进 key：流式中数字一直在变，漏了它浮层会冻在首帧
    block.turnUsage ? `${block.turnUsage.input}:${block.turnUsage.output}:${block.turnUsage.cacheRead}` : "",
    activityOpenPanelSignature(presentedActivityItems.value),
  ];
}

function stripToolcallMarkers(text: string): string {
  return String(text || "").replace(/\[toolcall:[^\]\n]+\]/g, "");
}

function toolStatusLabel(block: ChatMessageBlock): string {
  if (!showStreamingUi(block)) return t('chat.messageItem.toolDone');
  return toolSummaryDoing(block) ? t('chat.messageItem.toolRunning') : t('chat.messageItem.toolDone');
}

function toolSummaryDoing(block: ChatMessageBlock): boolean {
  if (!showStreamingUi(block)) return false;
  return toolCallsForBlock(block).some((call) => String(call.status || "").trim() === "doing");
}

function toolTimelineDotClass(block: ChatMessageBlock, toolCall: { name: string; argsText: string; status?: "doing" | "done" }): string {
  if (!showStreamingUi(block)) return "bg-success";
  return toolCall.status === "doing" ? "bg-primary" : "bg-success";
}

function toolTimelineHrClass(block: ChatMessageBlock, toolCall: { name: string; argsText: string; status?: "doing" | "done" }): string {
  if (!showStreamingUi(block)) return "bg-success/35";
  return toolCall.status === "doing" ? "bg-primary/35" : "bg-success/35";
}

function toolNamesLabel(block: ChatMessageBlock): string {
  const calls = toolCallsForBlock(block);
  if (calls.length === 0) return "";
  const counts = new Map<string, number>();
  const order: string[] = [];
  for (const call of calls) {
    const name = toolCallDisplayName(String(call.name || "").trim()) || toolTimelineText("unknownTool");
    if (!counts.has(name)) {
      counts.set(name, 0);
      order.push(name);
    }
    counts.set(name, (counts.get(name) || 0) + 1);
  }
  return order
    .map((name) => {
      const total = counts.get(name) || 0;
      return total > 1 ? `${name}（+${total - 1}）` : name;
    })
    .join("，");
}

function formatDispatchElapsed(ms: number): string {
  const totalSeconds = Math.max(0, Math.round(Number(ms || 0) / 1000));
  const days = Math.floor(totalSeconds / 86400);
  const hours = Math.floor((totalSeconds % 86400) / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const padded = (value: number) => String(value).padStart(2, "0");
  if (days > 0) return t('chat.messageItem.durationDays', { days, hours: padded(hours), minutes: padded(minutes), seconds: padded(seconds) });
  if (hours > 0) return t('chat.messageItem.durationHours', { hours: padded(hours), minutes: padded(minutes), seconds: padded(seconds) });
  if (minutes > 0) return t('chat.messageItem.durationMinutes', { minutes: padded(minutes), seconds: padded(seconds) });
  return t('chat.messageItem.durationSeconds', { seconds: padded(seconds) });
}

function numericMetaValue(block: ChatMessageBlock, key: string): number {
  const fromBlock = Number((block as ChatMessageBlock & Record<string, unknown>)[key]);
  if (Number.isFinite(fromBlock) && fromBlock > 0) return fromBlock;
  const meta = (block.providerMeta || {}) as Record<string, unknown>;
  const fromMeta = Number(meta[key]);
  return Number.isFinite(fromMeta) && fromMeta > 0 ? fromMeta : 0;
}

function frontendDispatchElapsedLabel(block: ChatMessageBlock): string {
  if (!showStreamingUi(block)) return "";
  const messageId = String(block.sourceMessageId || block.id || "").trim();
  // 优先读独立计时器状态：它每秒更新但不触碰消息对象，避免带动虚拟列表重算；
  // 无活跃计时器时（历史消息/缓存恢复）回退读 block 投影里的耗时字段。
  const liveElapsedMs = messageId ? frontendDispatchElapsedByMessageId.get(messageId) : undefined;
  const elapsedMs = liveElapsedMs ?? (numericMetaValue(block, "frontendDispatchElapsedMs")
    || numericMetaValue(block, "_frontendDispatchElapsedMs"));
  if (elapsedMs <= 0) return "";
  return formatDispatchElapsed(elapsedMs);
}

function handleSelectionRowClick(event: MouseEvent): void {
  if (!props.selectionModeEnabled) return;
  const target = event.target as HTMLElement | null;
  if (!target) return;
  if (target.closest('[data-selection-ignore="true"], button, a, input, textarea, select, summary, label')) {
    return;
  }
  emit("toggleMessageSelected", props.selectionKey);
}

function hasNativeTextSelection(): boolean {
  try {
    const selection = window.getSelection?.();
    if (!selection || selection.rangeCount === 0 || selection.isCollapsed) return false;
    if (!String(selection.toString() || "").trim()) return false;
    // 选区必须落在本条消息内：主会话与追问面板同时存在两份 ChatView，
    // 只看全局有没有选区会让别处的选区压住这里的右键菜单和推理块展开。
    const root = messageRootRef.value;
    if (!root) return false;
    const anchorNode = selection.anchorNode;
    const focusNode = selection.focusNode;
    return (!!anchorNode && root.contains(anchorNode)) || (!!focusNode && root.contains(focusNode));
  } catch {
    return false;
  }
}

function handleGlobalPointerDownForContextMenu(event: PointerEvent) {
  const target = event.target;
  if (!(target instanceof Node)) {
    closeContextMenu();
    return;
  }
  if (contextMenuRef.value?.contains(target)) return;
  closeContextMenu();
}

function openContextMenu(event: MouseEvent) {
  if (hasNativeTextSelection()) {
    closeContextMenu();
    return;
  }
  mathContextCopyText.value = "";
  event.preventDefault();
  const menuWidth = 176; // w-44
  const menuHeight = 236; // estimate
  const margin = 8;
  const viewportWidth = window.innerWidth || document.documentElement.clientWidth || 0;
  const viewportHeight = window.innerHeight || document.documentElement.clientHeight || 0;
  contextMenuX.value = Math.min(Math.max(margin, event.clientX), viewportWidth - menuWidth - margin);
  contextMenuY.value = Math.min(Math.max(margin, event.clientY), viewportHeight - menuHeight - margin);
  contextMenuOpen.value = true;
  window.addEventListener("pointerdown", handleGlobalPointerDownForContextMenu, true);
}

// 传给 AppMarkdownRenderer 的事件处理器必须是稳定引用：写成模板里的内联箭头，
// 每次父组件渲染都会生成新函数，子组件 props 被判为变化，块级边界整片失效
function handleOpenImagePreview(image: { mime?: string; bytesBase64?: string; dataUrl?: string; localPath?: string; src?: string; alt?: string }): void {
  emit("openImagePreview", image);
}

function handleAssistantLinkClick(event: MouseEvent): void {
  emit("assistantLinkClick", event);
}

function openMathContextMenu(payload: { clientX: number; clientY: number; copyText: string }) {
  if (!String(payload.copyText || "").trim()) return;
  const menuWidth = 176; // w-44
  const menuHeight = 272; // estimate with extra entries
  const margin = 8;
  const viewportWidth = window.innerWidth || document.documentElement.clientWidth || 0;
  const viewportHeight = window.innerHeight || document.documentElement.clientHeight || 0;
  mathContextCopyText.value = payload.copyText;
  contextMenuX.value = Math.min(Math.max(margin, payload.clientX), viewportWidth - menuWidth - margin);
  contextMenuY.value = Math.min(Math.max(margin, payload.clientY), viewportHeight - menuHeight - margin);
  contextMenuOpen.value = true;
  window.addEventListener("pointerdown", handleGlobalPointerDownForContextMenu, true);
}

function closeContextMenu() {
  contextMenuOpen.value = false;
  mathContextCopyText.value = "";
  window.removeEventListener("pointerdown", handleGlobalPointerDownForContextMenu, true);
}

function closeRawMessageData() {
  rawMessageDataOpen.value = false;
}

async function copyTextToClipboard(text: string) {
  if (!String(text || "").trim()) return;
  try {
    await writeTransportClipboardText(text);
  } catch {}
}

function handleContextMenuAction(action: string) {
  const mathCopyText = mathContextCopyText.value;
  closeContextMenu();
  if (action === "select") {
    // 多选模式忙碌时禁用；分支/转发等子代理操作不受影响
    if (props.chatting || props.busy || props.frozen) return;
    emit("enterSelectionMode", props.selectionKey);
  } else if (action === "copy") {
    emit("copyMessage", props.block);
  } else if (action === "copyMath") {
    void copyTextToClipboard(mathCopyText);
  } else if (action === "copyAsImage") {
    void copyCurrentMessageAsImage();
  } else if (action === "showRawData") {
    if (isDevBuild) rawMessageDataOpen.value = true;
  } else if (action === "branchFromMessage") {
    const turnId = recallTurnId(props.block);
    if (!turnId) return;
    emit("createConversationBranchFromTurn", { turnId });
  } else if (action === "recall") {
    const turnId = recallTurnId(props.block);
    if (!turnId) return;
    emit("recallTurn", { turnId });
  }
}

function currentMessageShareBlock(): ChatMessageBlock | null {
  const sourceId = String(props.block.sourceMessageId || props.block.id || "").trim();
  if (!sourceId) return null;
  return props.block;
}

async function copyCurrentMessageAsImage() {
  if (copyMessageImageBusy.value || props.selectionModeEnabled) return;
  const messageBlock = currentMessageShareBlock();
  if (!messageBlock) return;
  copyMessageImageBusy.value = true;
  try {
    // 动态引入：share-generator → chat-export-render → ShareDocument → 本组件，
    // 静态引入会闭合成环，环上有顶层副作用，TDZ 风险是真实的。
    const { generateShareFromBlocks } = await import("../utils/share-generator");
    const generated = await generateShareFromBlocks({
      blocks: [messageBlock],
      formats: ["png"],
      title: String(t("chat.shareDocumentTitle")),
      subtitle: String(t("chat.shareDocumentSubtitle", { count: 1 })),
      userAlias: props.userAlias,
      userAvatarUrl: props.userAvatarUrl,
      personaNameMap: props.personaNameMap,
      personaAvatarUrlMap: props.personaAvatarUrlMap,
      trigger: "single_message_copy_image",
    });
    const dataUrl = String(generated.pngDataUrl || "");
    if (!dataUrl) {
      emit("copyMessageImageFailed");
      return;
    }
    const copied = await writeTransportClipboardImage({ base64: dataUrl, mime: "image/png" });
    if (!copied) {
      emit("copyMessageImageFailed");
      return;
    }
    emit("copyMessageImageDone");
  } catch (error) {
    console.warn("[消息复制图片] 失败", error);
    emit("copyMessageImageFailed");
  } finally {
    copyMessageImageBusy.value = false;
  }
}

function formatThinkAsMarkdown(raw: string): string {
  const input = raw || "";
  const openTag = "<think>";
  const closeTag = "</think>";
  let output = "";
  let cursor = 0;

  while (cursor < input.length) {
    const openIdx = input.indexOf(openTag, cursor);
    if (openIdx < 0) {
      output += input.slice(cursor);
      break;
    }

    output += input.slice(cursor, openIdx);
    const afterOpen = openIdx + openTag.length;
    const closeIdx = input.indexOf(closeTag, afterOpen);
    if (closeIdx < 0) {
      const tail = input.slice(afterOpen).trim();
      if (tail) output += `\n\n*${tail}*`;
      cursor = input.length;
      break;
    }

    const inner = input.slice(afterOpen, closeIdx).trim();
    if (inner) output += `\n\n*${inner}*\n\n`;
    cursor = closeIdx + closeTag.length;
  }

  return output.trim();
}

function formatAssistantStreamingText(block: ChatMessageBlock): string {
  return formatThinkAsMarkdown(stripToolcallMarkers(String(block.text || "")));
}



function normalizeRenderedLocalLinks() {
  const container = markdownContainerRef.value;
  if (!container) return;
  const anchors = Array.from(container.querySelectorAll("a[href]"));
  for (const anchor of anchors) {
    const rawHref = anchor.getAttribute("href")?.trim() || "";
    const normalizedHref = normalizeLocalLinkHref(rawHref);
    if (normalizedHref && normalizedHref !== rawHref) {
      anchor.setAttribute("href", normalizedHref);
    }
  }
}

function textNeedsWideBubble(text: string): boolean {
  return /```(?:\s*)mermaid\b/i.test(text)
    || /```[\w-]*\s*[\r\n]/i.test(text)
    || /\|[^\n\r]+\|\s*[\r\n]\s*\|(?:\s*:?-+:?\s*\|)+/m.test(text)
    || /^\s*\|.+?\|.+?\|/m.test(text);
}

function isImageMime(mime: string): boolean {
  return (mime || "").trim().toLowerCase().startsWith("image/");
}

function isPdfMime(mime: string): boolean {
  return (mime || "").trim().toLowerCase() === "application/pdf";
}

function imageCacheKey(image: { mime: string; bytesBase64?: string; mediaRef?: string }): string {
  const mime = String(image.mime || "").trim().toLowerCase();
  const mediaRef = String(image.mediaRef || "").trim();
  if (mediaRef) return `${mime}::${mediaRef}`;
  const bytesBase64 = String(image.bytesBase64 || "").trim();
  return `${mime}::inline::${bytesBase64}`;
}

function imageRenderKey(index: number): string {
  return `${String(props.block.id || "").trim() || "message"}::${index}`;
}

async function loadImageDataUrl(image: { mime: string; bytesBase64?: string; mediaRef?: string }): Promise<string> {
  const mime = String(image.mime || "").trim() || "image/webp";
  const bytesBase64 = String(image.bytesBase64 || "").trim();
  // 以 @ 开头的是引用而非内联数据，拼出来是坏 URI
  if (bytesBase64 && !bytesBase64.startsWith("@")) {
    return `data:${mime};base64,${bytesBase64}`;
  }
  const mediaRef = String(image.mediaRef || "").trim();
  if (!mediaRef) return "";
  const cacheKey = imageCacheKey(image);
  const cached = imageDataUrlCache.get(cacheKey);
  if (cached) return cached;
  const pending = imageDataUrlPromiseCache.get(cacheKey);
  if (pending) return pending;
  const legacyMarker = mediaRef.startsWith("@media:") || mediaRef.startsWith("@download:");
  const task = readTransportChatImage({
    ...(legacyMarker ? { mediaRef } : { path: mediaRef }),
    mime,
  })
    .then((result) => {
      const dataUrl = String(result?.dataUrl || "").trim();
      if (dataUrl) imageDataUrlCache.set(cacheKey, dataUrl);
      imageDataUrlPromiseCache.delete(cacheKey);
      return dataUrl;
    })
    .catch((error) => {
      imageDataUrlPromiseCache.delete(cacheKey);
      throw error;
    });
  imageDataUrlPromiseCache.set(cacheKey, task);
  return task;
}

watchEffect(() => {
  const nextEntries = props.block.images
    .map((image, index) => {
      const src = image.bytesBase64
        ? `data:${image.mime};base64,${image.bytesBase64}`
        : "";
      return [imageRenderKey(index), src] as const;
    })
    .filter((entry) => !!entry[1]);
  if (nextEntries.length <= 0) return;
  resolvedImageSrcMap.value = {
    ...resolvedImageSrcMap.value,
    ...Object.fromEntries(nextEntries),
  };
});

watchEffect(() => {
  for (const [index, image] of props.block.images.entries()) {
    if (!isImageMime(image.mime) || image.bytesBase64 || !image.mediaRef) continue;
    const key = imageRenderKey(index);
    if (resolvedImageSrcMap.value[key]) continue;
    void loadImageDataUrl(image)
      .then((dataUrl) => {
        if (!dataUrl || disposed) return;
        resolvedImageSrcMap.value = {
          ...resolvedImageSrcMap.value,
          [key]: dataUrl,
        };
      })
      .catch((error) => {
        console.warn("[聊天图片] 懒加载失败", {
          messageId: props.block.id,
          mediaRef: image.mediaRef,
          error,
        });
      });
  }
});

watchPostEffect(() => {
  void nextTick(() => {
    normalizeRenderedLocalLinks();
  });
});

// ==================== 正文气泡高度渐变跟随 ====================
// 流式正文与思考/工具块同构：每换一行整块上跳一行，虚拟列表与滚动条跟着跳一次。
// 做法与口径统一在 composables/use-gradual-height.ts，这里只负责驱动与何时让开。
//
// 与思考块的唯一差别是步长上限：正文被裁就是读不到，一次撑开很大的块（代码块、表格、图片）
// 必须几帧内补齐，不能让「文字已经渲染、框还没撑开」拖上半秒。
const assistantBubbleRef = ref<HTMLElement | null>(null);
/** 底部渐隐只吃掉按钮那一条（与 pb 的 2rem 一致），不压到正文。
 *  用内联样式而不是 Tailwind 任意值：任意值里嵌 calc 与 CSS 变量在 JIT 下不一定生成。 */
const activityMaskStyle = {
  maskImage: "linear-gradient(to bottom, #000 calc(100% - 2rem), transparent)",
  WebkitMaskImage: "linear-gradient(to bottom, #000 calc(100% - 2rem), transparent)",
};

const bubbleFollow = createGradualHeight();

let bubbleFollowRaf = 0;

function scheduleBubbleFollow(): void {
  if (bubbleFollowRaf) return;
  bubbleFollowRaf = requestAnimationFrame(stepBubbleFollow);
}

function stepBubbleFollow(): void {
  bubbleFollowRaf = 0;
  const el = assistantBubbleRef.value;
  if (!el) return;
  const live = props.block.isStreaming === true;
  // 视口裁剪与高度追赶都在 step 内部一次完成，避免每帧重复调用 getBoundingClientRect()
  const chasing = bubbleFollow.step(el, live);
  // 追平即停（chasing=false），不再在流式等待期 100~165Hz 空转；
  // 后续新内容写入 DOM 时由 MutationObserver 与 onUpdated 重新唤醒。
  if (chasing) scheduleBubbleFollow();
}

watch(
  [assistantBubbleRef, () => props.block.isStreaming === true],
  ([el, live], _prev, onCleanup) => {
    if (!el || !live) return;
    scheduleBubbleFollow();
    const stopObserve = observeGradualContent(el, scheduleBubbleFollow);
    onCleanup(() => {
      stopObserve();
      if (assistantBubbleRef.value) scheduleBubbleFollow();
    });
  },
  { flush: "post" },
);

onUpdated(scheduleBubbleFollow);

onMounted(() => {
  relativeTimeNowTimer = window.setInterval(() => {
    relativeTimeNowTick.value = Date.now();
  }, 60_000);
});

onBeforeUnmount(() => {
  closeContextMenu();
  // 更新条的播放定时器必须随卸载清掉：虚拟列表会反复挂载卸载，漏一处就会往已销毁的组件写状态
  statusLabelQueue.dispose();
  if (relativeTimeNowTimer) {
    window.clearInterval(relativeTimeNowTimer);
    relativeTimeNowTimer = 0;
  }
  if (bubbleFollowRaf) {
    cancelAnimationFrame(bubbleFollowRaf);
    bubbleFollowRaf = 0;
  }
  // 卸载时把高度交回布局，别把钉住的内联 max-height 留在 DOM 上
  const bubbleEl = assistantBubbleRef.value;
  if (bubbleEl) bubbleFollow.release(bubbleEl);
  disposed = true;
});

/** 下载成功后就地替换该条 part 的渲染数据；key 是 block.images 的下标 */
const remoteImageOverrides = ref<Record<number, ChatMessageImageEntry>>({});
/** 每张远程草稿的运行态：缺省=未下载，downloading=请求中，failed=失败可重试 */
const remoteImageState = ref<Record<string, "downloading" | "failed">>({});

const effectiveImages = computed<ChatMessageImageEntry[]>(() =>
  props.block.images.map((image, index) => remoteImageOverrides.value[index] ?? image),
);

function remoteImageStatus(index: number): "idle" | "downloading" | "failed" {
  return remoteImageState.value[imageRenderKey(index)] || "idle";
}

function remoteImageDraftText(index: number): string {
  const status = remoteImageStatus(index);
  if (status === "downloading") return t("chat.messageItem.remoteMediaDownloading");
  if (status === "failed") return t("chat.messageItem.remoteMediaDownloadFailed");
  return t("chat.messageItem.remoteMediaNotDownloaded");
}

/** 语音与图片同一套草稿口径：下载成功后就地替换该条 part 的渲染数据，key 是 block.audios 的下标 */
const remoteAudioOverrides = ref<Record<number, ChatMessageAudioEntry>>({});
const remoteAudioState = ref<Record<string, "downloading" | "failed">>({});

const effectiveAudios = computed<ChatMessageAudioEntry[]>(() =>
  props.block.audios.map((audio, index) => remoteAudioOverrides.value[index] ?? audio),
);

function remoteAudioDraftText(index: number): string {
  const status = remoteAudioState.value[audioRenderKey(index)] || "idle";
  if (status === "downloading") return t("chat.messageItem.remoteMediaDownloading");
  if (status === "failed") return t("chat.messageItem.remoteMediaDownloadFailed");
  return t("chat.messageItem.remoteMediaNotDownloaded");
}

function remoteAudioStatus(index: number): "idle" | "downloading" | "failed" {
  return remoteAudioState.value[audioRenderKey(index)] || "idle";
}

/** 只有用户点击语音草稿才会走到这里；失败留在草稿上显示可重试文案 */
async function downloadRemoteAudio(audio: ChatMessageAudioEntry, index: number) {
  const key = audioRenderKey(index);
  if (remoteAudioStatus(index) === "downloading") return;
  const conversationId = String(props.activeConversationId || "").trim();
  const messageId = String(props.block.sourceMessageId || props.block.rawMessage?.id || "").trim();
  const partIndex = audio.partIndex;
  if (!conversationId || !messageId || partIndex === undefined) {
    console.warn("[聊天语音] 远程语音缺少定位信息，无法下载", { conversationId, messageId, partIndex });
    remoteAudioState.value = { ...remoteAudioState.value, [key]: "failed" };
    return;
  }
  remoteAudioState.value = { ...remoteAudioState.value, [key]: "downloading" };
  try {
    const result = await downloadChatRemoteMedia({ conversationId, messageId, partIndex });
    const raw = (result?.part || {}) as {
      mime?: string;
      bytesBase64?: string;
      bytes_base64?: string;
      path?: string;
      name?: string;
    };
    const mime = String(raw.mime || audio.mime || "audio/webm").trim() || "audio/webm";
    const bytes = String(raw.bytesBase64 || raw.bytes_base64 || "").trim();
    const path = String(raw.path || "").trim();
    const name = String(raw.name || audio.name || "").trim() || undefined;
    let nextEntry: ChatMessageAudioEntry;
    if (bytes && !bytes.startsWith("@")) {
      nextEntry = { mime, bytesBase64: bytes, mediaRef: undefined, name };
    } else if (path) {
      nextEntry = { mime, mediaRef: path, bytesBase64: undefined, name };
    } else {
      throw new Error("下载完成但没有可播放的语音数据");
    }
    remoteAudioOverrides.value = { ...remoteAudioOverrides.value, [index]: nextEntry };
    const nextState = { ...remoteAudioState.value };
    delete nextState[key];
    remoteAudioState.value = nextState;
  } catch (error) {
    console.warn("[聊天语音] 远程语音下载失败", { conversationId, messageId, partIndex, error });
    remoteAudioState.value = { ...remoteAudioState.value, [key]: "failed" };
  }
}

function audioRenderKey(index: number): string {
  return `${String(props.block.id || "").trim() || "message"}::audio::${index}`;
}

/** 用后端返回的 part 生成渲染条目：优先内联 base64，其次落盘路径，都没有就保持草稿 */
function imageEntryFromDownloadedPart(
  part: unknown,
  fallback: ChatMessageImageEntry,
): ChatMessageImageEntry {
  const raw = (part || {}) as {
    mime?: string;
    bytesBase64?: string;
    bytes_base64?: string;
    path?: string;
    name?: string;
  };
  const mime = String(raw.mime || fallback.mime || "image/webp").trim() || "image/webp";
  const bytes = String(raw.bytesBase64 || raw.bytes_base64 || "").trim();
  if (bytes && !bytes.startsWith("@")) {
    return { ...fallback, mime, bytesBase64: bytes, mediaRef: undefined, remoteMediaUrl: undefined };
  }
  const path = String(raw.path || "").trim();
  if (path) {
    return { ...fallback, mime, mediaRef: path, bytesBase64: undefined, remoteMediaUrl: undefined };
  }
  return { ...fallback, mime };
}

/** 只有用户点击草稿才会走到这里；失败留在草稿上显示可重试文案 */
async function downloadRemoteImage(image: ChatMessageImageEntry, index: number) {
  const key = imageRenderKey(index);
  if (remoteImageStatus(index) === "downloading") return;
  const conversationId = String(props.activeConversationId || "").trim();
  const messageId = String(props.block.sourceMessageId || props.block.rawMessage?.id || "").trim();
  const partIndex = image.partIndex;
  if (!conversationId || !messageId || partIndex === undefined) {
    console.warn("[聊天图片] 远程图片缺少定位信息，无法下载", { conversationId, messageId, partIndex });
    remoteImageState.value = { ...remoteImageState.value, [key]: "failed" };
    return;
  }
  remoteImageState.value = { ...remoteImageState.value, [key]: "downloading" };
  try {
    const result = await downloadChatRemoteMedia({ conversationId, messageId, partIndex });
    const nextEntry = imageEntryFromDownloadedPart(result?.part, image);
    const src = await loadImageDataUrl(nextEntry);
    if (!src) throw new Error("下载完成但没有可显示的图片数据");
    remoteImageOverrides.value = { ...remoteImageOverrides.value, [index]: nextEntry };
    resolvedImageSrcMap.value = { ...resolvedImageSrcMap.value, [key]: src };
    const nextState = { ...remoteImageState.value };
    delete nextState[key];
    remoteImageState.value = nextState;
  } catch (error) {
    console.warn("[聊天图片] 远程图片下载失败", { conversationId, messageId, partIndex, error });
    remoteImageState.value = { ...remoteImageState.value, [key]: "failed" };
  }
}

function resolvedImageSrc(
  image: { mime: string; bytesBase64?: string; mediaRef?: string },
  index: number,
): string {
  const direct = String(image.bytesBase64 || "").trim();
  if (direct && !direct.startsWith("@")) return `data:${image.mime};base64,${direct}`;
  return String(resolvedImageSrcMap.value[imageRenderKey(index)] || "").trim();
}

function openResolvedImagePreview(
  image: { mime: string; bytesBase64?: string; mediaRef?: string },
  index: number,
) {
  const dataUrl = resolvedImageSrc(image, index);
  if (!dataUrl) return;
  emit("openImagePreview", {
    mime: image.mime,
    dataUrl,
    localPath: image.mediaRef && !image.mediaRef.startsWith("@") ? image.mediaRef : undefined,
  });
}

function openAttachmentPath(path: string) {
  const normalized = String(path || "").trim();
  if (!normalized) return;
  void openTransportWorkspaceFile(normalized).catch((error) => {
    console.warn("[聊天附件] 打开失败", { path: normalized, error });
  });
}
</script>

<style scoped>

/* 流式状态胶囊：与 ChatBubbleShell 原气泡头那颗完全同源（中性底、caption 字号、全圆角），
   只是位置从名字右边挪到了第二行，样式一个值都不改 */
.pai-status-capsule {
  /* 外壳常驻两态：盒子几何与字体度量都在这里，只有「运行中」挂修饰类。
     两态共用同一套度量，字号都走 --text-xs，不会一边改一边失配。 */
  display: inline-flex;
  align-items: center;
  align-self: center;
  gap: 0.2rem;
  line-height: 1.25;
  /* 数字等宽：已思考(N)、用时 N 秒都在变，比例数字每变一次就左右横跳 */
  font-variant-numeric: tabular-nums;
  padding-block: 0.1rem;
  font-size: var(--text-xs);
  min-width: 0;
  overflow: hidden;
}

/* 「运行中」才有的胶囊外观。只写装饰，绝不覆盖外壳的几何与字体度量。 */
.pai-status-capsule--streaming {
  padding-inline: 0.45rem;
  border-radius: 999px;
  background: color-mix(in oklab, var(--color-base-content) 8%, transparent);
  color: color-mix(in oklab, var(--color-base-content) 72%, transparent);
}

.pai-status-capsule-text {
  display: block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pai-chat-message-row {
  width: 100%;
  padding-bottom: 0.875rem;
}

.pai-chat-message-row-selectable {
  padding-inline: 2rem;
}

.pai-chat-message-row.pai-chat-message-row-mobile {
  padding-inline: 0.5rem;
}

.pai-message-selection-control {
  position: absolute;
  top: 0.45rem;
  z-index: 2;
  display: flex;
  width: 1.25rem;
  justify-content: center;
}

.pai-message-selection-control-left {
  left: 0.35rem;
}

.pai-message-selection-control-right {
  right: 0.35rem;
}

.pai-message-continued {
  padding-top: 0;
}

.pai-meme-segment-flow {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.35rem 0.45rem;
}

.pai-meme-text-segment {
  min-width: 0;
}

.pai-inline-meme {
  display: inline-block;
  max-height: 4.5rem;
  max-width: min(8rem, 40vw);
  border-radius: 0.85rem;
  object-fit: contain;
  vertical-align: middle;
}

.pai-local-image-wrapper {
  display: inline-block;
  vertical-align: middle;
}

.pai-local-image-thumbnail {
  max-height: 18rem;
  max-width: min(28rem, 80vw);
  border-radius: 0.5rem;
  object-fit: contain;
  cursor: zoom-in;
}

.pai-local-image-placeholder {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 6rem;
  max-width: min(16rem, 60vw);
  height: 4rem;
  border-radius: 0.5rem;
  opacity: 0.5;
  font-size: var(--text-sm);
  overflow: hidden;
  text-overflow: ellipsis;
}

.pai-local-image-unavailable {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 4rem;
  max-width: min(12rem, 50vw);
  height: 3rem;
  border-radius: 0.5rem;
  opacity: 0.3;
  font-size: var(--text-xs);
  border: 1px dashed currentColor;
  overflow: hidden;
  text-overflow: ellipsis;
}


.pai-inline-meme-markdown:deep(.markdown-renderer),
.pai-inline-meme-markdown:deep(.node-slot),
.pai-inline-meme-markdown:deep(.node-content) {
  display: inline;
}

.pai-inline-meme-markdown:deep(.paragraph-node),
.pai-inline-meme-markdown:deep(.text-node),
.pai-inline-meme-markdown:deep(.strong-node),
.pai-inline-meme-markdown:deep(.emphasis-node),
.pai-inline-meme-markdown:deep(.link-node),
.pai-inline-meme-markdown:deep(.inline-code-node) {
  display: inline;
  margin: 0;
}


.assistant-markdown :deep(.pai-markdown-content.prose) {
  --tw-prose-body: currentColor;
  --tw-prose-headings: currentColor;
  --tw-prose-lead: currentColor;
  --tw-prose-links: var(--color-base-content);
  --tw-prose-bold: currentColor;
  --tw-prose-counters: currentColor;
  --tw-prose-bullets: color-mix(in srgb, var(--color-base-content) 50%, transparent);
  --tw-prose-hr: color-mix(in srgb, var(--color-base-content) 15%, transparent);
  --tw-prose-quotes: currentColor;
  --tw-prose-quote-borders: color-mix(in srgb, var(--color-base-content) 20%, transparent);
  --tw-prose-captions: color-mix(in srgb, var(--color-base-content) 75%, transparent);
  --tw-prose-code: currentColor;
  --tw-prose-pre-code: currentColor;
  --tw-prose-pre-bg: var(--color-base-200);
  --tw-prose-th-borders: color-mix(in srgb, var(--color-base-content) 20%, transparent);
  --tw-prose-td-borders: color-mix(in srgb, var(--color-base-content) 15%, transparent);
}

.assistant-markdown :deep(.pai-markdown-content) {
  min-width: 0;
  max-width: 100%;
  overflow: visible !important;
  max-height: none !important;
  height: auto !important;
  font-family: inherit;
  font-size: var(--text-sm);
  line-height: inherit;
}

.assistant-markdown :deep(.pai-markdown-content .paragraph-node),
.assistant-markdown :deep(.pai-markdown-content .heading-node),
.assistant-markdown :deep(.pai-markdown-content .list-node),
.assistant-markdown :deep(.pai-markdown-content .list-item),
.assistant-markdown :deep(.pai-markdown-content .blockquote),
.assistant-markdown :deep(.pai-markdown-content .link-node),
.assistant-markdown :deep(.pai-markdown-content .strong-node),
.assistant-markdown :deep(.pai-markdown-content .inline-code),
.assistant-markdown :deep(.pai-markdown-content .table-node-wrapper),
.assistant-markdown :deep(.pai-markdown-content .hr-node) {
  font-size: inherit;
  line-height: inherit;
}

.assistant-markdown :deep(.pai-markdown-content.markdown-renderer) {
  content-visibility: visible !important;
  contain: none !important;
  contain-intrinsic-size: auto !important;
}

.assistant-markdown :deep(.pai-markdown-content .markdown-renderer),
.assistant-markdown :deep(.pai-markdown-content .node-slot),
.assistant-markdown :deep(.pai-markdown-content .node-content),
.assistant-markdown :deep(.pai-markdown-content .text-node) {
  font-size: inherit;
  line-height: inherit;
}

.assistant-markdown :deep(.pai-markdown-content .code-block-container),
.assistant-markdown :deep(.pai-markdown-content ._mermaid) {
  content-visibility: visible !important;
  contain: none !important;
  contain-intrinsic-size: auto !important;
}

.assistant-markdown :deep(.pai-markdown-content > :first-child) {
  margin-top: 0;
}

.assistant-markdown :deep(.pai-markdown-content > :last-child) {
  margin-bottom: 0;
}

.assistant-markdown :deep(.pai-markdown-content :where(p,ul,ol,blockquote,pre,table,figure,.paragraph-node,.list-node,.blockquote,.table-node-wrapper,.code-block-container,._mermaid,.vmr-container)) {
  margin-top: 0.25rem;
  margin-bottom: 0.25rem;
}

.assistant-markdown :deep(.pai-markdown-content :where(h1,h2,h3,h4,.heading-node)) {
  margin-top: 0.7rem;
  margin-bottom: 0.32rem;
  line-height: 1.5;
}

.assistant-markdown :deep(.pai-markdown-content :where(h1,.heading-node.heading-1)) {
  font-size: var(--text-2xl);
}

.assistant-markdown :deep(.pai-markdown-content :where(h2,.heading-node.heading-2)) {
  font-size: var(--text-xl);
}

.assistant-markdown :deep(.pai-markdown-content :where(h3,.heading-node.heading-3)) {
  font-size: var(--text-lg);
}

.assistant-markdown :deep(.pai-markdown-content :where(h4,.heading-node.heading-4)) {
  font-size: var(--text-base);
}

.assistant-markdown :deep(.pai-markdown-content :where(ul,ol,.list-node)) {
  padding-left: 1.05rem;
}

.assistant-markdown :deep(.pai-markdown-content :where(li,.list-item)) {
  margin: 0.12rem 0;
  padding-left: 0;
  line-height: 1.65;
}

.assistant-markdown :deep(.pai-markdown-content :where(li,.list-item) > :where(p,ul,ol,.paragraph-node,.list-node)) {
  margin-top: 0.2rem;
  margin-bottom: 0.2rem;
}

.assistant-markdown :deep(.pai-markdown-content :where(blockquote,.blockquote)) {
  padding: 0.5rem 0.68rem 0.5rem 0.82rem;
}

.assistant-markdown :deep(.pai-markdown-content :where(blockquote,.blockquote) .markdown-renderer),
.assistant-markdown :deep(.pai-markdown-content :where(ul,ol,.list-node,li,.list-item) .markdown-renderer) {
  font-size: inherit;
  line-height: inherit;
}

.assistant-markdown :deep(.pai-markdown-content :where(hr,.hr-node)) {
  margin: 0.65rem 0;
}

/* 正文里的行内代码统一收到 xs 档；标题里不适用——标题本来就要大，
   code 套这个档会被缩成正文尺寸，跟两侧的标题文字断开 */
.assistant-markdown :deep(.pai-markdown-content :where(:not(pre) > code,.inline-code):not(.code-block-container *):not(.pai-md-heading *)) {
  font-size: var(--text-xs);
}

/* 标题内跟着标题自己的字号走 */
.assistant-markdown :deep(.pai-markdown-content .pai-md-heading :where(code,.inline-code)) {
  font-size: inherit;
}

.assistant-markdown :deep(.pai-markdown-content :where(table,.table-node)),
.assistant-markdown :deep(.pai-md-table) {
  font-size: var(--text-sm);
  margin: 0 !important;
}

.assistant-markdown :deep(.pai-markdown-content ._mermaid) {
  width: 100%;
}

.assistant-markdown {
  --pai-chat-rich-block-bg: var(--color-base-100);
}

.assistant-markdown :deep(.pai-markdown-content :where(blockquote,.blockquote)) {
  background: var(--pai-chat-rich-block-bg);
}

.assistant-markdown :deep(.pai-markdown-content .pai-md-details) {
  background: transparent;
  border: 0;
  padding: 0;
}

.pai-assistant-segment-list {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

/* 无气泡模式：去掉气泡内边距，正文左缘直接与消息头/底栏对齐 */
.pai-assistant-bubble[data-bubble-background="off"] .pai-assistant-segment-list {
  gap: 0.375rem;
}

.pai-assistant-segment {
  min-width: 0;
}

.pai-assistant-bubble[data-bubble-background="off"] .pai-assistant-segment {
  position: relative;
  width: 100%;
  padding: 0;
}

.pai-assistant-bubble[data-bubble-background="off"] .pai-assistant-segment-text {
  display: block;
  width: 100%;
  padding: 0;
}

/* 段即一个气泡 */
.pai-assistant-segment-text {
  display: inline-block;
  width: fit-content;
  max-width: 100%;
  padding: 0.68rem 1rem;
}

/* 段里带富块（代码块 / 表格 / 图表 / 沙箱 / 公式）时回到整行宽度，否则 fit-content 会把内容压窄 */
.pai-assistant-segment:has(
  .pai-md-code-block,
  .pai-md-table-wrap,
  .pai-md-mermaid-shell,
  .pai-sandbox,
  .pai-md-sandbox-skeleton,
  .pai-md-math-block
) {
  display: block;
  width: 100%;
}

/* ==================== 1. 气泡模式：富块化为横向通栏楼层（Band Floor） ==================== */
.pai-assistant-bubble[data-bubble-background="on"] {
  --pai-bubble-floor-bg: color-mix(in srgb, var(--color-base-200) 50%, var(--color-base-100));
  --pai-bubble-floor-border: color-mix(in srgb, var(--color-base-content) 10%, transparent);
}

.pai-assistant-bubble[data-bubble-background="on"] .pai-assistant-segment-text {
  border-radius: var(--radius-box, 1rem);
  background: var(--app-chat-message-surface);
  overflow: hidden; /* 保证抵边楼层的负 margin 被气泡圆角自然裁切 */
}

/* 富块通栏抵边（左右 -1rem 负 margin 抵消 segment padding 1rem） */
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-code-block),
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table-wrap),
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-mermaid-shell),
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-sandbox-skeleton),
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-math-block) {
  margin-left: -1rem;
  margin-right: -1rem;
  width: calc(100% + 2rem);
  max-width: calc(100% + 2rem);
  border-radius: 0;
  border-left: 0;
  border-right: 0;
  border-top: 1px solid var(--pai-bubble-floor-border);
  border-bottom: 1px solid var(--pai-bubble-floor-border);
  background: var(--pai-bubble-floor-bg);
  box-shadow: none;
}

/* 代码块楼层细节：语言栏与代码区对齐气泡正文基准线 */
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-code-block) {
  --pai-md-code-bg: var(--pai-bubble-floor-bg);
  margin-top: 0.6rem;
  margin-bottom: 0.6rem;
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-code-title) {
  padding: 0.35rem 1rem;
  background: transparent;
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-code-body) {
  padding: 0.6rem 1rem 0.75rem 1rem;
}

/* 表格楼层细节：去外框，首尾列对齐气泡正文基准线 */
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table-wrap) {
  margin-top: 0.6rem;
  margin-bottom: 0.6rem;
  overflow-x: auto;
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table) {
  border: 0 !important;
  border-radius: 0;
  background: transparent;
  margin: 0 !important;
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table th),
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table td) {
  background: transparent !important;
  border-bottom: 1px solid var(--pai-bubble-floor-border);
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table th:first-child),
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table td:first-child) {
  padding-left: 1rem;
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table th:last-child),
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table td:last-child) {
  padding-right: 1rem;
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-table th) {
  background: color-mix(in srgb, var(--color-base-content) 3%, transparent) !important;
}

/* 图表、沙箱与公式楼层细节 */
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-mermaid-shell) {
  margin-top: 0.6rem;
  margin-bottom: 0.6rem;
  padding: 0.75rem 1rem;
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-md-math-block) {
  margin-top: 0.6rem;
  margin-bottom: 0.6rem;
  padding: 0.6rem 1rem;
}

/* 楼层位于段首或段尾时紧贴边缘，圆角由气泡容器裁切 */
.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-markdown-content > :first-child:is(
  .pai-md-code-block,
  .pai-md-table-wrap,
  .pai-md-mermaid-shell,
  .pai-md-sandbox-skeleton,
  .pai-md-math-block
)) {
  margin-top: -0.68rem;
  border-top: 0;
}

.pai-assistant-bubble[data-bubble-background="on"] :deep(.pai-markdown-content > :last-child:is(
  .pai-md-code-block,
  .pai-md-table-wrap,
  .pai-md-mermaid-shell,
  .pai-md-sandbox-skeleton,
  .pai-md-math-block
)) {
  margin-bottom: -0.68rem;
  border-bottom: 0;
}

/* ==================== 2. 非气泡模式：富块为独立卡片（Card） ==================== */
.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-code-block),
.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-table-wrap),
.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-mermaid-shell),
.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-sandbox-skeleton),
.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-math-block) {
  margin: 0.75rem 0;
  border-radius: var(--pai-md-block-radius, 0.5rem);
  border: 1px solid color-mix(in srgb, var(--color-base-content) 12%, transparent);
  background: var(--color-base-100);
  overflow: hidden;
  box-shadow: none;
}

.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-code-block) {
  --pai-md-code-bg: var(--color-base-100);
}

.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-table) {
  border: 0 !important;
  border-radius: inherit;
  margin: 0 !important;
}

.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-table th:first-child) {
  border-top-left-radius: inherit;
}

.pai-assistant-bubble[data-bubble-background="off"] :deep(.pai-md-table th:last-child) {
  border-top-right-radius: inherit;
}

.pai-assistant-bubble {
  font-size: var(--text-sm);
  transition:
    box-shadow 220ms ease,
    transform 220ms ease,
    border-color 220ms ease,
    background-color 220ms ease;
  transform-origin: top left;
}

.pai-assistant-bubble-wide {
  display: block;
  width: 100%;
  max-width: none;
}

/* 活动面板展开/收起：纯 CSS grid 行轨道过渡，可任意连点原地反转；
   内层用 overflow: clip 裁切 0fr 溢出而不创建滚动容器，保证内部思考标题 sticky 吸顶正常生效。 */
.pai-activity-panel-shell {
  display: grid;
  grid-template-rows: 0fr;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
  opacity: 0;
  transition:
    grid-template-rows 180ms cubic-bezier(0.22, 1, 0.36, 1),
    opacity 140ms ease-out;
}

.pai-activity-panel-shell.is-open {
  grid-template-rows: 1fr;
  opacity: 1;
}

.pai-activity-panel-inner {
  min-height: 0;
  min-width: 0;
  overflow: clip;
}

@media (prefers-reduced-motion: reduce) {
  .pai-activity-panel-shell {
    transition: none;
  }
}

</style>
