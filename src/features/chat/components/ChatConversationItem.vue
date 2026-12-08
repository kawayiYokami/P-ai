<template>
  <div
    class="group relative mx-1 min-w-0"
    @contextmenu.prevent="handleCardContextMenu($event)"
    @pointerdown="handleCardPointerDown($event)"
    @pointerup="handleCardPointerUp"
    @pointerleave="handleCardPointerLeave"
  >
    <!-- 单行模式（本地列表）：缩进或头像 → 标题 → 折叠按钮 → 标记区；
         综合分组下多一行摘要，首行与单行完全一致 -->
    <div
      v-if="level === 'single'"
      class="group/item relative min-w-0 rounded-lg text-left transition-[background-color,box-shadow] duration-150 ease-out"
      :class="[
        isActiveConversation
          ? (isDarkTheme ? 'bg-base-100 cursor-default' : 'bg-base-300 cursor-default')
          : 'bg-transparent hover:bg-base-300 cursor-pointer',
        isConversationVisuallyOccupied ? 'opacity-60' : '',
      ]"
      :role="isActiveConversation ? undefined : 'button'"
      :tabindex="isActiveConversation ? undefined : 0"
      @click="handleSingleRowClick"
      @keydown.enter.prevent="handleConversationCardClick"
      @keydown.space.prevent="handleConversationCardClick"
      @mouseenter="scheduleHoverPeek"
      @mouseleave="hideHoverPeek"
    >
    <div
      ref="singleRowRef"
      class="ecall-single-row relative flex min-h-8 min-w-0 items-start gap-2 py-1 pr-2.5"
      :class="effectiveBranchDepth > 0 ? 'ecall-single-row--branch' : ''"
      :style="singleRowPaddingStyle"
    >
      <!-- 左侧：综合（双行）显示 40px 头像（连续同智能体仅首条可见，分支行换极简折线）；
           项目/智能体（单行）沿用分组头透传的 --ecall-section-lead 占位，保证标题左缘与组名对齐 -->
      <template v-if="props.showAvatar">
        <!-- 分支行不要头像空槽：折线直接落在父行内容列左缘上，与父行标题/摘要同一条竖线起 -->
        <svg
          v-if="effectiveBranchDepth > 0"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.5"
          stroke-linecap="round"
          stroke-linejoin="round"
          class="mt-1 h-4 w-4 shrink-0 text-base-content/35"
          aria-hidden="true"
        >
          <path d="M5.5 3.5V8.5C5.5 10.1569 6.84315 11.5 8.5 11.5H12.5" />
        </svg>
        <div
          v-else
          class="flex shrink-0 items-center self-stretch"
          :style="leadColumnStyle"
        >
          <div
            class="avatar"
            :class="!props.avatarVisible ? 'invisible' : ''"
            aria-hidden="true"
          >
            <div
              class="flex items-center justify-center rounded-full bg-neutral font-bold text-neutral-content"
              :class="showSummaryLine ? 'h-10 w-10 text-sm' : 'h-4 w-4 text-micro'"
            >
              <img
                v-if="ownerAvatarUrl"
                :src="ownerAvatarUrl"
                :alt="ownerLabel"
                class="rounded-full object-cover"
                :class="showSummaryLine ? 'h-10 w-10' : 'h-4 w-4'"
              />
              <span v-else>{{ ownerInitial }}</span>
            </div>
          </div>
        </div>
      </template>
      <span
        v-else-if="effectiveBranchDepth === 0"
        class="relative shrink-0 self-stretch"
        :style="singleLeadColumnStyle"
        aria-hidden="true"
      ></span>
      <svg
        v-else
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        class="mt-1 h-4 w-4 shrink-0 text-base-content/35"
        aria-hidden="true"
      >
        <path d="M5.5 3.5V8.5C5.5 10.1569 6.84315 11.5 8.5 11.5H12.5" />
      </svg>

      <!-- 标题（按内容收缩，折叠按钮紧跟其后） -->
      <!-- 标题区：首行（标题 → 折叠 → 标记区），综合分组下第二行摘要与标题左缘对齐 -->
      <div class="min-w-0 flex-1 self-stretch">
      <div class="flex min-h-6 min-w-0 items-center gap-2">
      <input
        v-if="editing"
        :ref="setRenameInputRef"
        v-model="editingTitleDraft"
        type="text"
        class="input input-bordered input-sm h-8 min-h-0 flex-1 text-sm font-medium"
        @click.stop
        @mousedown.stop
        @keydown.enter.prevent="commitTitleEdit"
        @keydown.esc.prevent="cancelTitleEdit"
        @blur="commitTitleEdit"
      />
      <span
        v-else
        class="min-w-0 flex-[0_1_auto] truncate text-sm font-medium group-hover/item:text-base-content"
        :class="effectiveBranchDepth > 0 ? 'text-base-content/85' : 'text-base-content'"
      >
        {{ displayTitle }}
      </span>

      <!-- 折叠按钮：紧跟标题后，无子项时占位隐藏 -->
      <button
        v-if="props.hasChildren && !editing"
        type="button"
        class="ecall-branch-fold flex h-4 w-4 shrink-0 items-center justify-center rounded text-base-content/40 transition-[opacity,transform] duration-150 hover:bg-base-300/70 group-hover/item:text-base-content/75"
        :class="props.branchCollapsed ? '' : 'rotate-90'"
        :title="props.branchCollapsed ? t('common.expand') : t('common.collapse')"
        :aria-label="props.branchCollapsed ? t('common.expand') : t('common.collapse')"
        @keydown.stop
        @click.stop="emit('toggleBranchCollapse', itemId)"
      >
        <AppIcon name="chevron-right" class="h-3.5 w-3.5" aria-hidden="true" />
      </button>
      <span
        v-else-if="!editing"
        class="ecall-branch-fold invisible flex h-4 w-4 shrink-0 items-center justify-center"
        aria-hidden="true"
      >
        <AppIcon name="chevron-right" class="h-3.5 w-3.5" aria-hidden="true" />
      </span>

      <span class="flex-1" aria-hidden="true"></span>

      <!-- 指示位：第一行只有「标题 - 折叠 - 指示位」。同一格按优先级只显示一个状态：
           悬停出更多按钮，否则有信号灯就亮灯，再否则出时间；打开的那条只留更多 -->
      <div v-if="!editing" class="ecall-indicator-slot shrink-0">
        <button
          v-if="isLocalConversation"
          type="button"
          class="flex h-6 w-6 shrink-0 items-center justify-center rounded text-base-content transition-opacity duration-150 hover:bg-base-200"
          :class="isActiveConversation ? 'pointer-events-auto opacity-65 hover:opacity-100' : 'pointer-events-none opacity-0 group-hover/item:pointer-events-auto group-hover/item:opacity-65 hover:!opacity-100'"
          :title="t('common.more')"
          :aria-label="t('common.more')"
          @keydown.stop
          @click.stop="handleMoreMenuClick($event)"
        >
          <AppIcon name="more-horizontal" class="h-4 w-4" aria-hidden="true" />
        </button>

        <!-- 五态信号灯：待审批 > 执行中 > 错误 > 待审查 > 未读 -->
        <span
          v-if="!isActiveConversation && signalLamp === 'approval'"
          class="ecall-conv-lamp pointer-events-none shrink-0 rounded-full bg-primary transition-opacity duration-150 group-hover/item:opacity-0"
          :title="t('terminalApproval.title')"
          role="status"
          :aria-label="t('terminalApproval.title')"
        ></span>
        <span
          v-else-if="!isActiveConversation && signalLamp === 'busy'"
          class="ecall-conv-dot pointer-events-none shrink-0 rounded-full bg-base-content transition-opacity duration-150 group-hover/item:opacity-0"
          :title="t('chat.runtimeStreaming')"
          role="status"
          :aria-label="t('chat.runtimeStreaming')"
        ></span>
        <span
          v-else-if="!isActiveConversation && signalLamp === 'error'"
          class="ecall-conv-lamp pointer-events-none shrink-0 rounded-full bg-error transition-opacity duration-150 group-hover/item:opacity-0"
          :title="t('common.failed')"
          role="status"
          :aria-label="t('common.failed')"
        ></span>
        <span
          v-else-if="!isActiveConversation && signalLamp === 'review'"
          class="ecall-conv-lamp pointer-events-none shrink-0 rounded-full bg-warning transition-opacity duration-150 group-hover/item:opacity-0"
          :title="t('chat.pendingQuestionsTooltip', { count: Number(props.item.questionCount || 0) })"
          role="status"
          :aria-label="t('chat.pendingQuestionsTooltip', { count: Number(props.item.questionCount || 0) })"
        ></span>
        <span
          v-else-if="!isActiveConversation && signalLamp === 'unread'"
          class="ecall-conv-lamp pointer-events-none shrink-0 rounded-full bg-info transition-opacity duration-150 group-hover/item:opacity-0"
          :title="unreadBadge || String(props.item.unreadCount || '')"
          role="status"
          :aria-label="unreadBadge || String(props.item.unreadCount || '')"
        ></span>

        <!-- 没有任何信号灯时，这一格显示时间 -->
        <span
          v-else-if="!isActiveConversation"
          class="conversation-time-label pointer-events-none shrink-0 text-xs text-base-content/60 transition-opacity duration-150 group-hover/item:opacity-0"
        >
          {{ formatTime(item.updatedAt) }}
        </span>
      </div>
      </div>

      <!-- 综合分组：第二行摘要与标题左缘对齐（同一内容列内）；分支会话永远单行 -->
      <div
        v-if="showSummaryLine"
        class="ecall-single-summary truncate pb-1 text-xs text-base-content/60"
        :class="isTypingHeadline ? 'ecall-conv-typing' : ''"
      >{{ latestPreviewLine }}</div>
      </div>
    </div>
    </div>

    <!-- 会话项统一模板：level 决定差异（full 发言者头像、sim/mini 无左指示、remote 负责人头像；
         full/sim 两行带摘要，mini/remote 单行只有标题） -->
    <div
      v-else
      class="group/item flex min-w-0 items-center gap-2 rounded-lg px-2.5 py-1 text-left transition-[background-color,box-shadow,transform] duration-200 ease-out"
      :class="[
        isActiveConversation ? 'bg-base-100' : 'bg-transparent hover:bg-base-300/60',
        isConversationVisuallyOccupied ? 'opacity-60' : '',
        isActiveConversation ? 'cursor-default' : 'cursor-pointer',
      ]"
      :role="isActiveConversation ? undefined : 'button'"
      :tabindex="isActiveConversation ? undefined : 0"
      :title="level === 'full' ? conversationItemTitle : undefined"
      @click="handleConversationCardClick"
      @keydown.enter.prevent="handleConversationCardClick"
      @keydown.space.prevent="handleConversationCardClick"
    >
      <!-- 左侧：full 显示头像（含来源徽章），sim/mini 无左指示 -->
      <template v-if="level === 'full'">
        <div class="shrink-0" :style="leadColumnStyle">
          <div class="avatar relative overflow-visible">
            <div class="flex h-10 w-10 items-center justify-center rounded-full bg-neutral text-neutral-content">
              <img
                v-if="displaySpeakerAvatarUrl"
                :src="displaySpeakerAvatarUrl"
                :alt="displaySpeakerLabel"
                class="w-10 h-10 rounded-full object-cover"
              />
              <span v-else class="text-sm font-bold">{{ displaySpeakerInitial }}</span>
            </div>
            <span
              v-if="showSourceBadge"
              class="absolute bottom-0 left-1/2 z-20 inline-block max-w-10 -translate-x-1/2 translate-y-1/3 cursor-pointer truncate rounded-full bg-neutral px-1.5 py-[1px] text-micro font-normal leading-3 text-neutral-content shadow-sm transition-colors hover:bg-primary hover:text-primary-content"
              :title="t('chat.revealConversationSection')"
              role="button"
              tabindex="0"
              @click.stop="emit('revealSection')"
              @keydown.enter.stop.prevent="emit('revealSection')"
              @keydown.space.stop.prevent="emit('revealSection')"
            >
              {{ sourceBadgeLabel }}
            </span>
          </div>
        </div>
      </template>
      <!-- 远程视图：左侧只放负责人头像，不带来源徽章。
           列宽沿用分组前导宽度以保证各层级标题左缘对齐（那一档是按 40px 头像算的），
           头像是 24px，所以靠右放、让多出来的空白留在头像左侧，而不是夹在头像与标题之间 -->
      <template v-else-if="level === 'remote'">
        <div class="flex shrink-0 items-center justify-end" :style="leadColumnStyle">
          <div class="avatar">
            <div class="flex h-6 w-6 items-center justify-center rounded-full bg-neutral text-neutral-content">
              <img
                v-if="ownerAvatarUrl"
                :src="ownerAvatarUrl"
                :alt="ownerLabel"
                class="h-6 w-6 rounded-full object-cover"
              />
              <span v-else class="text-micro font-bold">{{ ownerInitial }}</span>
            </div>
          </div>
        </div>
      </template>
      <span v-else class="relative shrink-0 self-stretch" :style="leadColumnStyle" aria-hidden="true"></span>
      <!-- 右侧：第一行标题 + 时间，第二行摘要 + 状态区（只有 full/sim 有第二行） -->
      <div class="min-w-0 flex-1">
          <div class="flex items-baseline justify-between gap-1.5">
            <div class="flex min-w-0 items-center gap-1.5">
              <input
                v-if="editing"
                :ref="setRenameInputRef"
                v-model="editingTitleDraft"
                type="text"
                class="input input-bordered input-sm h-8 min-h-0 w-full max-w-full text-sm font-medium"
                @click.stop
                @mousedown.stop
                @keydown.enter.prevent="commitTitleEdit"
                @keydown.esc.prevent="cancelTitleEdit"
                @blur="commitTitleEdit"
              />
              <div
                v-else
                class="min-w-0 truncate text-sm font-medium group-hover/item:text-base-content"
                :class="isActiveConversation ? 'text-base-content' : 'text-base-content/100'"
              >
                {{ displayTitle }}
              </div>
            </div>
            <div class="flex shrink-0 items-center gap-1 pr-1">
              <AppIcon name="pin"
                v-if="showPinIndicator"
                class="h-3.5 w-3.5 text-base-content/40"
                :aria-label="t('chat.pinnedConversations')"
              />
              <span v-else class="conversation-time-label text-xs text-base-content/60">
                {{ formatTime(item.updatedAt) }}
              </span>
            </div>
          </div>

          <div v-if="level === 'full' || level === 'sim'" class="mt-1 flex items-center justify-between gap-2 text-xs">
            <div class="flex min-w-0 items-center gap-1.5">
              <span
                v-if="busy"
                class="ecall-conv-dot shrink-0 rounded-full bg-base-content"
                aria-hidden="true"
              ></span>
              <span class="min-w-0 truncate" :class="isTypingHeadline ? 'ecall-conv-typing' : 'opacity-60'">
                {{ latestPreviewLine }}
              </span>
            </div>
            <!-- 第二行右端簇，两件事各说各的，谁也不吞谁：
                 待定问题数（info 色，讲「还有几个问题等你回答」）→ 未读红圆（只讲「有几条没看」）。
                 两者语义无关，所以不合并、不为了省位置改写未读的既有形态。 -->
            <div class="ecall-conv-tail flex shrink-0 items-center gap-3">
              <span v-if="pipelineStatus === 'error'" class="badge badge-error badge-xs">{{ t("common.failed") }}</span>
              <!-- 待定问题数：提醒，不是警报。info 色填充 + 问号图标，
                   形状与未读红圆明确不同，避免又一次「两个数字挨着被读成一个量词」。 -->
              <span
                v-if="pendingQuestionBadge"
                class="ecall-conv-pending inline-flex h-5 min-w-5 shrink-0 items-center justify-center gap-0.5 rounded-full bg-info px-1.5 text-xs font-semibold text-info-content"
                :title="pendingQuestionTitle"
                :aria-label="pendingQuestionTitle"
                role="img"
              >
                <AppIcon name="help-circle" class="h-3 w-3" aria-hidden="true" />
                <span class="leading-none">{{ pendingQuestionBadge }}</span>
              </span>
              <span
                v-if="unreadBadge"
                class="ecall-conv-unread inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-error px-1.5 text-xs font-medium text-error-content"
              >
                {{ unreadBadge }}
              </span>
            </div>
          </div>
        </div>
    </div>

    <FloatingConversationMenu
      v-if="isLocalConversation && !editing"
      ref="menuRef"
      :title="t('common.more')"
    >
      <template #default="{ close }">
        <li v-if="!item.isSystemNotificationConversation">
          <button
            type="button"
            :disabled="!canTogglePin"
            @click.stop="close(); togglePin()"
          >
            <AppIcon name="pin-off" v-if="item.isPinned" class="h-4 w-4" />
            <AppIcon name="pin" v-else class="h-4 w-4" />
            <span>{{ pinTitle }}</span>
          </button>
        </li>
        <li v-if="!item.isSystemNotificationConversation">
          <button
            type="button"
            :disabled="!canRename"
            @click.stop="close(); startTitleEdit()"
          >
            <AppIcon name="pencil-line" class="h-4 w-4" />
            <span>{{ t("common.rename") }}</span>
          </button>
        </li>
        <li v-if="showJumpToSection">
          <button
            type="button"
            @click.stop="close(); emit('revealSection')"
          >
            <AppIcon name="list-tree" class="h-4 w-4" />
            <span>{{ t("chat.jumpToConversationSection") }}</span>
          </button>
        </li>
        <li>
          <button
            type="button"
            :disabled="!canExport"
            @click.stop="close(); exportConversation()"
          >
            <AppIcon name="upload" class="h-4 w-4" />
            <span>{{ t("chat.exportConversation") }}</span>
          </button>
        </li>
        <li v-if="!item.isSystemNotificationConversation && !item.isDraft">
          <button
            type="button"
            :disabled="!canBranch"
            @click.stop="close(); emit('branchConversation', itemId)"
          >
            <AppIcon name="git-branch" class="h-4 w-4" />
            <span>{{ t("chat.messageItem.branchFromMessage") }}</span>
          </button>
        </li>
        <li v-if="!item.isSystemNotificationConversation">
          <button
            type="button"
            :disabled="!canArchive"
            @click.stop="close(); emit('archiveConversation', itemId)"
          >
            <AppIcon name="archive" class="h-4 w-4" />
            <span>{{ t('common.archive') }}</span>
          </button>
        </li>
        <li v-if="!item.isSystemNotificationConversation">
          <button
            type="button"
            :disabled="!canDelete"
            class="text-error"
            @click.stop="close(); emit('deleteConversation', itemId)"
          >
            <AppIcon name="trash" class="h-4 w-4" />
            <span>{{ t('common.delete') }}</span>
          </button>
        </li>
      </template>
    </FloatingConversationMenu>

    <!-- 悬停摘要窗：单行模式停顿 ~180ms 后在行右侧弹出，右侧放不下翻到左侧 -->
    <Teleport to="body">
      <div
        v-if="level === 'single' && peekVisible"
        class="ecall-conv-peek pointer-events-none fixed z-50 w-[260px] rounded-box border border-base-300 bg-base-100 px-3 py-2 text-base-content shadow-lg"
        :style="peekStyle"
      >
        <template v-if="peekLines.length > 0">
          <div
            v-for="(line, index) in peekLines"
            :key="index"
            class="line-clamp-3 whitespace-pre-wrap break-words text-caption leading-relaxed text-base-content/75"
            :class="index > 0 ? 'mt-1.5' : ''"
          >
            <strong v-if="line.speaker" class="font-medium text-base-content/55">{{ line.speaker }}：</strong>{{ line.text }}
          </div>
        </template>
        <div v-else class="text-caption leading-relaxed text-base-content/55">
          {{ t("chat.conversationNoPreview") }}
        </div>
      </div>
    </Teleport>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import FloatingConversationMenu from "./FloatingConversationMenu.vue";
import type { ChatConversationOverviewItem, ConversationPreviewMessage } from "../../../types/app";
import type { ConversationPipelineStatus } from "../../shell/composables/use-pipeline-status";
import { isDarkAppTheme, useAppTheme } from "../../shell/composables/use-app-theme";
import { stripPreviewMarkdown, stripToolcallMarkers } from "../../../utils/chat-message-semantics";
import { formatConversationListTime } from "../utils/conversation-time";
import { workspaceNameFromPath } from "../utils/conversation-sections";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";
import { SYSTEM_PERSONA_ID, USER_PERSONA_ID } from "../../shared/builtin-persona-ids";
import {
  conversationPendingQuestionBadge,
  conversationRuntimeBusy,
  conversationUnreadBadge,
  resolveConversationSignalLamp,
  type ConversationItemLevel,
} from "../utils/conversation-item-display";

export type { ConversationItemLevel } from "../utils/conversation-item-display";

const props = withDefaults(defineProps<{
  item: ChatConversationOverviewItem;
  level: ConversationItemLevel;
  activeConversationId: string;
  userAlias: string;
  userAvatarUrl: string;
  personaNameMap: Record<string, string>;
  personaAvatarUrlMap: Record<string, string>;
  pipelineStatusById: Record<string, ConversationPipelineStatus>;
  /** 该会话此刻是否在等工具审批（指示位点亮第五态） */
  pendingApproval?: boolean;
  /** recent 分组下显示来源徽章（仅 full 项） */
  showSourceBadge?: boolean;
  /** 最近区：右键菜单提供「跳转所在分组」 */
  showJumpToSection?: boolean;
  /** 精简模式：小卡左侧占位收窄 */
  compactIndicator?: boolean;
  /** 单行模式：是否在根节点（depth=0）显示头像（项目分组 true，智能体分组 false） */
  showAvatar?: boolean;
  /** 单行模式：头像是否可见（连续同智能体仅首条可见，其余保留占位对齐） */
  avatarVisible?: boolean;
  /** 单行模式：分支缩进深度（视觉缩进最多 3 级） */
  branchDepth?: number;
  /** 单行模式：当前条目是否有子分支（决定折叠按钮是否显示） */
  hasChildren?: boolean;
  /** 单行模式：当前条目的子分支是否已折叠 */
  branchCollapsed?: boolean;
  /** 综合分组：首行之下补一行摘要（首行形态与单行一致） */
  showSummaryRow?: boolean;
}>(), {
  showSourceBadge: false,
  showJumpToSection: false,
  compactIndicator: false,
  showAvatar: false,
  avatarVisible: true,
  branchDepth: 0,
  hasChildren: false,
  branchCollapsed: false,
  showSummaryRow: false,
});

const emit = defineEmits<{
  (e: "select", payload: { conversationId: string; kind?: "local_unarchived" | "remote_im_contact" | "acp_session"; remoteContactId?: string }): void;
  (e: "rename", payload: { conversationId: string; title: string }): void;
  (e: "togglePinConversation", conversationId: string): void;
  (e: "archiveConversation", conversationId: string): void;
  (e: "exportConversation", conversationId: string): void;
  (e: "branchConversation", conversationId: string): void;
  (e: "deleteConversation", conversationId: string): void;
  (e: "revealSection"): void;
  (e: "toggleBranchCollapse", conversationId: string): void;
}>();

const { t, locale } = useI18n();

// 打开态底色按主题取：浅色用 base-300、深色用 base-100
const { currentTheme } = useAppTheme();
const isDarkTheme = computed(() => isDarkAppTheme(currentTheme.value));

const itemId = computed(() => String(props.item.conversationId || "").trim());
const isLocalConversation = computed(() => props.item.kind !== "remote_im_contact");
const isActiveConversation = computed(() => itemId.value === String(props.activeConversationId || "").trim());
const isSystemNotification = computed(() => !!props.item.isSystemNotificationConversation);

/** 时间位置显示图钉：置顶会话可见，系统通知会话不显示（它不参与分组置顶语义） */
const showPinIndicator = computed(() => !!props.item.isPinned && !isSystemNotification.value);

// ==================== 展示 ====================

/** 前导列宽度：优先沿用所在分组折叠头透传的 CSS 变量，缺省时回到自身默认宽度 */
const leadColumnStyle = computed(() => {
  const fallback = props.compactIndicator ? "1rem" : "2.5rem";
  return { width: `max(var(--ecall-section-lead, ${fallback}), ${fallback})` };
});

/** 单行无头像模式直接吃分组头透传宽度（头像 2rem / 图标 1rem），不按 full 40px 兜底撑宽 */
const singleLeadColumnStyle = { width: "var(--ecall-section-lead, 1rem)" };

const displayTitle = computed(() =>
  resolveConversationDisplayTitle(props.item, {
    locale: locale.value,
    untitledLabel: t("chat.untitledConversation"),
    systemNotificationLabel: t("chat.systemPersona"),
  }),
);

const conversationItemTitle = computed(() =>
  props.item.workspaceLabel || t("chat.defaultWorkspace"),
);

function formatTime(value?: string): string {
  return formatConversationListTime(value, locale.value);
}

const normalizedPreviewMessages = computed<ConversationPreviewMessage[]>(() =>
  Array.isArray(props.item.previewMessages) ? props.item.previewMessages : [],
);

function previewText(preview: ConversationPreviewMessage): string {
  const text = stripPreviewMarkdown(stripToolcallMarkers(preview.textPreview || ""));
  if (text) return text;
  if (preview.hasPdf) return t("chat.previewPdf");
  if (preview.hasImage) return t("chat.previewImage");
  if (preview.hasAudio) return t("chat.previewAudio");
  if (preview.hasAttachment) return t("chat.previewAttachment");
  return t("chat.conversationNoPreview");
}

function hasVisiblePreview(preview: ConversationPreviewMessage): boolean {
  return !!stripToolcallMarkers(preview.textPreview || "")
    || !!preview.hasPdf
    || !!preview.hasImage
    || !!preview.hasAudio
    || !!preview.hasAttachment;
}

const pipelineStatus = computed(() =>
  props.pipelineStatusById?.[itemId.value] || "",
);

const busy = computed(() =>
  pipelineStatus.value === "busy" || conversationRuntimeBusy(props.item.runtimeState),
);

function runtimeStateText(runtimeState?: ChatConversationOverviewItem["runtimeState"]): string {
  if (runtimeState === "assistant_streaming") return t("chat.runtimeStreaming");
  if (runtimeState === "organizing_context") return t("chat.runtimeOrganizing");
  if (runtimeState === "archiving") return "归档中";
  if (runtimeState === "compacting") return "压缩中";
  return t("chat.runtimeIdle");
}

// 运行中：主行已经说明是哪件事（整理中/归档中/压缩中），右端不再重复一遍阶段。

const unreadBadge = computed(() =>
  conversationUnreadBadge(props.item, props.activeConversationId),
);

// 待定问题数：与未读同属「数量」层，含义却不同——它数的是等你回答的问题。
// 后端查询尚未接上时字段缺失 → 空串 → 整个元素不渲染，不给列表加一排恒为 0 的空壳。
const pendingQuestionBadge = computed(() => conversationPendingQuestionBadge(props.item));
const pendingQuestionTitle = computed(() =>
  t("chat.pendingQuestionsTooltip", { count: pendingQuestionBadge.value }),
);

// 运行中：主行按 runtimeState 说清是哪件事，压缩/归档不冒充「正在输入」。
// 真正流式才是「正在输入......」并带闪烁；整理上下文/归档/压缩各有自己的词。
const busyHeadline = computed(() => {
  const runtimeState = props.item.runtimeState;
  if (runtimeState === "organizing_context" || runtimeState === "archiving" || runtimeState === "compacting") {
    return runtimeStateText(runtimeState);
  }
  return t("chat.runtimeTyping");
});

const isTypingHeadline = computed(() => busy.value && busyHeadline.value === t("chat.runtimeTyping"));

/** 有真实摘要才把双行撑出来：没有可读内容的行保持单行 */
const hasPreviewLine = computed(
  () => busy.value || normalizedPreviewMessages.value.some(hasVisiblePreview),
);

const latestPreviewLine = computed(() => {
  if (busy.value) return busyHeadline.value;
  const previews = normalizedPreviewMessages.value;
  const latestPreview = [...previews].reverse().find(hasVisiblePreview);
  if (!latestPreview) return t("chat.conversationNoPreview");
  return previewText(latestPreview);
});

// ==================== 完整项：头像与状态指示 ====================

function speakerLabel(preview: ConversationPreviewMessage): string {
  if (preview.role === "tool") return t("archives.roleTool");
  const speakerId = String(preview.speakerAgentId || "").trim();
  if (!speakerId || speakerId === USER_PERSONA_ID) {
    return props.userAlias || t("archives.roleUser");
  }
  return props.personaNameMap?.[speakerId] || speakerId;
}

function systemPersonaLabel(): string {
  return props.personaNameMap?.[SYSTEM_PERSONA_ID] || t("chat.systemPersona");
}

function systemPersonaInitial(): string {
  return systemPersonaLabel().charAt(0).toUpperCase() || "P";
}

function systemPersonaAvatarUrl(): string {
  return props.personaAvatarUrlMap?.[SYSTEM_PERSONA_ID] || "";
}

function lastSpeakerInitial(): string {
  if (props.item.isSystemNotificationConversation) return systemPersonaInitial();
  const previews = normalizedPreviewMessages.value;
  if (previews.length === 0) return "?";
  return speakerLabel(previews[previews.length - 1]).charAt(0).toUpperCase();
}

function lastSpeakerLabel(): string {
  if (props.item.isSystemNotificationConversation) return systemPersonaLabel();
  const previews = normalizedPreviewMessages.value;
  if (previews.length === 0) return "";
  return speakerLabel(previews[previews.length - 1]);
}

function lastSpeakerAvatarUrl(): string {
  if (props.item.isSystemNotificationConversation) return systemPersonaAvatarUrl();
  const previews = normalizedPreviewMessages.value;
  if (previews.length === 0) return "";
  const speakerId = String(previews[previews.length - 1].speakerAgentId || "").trim();
  if (!speakerId || speakerId === USER_PERSONA_ID) {
    return props.userAvatarUrl || "";
  }
  return props.personaAvatarUrlMap?.[speakerId] || "";
}

function assistantLabel(): string {
  const agentId = String(props.item.agentId || "").trim();
  if (!agentId) return lastSpeakerLabel();
  return props.personaNameMap?.[agentId] || agentId;
}

function assistantAvatarUrl(): string {
  const agentId = String(props.item.agentId || "").trim();
  if (!agentId) return "";
  return props.personaAvatarUrlMap?.[agentId] || "";
}

const displaySpeakerLabel = computed(() => {
  if (!busy.value) return lastSpeakerLabel();
  return assistantLabel();
});

const displaySpeakerInitial = computed(() =>
  displaySpeakerLabel.value.charAt(0).toUpperCase() || "?",
);

const displaySpeakerAvatarUrl = computed(() => {
  if (!busy.value) return lastSpeakerAvatarUrl();
  return assistantAvatarUrl() || lastSpeakerAvatarUrl();
});

const isConversationVisuallyOccupied = computed(() => false);

// ==================== 远程视图：负责人头像 ====================

/** 远程会话的负责人＝这条会话归属的人格，与「最后发言者」不是一回事 */
const ownerLabel = computed(() => {
  const agentId = String(props.item.agentId || "").trim();
  if (!agentId) return t("chat.untitledConversation");
  return props.personaNameMap?.[agentId] || agentId;
});

const ownerInitial = computed(() => ownerLabel.value.charAt(0).toUpperCase() || "?");

const ownerAvatarUrl = computed(() => {
  const agentId = String(props.item.agentId || "").trim();
  if (!agentId) return "";
  return props.personaAvatarUrlMap?.[agentId] || "";
});

const sourceBadgeLabel = computed(() => {
  if (props.item.kind === "remote_im_contact") {
    return String(
      props.item.channelName
      || props.item.remoteContactDisplayName
      || t("chat.otherConversations"),
    ).trim();
  }
  const workspacePath = String(props.item.workspaceRootPath || "").trim();
  return String(
    props.item.workspaceLabel
    || workspaceNameFromPath(workspacePath)
    || t("chat.defaultWorkspace"),
  ).trim();
});

// ==================== 操作 ====================

const canRename = computed(() =>
  isLocalConversation.value
  && !isSystemNotification.value,
);

const canTogglePin = computed(() =>
  isLocalConversation.value && !isSystemNotification.value,
);

const canArchive = computed(() =>
  isLocalConversation.value && !isSystemNotification.value,
);

const canDelete = computed(() =>
  isLocalConversation.value && !isSystemNotification.value,
);

const canExport = computed(() => isLocalConversation.value);

const canBranch = computed(() =>
  isLocalConversation.value && !isSystemNotification.value && !props.item.isDraft && !!itemId.value,
);

const pinTitle = computed(() => {
  if (props.item.isSystemNotificationConversation) return t("chat.mainConversationPinned");
  return props.item.isPinned ? t("chat.unpinConversation") : t("chat.pinConversation");
});

function handleConversationCardClick() {
  if (isActiveConversation.value) return;
  emit("select", {
    conversationId: itemId.value,
    kind: props.item.kind,
    remoteContactId: String(props.item.remoteContactId || "").trim() || undefined,
  });
}

function togglePin() {
  if (!canTogglePin.value) return;
  emit("togglePinConversation", itemId.value);
}

function exportConversation() {
  if (!canExport.value) return;
  emit("exportConversation", itemId.value);
}

// ==================== 编辑标题 ====================

const editing = ref(false);
const editingTitleDraft = ref("");
const renameInputRef = ref<HTMLInputElement | null>(null);

function setRenameInputRef(element: Element | { $el?: Element | null } | null) {
  renameInputRef.value = element instanceof HTMLInputElement ? element : null;
}

async function startTitleEdit() {
  if (!canRename.value) return;
  editing.value = true;
  editingTitleDraft.value = String(props.item.title || "").trim();
  await nextTick();
  renameInputRef.value?.focus();
  renameInputRef.value?.select();
}

function resetTitleEdit() {
  editing.value = false;
  editingTitleDraft.value = "";
}

function cancelTitleEdit() {
  resetTitleEdit();
}

function commitTitleEdit() {
  if (!editing.value) return;
  const currentTitle = String(props.item.title || "").trim();
  const nextTitle = String(editingTitleDraft.value || "").trim();
  if (!itemId.value || nextTitle === currentTitle) {
    resetTitleEdit();
    return;
  }
  resetTitleEdit();
  emit("rename", {
    conversationId: itemId.value,
    title: nextTitle,
  });
}

// ==================== 右键 / 长按菜单 ====================

const menuRef = ref<InstanceType<typeof FloatingConversationMenu> | null>(null);
let longPressTimer: ReturnType<typeof setTimeout> | null = null;

function clearLongPressTimer() {
  if (longPressTimer !== null) {
    clearTimeout(longPressTimer);
    longPressTimer = null;
  }
}

function handleCardContextMenu(event: MouseEvent) {
  clearLongPressTimer();
  menuRef.value?.openMenu(event.clientX, event.clientY);
}

function handleMoreMenuClick(event: MouseEvent) {
  hideHoverPeek();
  clearLongPressTimer();
  const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect();
  const x = rect ? rect.left : event.clientX;
  const y = rect ? rect.bottom + 4 : event.clientY;
  menuRef.value?.openMenu(x, y);
}

function handleCardPointerDown(event: PointerEvent) {
  if (event.pointerType !== "touch") return;
  clearLongPressTimer();
  const clientX = event.clientX;
  const clientY = event.clientY;
  longPressTimer = setTimeout(() => {
    menuRef.value?.openMenu(clientX, clientY);
  }, 500);
}

function handleCardPointerUp() {
  clearLongPressTimer();
}

function handleCardPointerLeave() {
  clearLongPressTimer();
}

// ==================== 单行模式：缩进、四态信号灯与悬停摘要窗 ====================

const singleRowRef = ref<HTMLElement | null>(null);
// 单行左缘与项目既有会话行一致：px-2.5 = 10px；每级分支缩进 14px，封顶三级
const SINGLE_ROW_LEFT_BASE = 10;
const SINGLE_ROW_INDENT_STEP = 14;
const effectiveBranchDepth = computed(() => Math.max(0, Number(props.branchDepth || 0)));
const cappedVisualDepth = computed(() => Math.min(effectiveBranchDepth.value, 3));

const singleRowPaddingStyle = computed(() => {
  const depth = cappedVisualDepth.value;
  if (depth === 0) {
    return { paddingLeft: `${SINGLE_ROW_LEFT_BASE}px` };
  }
  // 分支行左缘一律从「该档根行的内容列左缘」起算，再按层级递进
  const lead = props.showAvatar ? "2.5rem" : "var(--ecall-section-lead, 1rem)";
  return {
    paddingLeft: `calc(${SINGLE_ROW_LEFT_BASE}px + ${lead} + 0.5rem + ${(depth - 1) * SINGLE_ROW_INDENT_STEP}px)`,
  };
});

/** 单双行：聚集首行（显示头像的那条）恒双行、头像恒 40px，其余行单行 16px；分支行不带摘要 */
const showSummaryLine = computed(
  () =>
    props.showSummaryRow
    && !editing.value
    && effectiveBranchDepth.value === 0
    && props.avatarVisible,
);

const signalLamp = computed(() =>
  resolveConversationSignalLamp(props.item, props.activeConversationId, pipelineStatus.value, props.pendingApproval),
);

const peekVisible = ref(false);
const peekPosition = ref<{ left: number; top: number }>({ left: 0, top: 0 });
let hoverPeekTimer: ReturnType<typeof setTimeout> | null = null;
let scrollListenerAttached = false;

const peekStyle = computed(() => ({
  left: `${peekPosition.value.left}px`,
  top: `${peekPosition.value.top}px`,
}));

const peekLines = computed(() => {
  const previews = normalizedPreviewMessages.value.slice(-3);
  return previews.map((msg) => ({
    speaker: speakerLabel(msg),
    text: previewText(msg),
  }));
});

function detachScrollHideListener() {
  if (typeof window === "undefined" || !scrollListenerAttached) return;
  window.removeEventListener("scroll", hideHoverPeek, true);
  scrollListenerAttached = false;
}

function attachScrollHideListener() {
  if (typeof window === "undefined" || scrollListenerAttached) return;
  window.addEventListener("scroll", hideHoverPeek, { capture: true, passive: true });
  scrollListenerAttached = true;
}

function hideHoverPeek() {
  if (hoverPeekTimer !== null) {
    clearTimeout(hoverPeekTimer);
    hoverPeekTimer = null;
  }
  if (peekVisible.value) {
    peekVisible.value = false;
  }
  detachScrollHideListener();
}

function scheduleHoverPeek() {
  if (props.level !== "single" || editing.value) return;
  // 摘要已在行内常显的行、以及没有可读内容可补的行，都不弹窗
  if (showSummaryLine.value || !hasPreviewLine.value) return;
  // 已经打开的那条，右侧主视图就是完整内容，再弹摘要毫无意义
  if (isActiveConversation.value) return;
  if (hoverPeekTimer !== null) {
    clearTimeout(hoverPeekTimer);
  }
  hoverPeekTimer = setTimeout(() => {
    hoverPeekTimer = null;
    const el = singleRowRef.value;
    if (!el || typeof window === "undefined") return;
    const rect = el.getBoundingClientRect();
    let left = rect.right + 10;
    if (left + 260 > window.innerWidth) {
      left = rect.left - 268;
    }
    // 最多三条、每条三行（line-clamp-3），最坏高度约 190px，留 200px 夹底避免溢出视口
    const top = Math.max(8, Math.min(rect.top - 4, window.innerHeight - 200));
    peekPosition.value = { left: Math.max(8, left), top };
    peekVisible.value = true;
    attachScrollHideListener();
  }, 180);
}

function handleSingleRowClick() {
  hideHoverPeek();
  handleConversationCardClick();
}

onBeforeUnmount(() => {
  clearLongPressTimer();
  hideHoverPeek();
});
</script>

<style scoped>
.conversation-time-label {
  /* 容器宽度过窄时由父容器 @container 规则隐藏 */
}

.ecall-indicator-slot {
  display: grid;
  grid-template-columns: max-content;
  align-items: center;
  justify-items: end;
}

.ecall-indicator-slot > * {
  grid-area: 1 / 1 / 2 / 2;
}

/* 悬停时这一格只留更多按钮。执行中的呼吸灯用 animation 逐帧写 opacity，
   动画优先级高于 group-hover/item:opacity-0，必须先在悬停态停掉动画才藏得住 */
.group\/item:hover .ecall-indicator-slot > .ecall-conv-dot,
.group\/item:hover .ecall-indicator-slot > .ecall-conv-lamp,
.group\/item:hover .ecall-indicator-slot > .conversation-time-label {
  animation: none;
  opacity: 0;
}

/* 运行中：摘要行文字扫光——仅用 ::after + transform 走 GPU 合成层，避免背景位移触发每帧主线程 Paint */
.ecall-conv-typing {
  position: relative;
  font-weight: 500;
  color: color-mix(in oklab, var(--color-base-content) 75%, transparent);
}

.ecall-conv-typing::after {
  content: "";
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: linear-gradient(
    90deg,
    transparent 0%,
    color-mix(in oklab, var(--color-base-100) 65%, transparent) 50%,
    transparent 100%
  );
  will-change: transform;
  animation: ecall-conv-typing 1.8s ease-in-out infinite;
}

@keyframes ecall-conv-typing {
  0% {
    transform: translateX(-100%);
  }
  100% {
    transform: translateX(100%);
  }
}

.ecall-conv-dot {
  width: 6px;
  height: 6px;
  animation: ecall-conv-dot 1.6s ease-in-out infinite;
}

.ecall-conv-lamp {
  width: 7px;
  height: 7px;
}

@media (prefers-reduced-motion: reduce) {
  .ecall-conv-dot {
    animation: none;
    opacity: 0.9;
  }
}

@keyframes ecall-conv-dot {
  0%,
  100% {
    opacity: 0.3;
    transform: scale(0.8);
  }
  50% {
    opacity: 1;
    transform: scale(1);
  }
}
</style>
