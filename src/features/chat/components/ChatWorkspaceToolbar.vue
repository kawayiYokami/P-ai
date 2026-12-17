<template>
  <!--
    条根为胶囊：不透明 base-100 底 + 1px 描边（与下方队列卡同一档观感，不用阴影/磨砂）。
    与队列卡的间距靠底部栈里的 8px 间距（mb-2）排定，见 ChatView 的底部栈与 ChatWorkspaceToolbar，
    两条边框隔 8px，不会贴成双线。
    单行不折行：放不下时先截工作区名与监控细节（见 SessionControlItems/SessionMonitorPill 的 min-w-0），
    菜单/队友/自动推送等圆钮 shrink-0 不缩，保证可点区域完整。
  -->
  <div
    v-bind="attrs"
    class="flex flex-nowrap items-center gap-0.5 rounded-full border border-base-300 bg-base-100 px-2 py-1 text-xs"
  >
    <Transition
      enter-active-class="transition duration-200 ease-out"
      enter-from-class="opacity-0 translate-y-1"
      leave-active-class="transition duration-200 ease-out"
      leave-to-class="opacity-0 translate-y-1"
    >
      <div
        v-if="!hideMenuButton"
        ref="menuDropdownRef"
        class="dropdown dropdown-start"
        :class="menuPlacement === 'top' ? 'dropdown-top' : 'dropdown-bottom'"
        @focusout="handleMenuFocusOut"
      >
        <button
          ref="menuButtonRef"
          type="button"
          tabindex="0"
          class="btn btn-ghost btn-sm btn-circle shrink-0"
          :title="t('chat.conversationMenu.title')"
          @mousedown="updateMenuPlacement"
        >
          <AppIcon name="grip" class="size-4" />
        </button>
        <ul
          tabindex="0"
          class="dropdown-content menu z-50 w-72 max-h-[calc(100vh-8rem)] overflow-y-auto rounded-box border border-base-300 bg-base-100 p-2 text-sm shadow-xl"
          :class="menuPlacement === 'top' ? 'mb-3' : 'mt-3'"
        >
          <li v-if="showTimerCreateMenuItem">
            <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openTimerCreate')">
              <AppIcon name="clock" class="h-4 w-4 shrink-0" />
              <span class="leading-5">{{ t("chat.newTimer") }}</span>
            </button>
          </li>
          <li v-if="showBrowserPreviewMenuItem">
            <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openBrowserPreview')">
              <AppIcon name="app-window" class="h-4 w-4 shrink-0" />
              <span class="leading-5">{{ t("chat.browserPreview.openPanel") }}</span>
            </button>
          </li>
          <li v-if="showShareMenuItem">
            <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openShareSelection')">
              <AppIcon name="share" class="h-4 w-4 shrink-0" />
              <span class="leading-5">{{ t("chat.conversationMenu.shareConversation") }}</span>
            </button>
          </li>
          <li v-if="showDelegateMenuItem">
            <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openDelegateSelection')">
              <AppIcon name="task-02" class="h-4 w-4 shrink-0" />
              <span class="leading-5">{{ t("chat.conversationMenu.groupDelegate") }}</span>
            </button>
          </li>
          <li v-if="hasBranchMenuItems">
            <details
              :open="activeSubmenu === 'branch'"
              @toggle="handleDetailsToggle($event, 'branch')"
            >
              <summary class="min-h-9 gap-3">
                <AppIcon name="split" class="h-4 w-4 shrink-0" />
                <span class="leading-5">{{ t("chat.conversationMenu.groupBranch") }}</span>
              </summary>
              <ul ref="branchSubmenuEl">
              <li v-if="showBranchMenuItem">
                <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openBranchFromCurrent')">
                  <span class="leading-5">{{ t("chat.conversationMenu.branchFromCurrent") }}</span>
                </button>
              </li>
              <li v-if="showBranchMenuItem">
                <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openBranchSelection')">
                  <span class="leading-5">{{ t("chat.conversationMenu.branchConversation") }}</span>
                </button>
              </li>
              <li v-if="sideChatEnabled">
                <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openSideChat')">
                  <span class="leading-5">{{ t("chat.conversationMenu.sideChatFollowUp") }}</span>
                </button>
              </li>
              </ul>
            </details>
          </li>
          <li v-if="hasInteractionMenuItems">
            <details
              :open="activeSubmenu === 'interaction'"
              @toggle="handleDetailsToggle($event, 'interaction')"
            >
              <summary class="min-h-9 gap-3">
                <AppIcon name="send" class="h-4 w-4 shrink-0" />
                <span class="leading-5">{{ t("chat.conversationMenu.groupInteraction") }}</span>
              </summary>
              <ul ref="interactionSubmenuEl">
              <li v-if="showAutoPushMenuItem">
                <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openAutoPush')">
                  <span class="leading-5">{{ t("chat.conversationMenu.autoPushToContact") }}</span>
                </button>
              </li>
              <li v-if="showForwardMenuItem">
                <button type="button" class="flex min-h-9 items-center justify-start gap-3 px-3 py-1.5 text-left" @click="emit('openForwardSelection')">
                  <span class="leading-5">{{ t("chat.conversationMenu.forwardToContact") }}</span>
                </button>
              </li>
            </ul>
            </details>
          </li>
          <li>
            <details
              :open="activeSubmenu === 'appearance'"
              @toggle="handleDetailsToggle($event, 'appearance')"
            >
              <summary class="min-h-9 gap-3">
                <AppIcon name="palette" class="h-4 w-4 shrink-0" />
                <span class="leading-5">{{ t("chat.conversationMenu.groupAppearance") }}</span>
              </summary>
              <ul ref="appearanceSubmenuEl">
              <li class="menu-title px-2 py-1 text-xs uppercase tracking-wide opacity-60">{{ t("appearance.chatBubble") }}</li>
              <li>
                <label class="flex cursor-pointer items-center justify-between gap-3 px-2 py-1.5">
                  <span class="text-sm">{{ t("appearance.chatBubbleBackground") }}</span>
                  <input
                    :checked="assistantBubbleBackgroundEnabled"
                    type="checkbox"
                    class="toggle toggle-sm"
                    @change="setAssistantBubbleBackgroundEnabled(($event.target as HTMLInputElement).checked)"
                  />
                </label>
              </li>
              <li>
                <label class="flex cursor-pointer items-center justify-between gap-3 px-2 py-1.5">
                  <span class="text-sm">{{ t("appearance.chatBubbleFullTime") }}</span>
                  <input
                    :checked="chatTimeDisplayMode === 'absolute'"
                    type="checkbox"
                    class="toggle toggle-sm"
                    @change="setChatTimeDisplayMode(($event.target as HTMLInputElement).checked ? 'absolute' : 'relative')"
                  />
                </label>
              </li>
              <li>
                <div class="flex flex-col items-stretch gap-1.5 px-2 py-1.5">
                  <span class="text-xs font-medium text-base-content/80">{{ t("appearance.chatBubbleFontSize") }}</span>
                  <PaiSegmentedControl
                    :model-value="uiSizeScale"
                    :options="uiSizeScaleOptions"
                    size="xs"
                    :full-width="true"
                    class="w-full"
                    @change="setUiSizeScale"
                  />
                </div>
              </li>
              <li>
                <div class="flex flex-col items-stretch gap-1.5 px-2 py-1.5">
                  <span class="text-xs font-medium text-base-content/80">{{ t("appearance.chatBubbleMarkdownLayout") }}</span>
                  <PaiSegmentedControl
                    :model-value="markdownLayout"
                    :options="markdownLayoutOptions"
                    size="xs"
                    :full-width="true"
                    class="w-full"
                    @change="setChatMarkdownLayout"
                  />
                </div>
              </li>
              <li class="menu-title px-2 py-1 text-xs uppercase tracking-wide opacity-60">{{ t("appearance.inputPanel") }}</li>
              <li>
                <label class="flex cursor-pointer items-center justify-between gap-3 px-2 py-1.5">
                  <span class="text-sm">{{ t("appearance.inputPanelIdeBridgeFileTags") }}</span>
                  <input
                    :checked="ideBridgeFileTagsEnabled"
                    type="checkbox"
                    class="toggle toggle-sm"
                    @change="setIdeBridgeFileTagsEnabled(($event.target as HTMLInputElement).checked)"
                  />
                </label>
              </li>
              <li class="menu-title px-2 py-1 text-xs uppercase tracking-wide opacity-60">{{ t("appearance.fileReader") }}</li>
              <li>
                <label class="flex cursor-pointer items-center justify-between gap-3 px-2 py-1.5">
                  <span class="text-sm">{{ t("appearance.fileReaderLineWrap") }}</span>
                  <input
                    :checked="fileReaderLineWrapEnabled"
                    type="checkbox"
                    class="toggle toggle-sm"
                    @change="setFileReaderLineWrapEnabled(($event.target as HTMLInputElement).checked)"
                  />
                </label>
              </li>
            </ul>
            </details>
          </li>
        </ul>
      </div>
    </Transition>
      <SessionControlItems
        :show-workspace-button="!hideWorkspaceButton"
        :workspace-button-label="workspaceButtonLabel"
        :workspace-button-name="workspaceButtonName"
        :workspace-button-disabled="workspaceButtonDisabled"
        :workspace-work-mode="workspaceWorkMode || 'directory'"
        :workspace-permission-kind="workspacePermissionKind"
        :auto-push-active="autoPushActive"
      >
        <template #workspace-panel>
          <slot name="workspace-panel" />
        </template>
      </SessionControlItems>

      <!-- 右侧组：监控与时间线放在同一个靠右容器里。两个 auto margin 会把剩余空白撕成两半，中间就空了 -->
      <div class="ml-auto flex min-w-0 items-center">
        <!--
          队友入口：点开就是队员列表（与首页磁贴同一套行样式），点一行直接在右栏打开他的会话。
          没有名册的会话（群聊、追问）不显示这颗按钮，与首页队伍块的显隐口径一致。
          浮层走 teleport：这条工具栏贴在聊天区底部、祖先有 overflow 裁剪，内联面板会被切掉。
        -->
        <PaiDropdown
          v-if="showTeamButton"
          v-model="teamPanelOpen"
          teleport
          placement="top"
          :match-trigger-width="false"
          root-class="w-auto min-w-0 shrink-0 order-1"
          panel-class="w-64 max-w-[calc(100vw-1rem)] [--radius-box:0.75rem] [--radius-field:0.5rem]"
        >
          <template #trigger="{ toggle }">
            <HoverTip :text="t('chat.teamMember.listHint')">
              <button
                type="button"
                class="btn btn-ghost btn-sm btn-circle shrink-0"
                data-team-entry-trigger
                data-onboarding-anchor="team-entry"
                :aria-label="t('chat.teamMember.listHint')"
                @click="toggle"
              >
                <AppIcon name="users" class="size-4" />
              </button>
            </HoverTip>
          </template>
          <template #default="{ close }">
            <!-- 滚动跟着面板可用高度走：scroller 自带 max-h（16rem 与可用高度取小），
                 内容再长也只在列表区内滚，不会被面板的 overflow-hidden 裁掉最后一行。
                 列表用 daisyUI 的 menu：行高、悬停底色、圆角都由组件给，不再手写一套再覆盖回去。 -->
            <OverlayScrollArea
              v-if="teamMemberList.length"
              scroller-class="max-h-[min(16rem,var(--pai-dropdown-available-height,20rem))]"
            >
              <ul class="menu menu-md w-full p-1">
                <li v-for="member in teamMemberList" :key="member.conversationId">
                  <button
                    type="button"
                    :data-team-member-row="memberLabel(member)"
                    :title="memberLabel(member)"
                    @click="handleSelectTeamMember(close, member.conversationId)"
                  >
                    <span class="flex size-4 shrink-0 items-center justify-center">
                      <img
                        v-if="teamAvatarUrl(member)"
                        :src="teamAvatarUrl(member)"
                        :alt="memberLabel(member)"
                        class="size-4 rounded-full object-cover"
                      />
                      <span
                        v-else-if="memberInitials(member)"
                        class="flex size-4 items-center justify-center rounded-full bg-primary/80 text-micro text-primary-content"
                      >{{ memberInitials(member) }}</span>
                      <span
                        v-else
                        class="flex size-4 items-center justify-center rounded-full bg-base-200 text-base-content/50"
                      >
                        <AppIcon name="user-round" class="h-3 w-3" aria-hidden="true" />
                      </span>
                    </span>
                    <span class="min-w-0 truncate">{{ memberLabel(member) }}</span>
                    <span
                      v-if="teamActiveIssue(member)"
                      class="max-w-[6rem] min-w-0 truncate text-xs text-base-content/60"
                      :title="workingOnLabel(member)"
                    >{{ workingOnLabel(member) }}</span>
                    <span
                      v-else
                      class="badge badge-sm"
                      :class="memberStateChip(member)"
                    >{{ memberStateLabel(member) }}</span>
                    <AppLoading
                      v-if="memberBusy(member)"
                      size="xs"
                      class="shrink-0 text-base-content/60"
                      :label="t('chat.teamMember.busy')"
                    />
                  </button>
                </li>
              </ul>
            </OverlayScrollArea>
            <div v-else class="px-2.5 py-3 text-center text-xs text-base-content/50">
              {{ t("chat.teamMember.empty") }}
            </div>
          </template>
        </PaiDropdown>
        <SessionMonitorPill
          :delegates="delegateStatuses || []"
          :running-timer-count="runningTimerCount"
          :running-shell-count="runningShellCount"
          @open-run-summary="emit('openRunSummary')"
        />
        <!-- 时间线按钮的占位：真正的按钮常驻在上排竖列里（两排共用一个，切换时不重建），
             这里只占住它在条内的位置——一是让右侧组不因按钮移走而移位，二是给上排按钮留对齐锚点 -->
        <span
          v-if="showTimelineSlot"
          data-toolbar-timeline-slot
          class="order-2 h-8 w-8 shrink-0"
          aria-hidden="true"
        ></span>
      </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useAttrs, type Ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import PaiDropdown from "../../shared/components/PaiDropdown.vue";
import HoverTip from "../../shared/components/HoverTip.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import type { ChatMentionEntry, ChatMentionTarget, ConversationDelegateStatusSummary, ShellWorkMode } from "../../../types/app";
import { useChatComposerAppearance } from "../../shell/composables/use-chat-composer-appearance";
import { useChatMessageAppearance, type ChatMarkdownLayout } from "../../shell/composables/use-chat-message-appearance";
import {
  UI_SIZE_PRESET_COMPACT,
  UI_SIZE_PRESET_DEFAULT,
  UI_SIZE_PRESET_LARGE,
  UI_SIZE_PRESET_XLARGE,
  useUiSizeAppearance,
  type UiSizeScale,
} from "../../shell/composables/use-ui-size-appearance";
import { useFileReaderAppearance } from "../../shell/composables/use-file-reader-appearance";
import AppLoading from "../../shared/components/AppLoading.vue";
import SessionControlItems from "./SessionControlItems.vue";
import SessionMonitorPill from "./SessionMonitorPill.vue";
import { conversationRuntimeBusy } from "../utils/conversation-item-display";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";
import { teamMemberWorkRank, type TeamMemberActiveIssue, type TeamMemberTileItem } from "./team-member-tile";
import PaiSegmentedControl from "../../shared/components/PaiSegmentedControl.vue";

defineOptions({
  inheritAttrs: false,
});

// 与思维链预览条同一套磨砂外观；圆钮用这个底座
const props = withDefaults(defineProps<{
  chatting: boolean;
  frozen: boolean;
  conversationBusy?: boolean;
  workspaceButtonLabel: string;
  workspaceButtonName: string;
  workspaceButtonDisabled?: boolean;
  workspacePermissionKind?: "approval" | "read_only" | "full_access" | "autonomous";
  autoPushActive?: boolean;
  workspaceWorkMode?: ShellWorkMode;
  hideMenuButton?: boolean;
  hideWorkspaceButton?: boolean;
  showTimerCreateMenuItem?: boolean;
  showDelegateMenuItem?: boolean;
  showBranchMenuItem?: boolean;
  showForwardMenuItem?: boolean;
  showAutoPushMenuItem?: boolean;
  showShareMenuItem?: boolean;
  showBrowserPreviewMenuItem?: boolean;
  showOpenInBrowserButton?: boolean;
  openInBrowserDisabled?: boolean;
  sideChatEnabled?: boolean;
  delegateStatuses?: ConversationDelegateStatusSummary[];
  runningTimerCount?: number;
  runningShellCount?: number;
  mentionEntries?: ChatMentionEntry[];
  selectedMentions?: ChatMentionTarget[];
  showTimelineSlot?: boolean;
  /** 当前会话能不能拥有名册：不能（群聊 / 追问）时不显示队友入口 */
  showTeamButton?: boolean;
  /** 队友入口的列表数据：与首页队员磁贴同一份 */
  teamMembers?: TeamMemberTileItem[];
  /** 队员头像来源：按 agentId 查 */
  teamMemberAvatarUrlMap?: Record<string, string>;
}>(), {
  showTimerCreateMenuItem: true,
  showDelegateMenuItem: true,
  showBranchMenuItem: true,
  showForwardMenuItem: true,
  showAutoPushMenuItem: true,
  showShareMenuItem: true,
  showBrowserPreviewMenuItem: true,
  showOpenInBrowserButton: false,
  showTeamButton: false,
  teamMembers: () => [],
  teamMemberAvatarUrlMap: () => ({}),
});

const emit = defineEmits<{
  (e: "openBranchSelection"): void;
  (e: "openTimerCreate"): void;
  (e: "openDelegateSelection"): void;
  (e: "openRunSummary"): void;
  (e: "openForwardSelection"): void;
  (e: "openAutoPush"): void;
  (e: "openShareSelection"): void;
  (e: "openBrowserPreview"): void;
  (e: "openConversationInBrowser"): void;
  (e: "openBranchFromCurrent"): void;
  (e: "openSideChat"): void;
  (e: "addMention", value: ChatMentionTarget): void;
  (e: "removeMention", value: { agentId: string }): void;
  (e: "selectTeamMember", conversationId: string): void;
}>();

const attrs = useAttrs();
const { t, locale: tLocale } = useI18n();
const { ideBridgeFileTagsEnabled, setIdeBridgeFileTagsEnabled } = useChatComposerAppearance();
const {
  assistantBubbleBackgroundEnabled,
  chatTimeDisplayMode,
  markdownLayout,
  setAssistantBubbleBackgroundEnabled,
  setChatTimeDisplayMode,
  setChatMarkdownLayout,
} = useChatMessageAppearance();
/** 「字体大小」就是全局字体大小设置的第二个入口，改这里等于改设置页那一项。 */
const { uiSizeScale, setUiSizeScale } = useUiSizeAppearance();
const uiSizeScaleOptions = computed<Array<{ value: UiSizeScale; label: string }>>(() => [
  { value: UI_SIZE_PRESET_COMPACT, label: t("appearance.uiSizeCompact") },
  { value: UI_SIZE_PRESET_DEFAULT, label: t("appearance.uiSizeDefault") },
  { value: UI_SIZE_PRESET_LARGE, label: t("appearance.uiSizeLarge") },
  { value: UI_SIZE_PRESET_XLARGE, label: t("appearance.uiSizeXLarge") },
]);
const markdownLayoutOptions = computed<Array<{ value: ChatMarkdownLayout; label: string }>>(() => [
  { value: "compact", label: t("appearance.markdownLayoutCompact") },
  { value: "comfortable", label: t("appearance.markdownLayoutComfortable") },
  { value: "relaxed", label: t("appearance.markdownLayoutRelaxed") },
]);
const {
  fileReaderLineWrapEnabled,
  setFileReaderLineWrapEnabled,
} = useFileReaderAppearance();
const showTimerCreateMenuItem = computed(() => props.showTimerCreateMenuItem);
const showDelegateMenuItem = computed(() => props.showDelegateMenuItem);
const showBranchMenuItem = computed(() => props.showBranchMenuItem);
const showForwardMenuItem = computed(() => props.showForwardMenuItem);
const showAutoPushMenuItem = computed(() => props.showAutoPushMenuItem);
const showShareMenuItem = computed(() => props.showShareMenuItem);

/* ==================== 队友入口 ==================== */
const teamPanelOpen = ref(false);

/**
 * 队友列表：与首页队伍块同一套排序（调度中/有议题的排前面，同档保持招募顺序）。
 * 没有会话 id 的条目直接丢掉，那一行点开也没有目标。
 */
const teamMemberList = computed(() => {
  const indexed = (Array.isArray(props.teamMembers) ? props.teamMembers : [])
    .filter((member) => String(member?.conversationId || "").trim())
    .map((member, index) => ({ member, index }));
  indexed.sort((a, b) =>
    teamMemberWorkRank(a.member) - teamMemberWorkRank(b.member)
    || a.index - b.index,
  );
  return indexed.map((entry) => entry.member);
});

/** 点某一队员：先收起面板再抛事件，打开哪个面板由上层决定 */
function handleSelectTeamMember(close: () => void, conversationId: string) {
  const id = String(conversationId || "").trim();
  if (!id) return;
  close();
  emit("selectTeamMember", id);
}

/**
 * 队员行数据映射：名字优先名册显示名（teamName，带 `#N`），退回人格名，
 * 再退回会话标题降级链。与首页磁贴同一口径，行本身交给 daisyUI menu。
 */
function memberLabel(member: TeamMemberTileItem): string {
  const rosterName = String(member.teamName || "").trim();
  if (rosterName) return rosterName;
  const personaName = String(member.agentName || "").trim();
  if (personaName) return personaName;
  return resolveConversationDisplayTitle(
    {
      conversationId: member.conversationId,
      title: member.title,
      summaryTitle: member.summaryTitle,
      updatedAt: member.updatedAt,
      lastMessageAt: member.lastMessageAt,
      teamName: member.teamName,
      agentName: member.agentName,
    },
    { locale: tLocale.value, untitledLabel: t("chat.untitledConversation") },
  );
}

function teamAvatarUrl(member: TeamMemberTileItem): string {
  const agentId = String(member.agentId || "").trim();
  if (!agentId) return "";
  return String(props.teamMemberAvatarUrlMap?.[agentId] || "").trim();
}

/** 头像首字兜底取人名（agentName 优先），与招募区 initials 同规则 */
function memberInitials(member: TeamMemberTileItem): string {
  const name = String(member.agentName || member.teamName || "").trim();
  if (!name) return "";
  const firstTwo = name.slice(0, 2);
  if (/^[A-Za-z]{2}/.test(firstTwo)) {
    return firstTwo.toUpperCase();
  }
  return name.charAt(0).toUpperCase();
}

function memberBusy(member: TeamMemberTileItem): boolean {
  return conversationRuntimeBusy(member.runtimeState as Parameters<typeof conversationRuntimeBusy>[0]);
}

const MEMBER_STATE_CHIP: Record<string, string> = {
  busy: "badge-primary",
  idle: "badge-ghost",
  error: "badge-error",
};

/** 他手上在办的那条议题；没有时退回运行时状态徽章 */
function teamActiveIssue(member: TeamMemberTileItem): TeamMemberActiveIssue | null {
  const issue = member.activeIssue;
  if (!issue || !String(issue.status || "").trim()) return null;
  return issue;
}

function workingOnLabel(member: TeamMemberTileItem): string {
  const issue = teamActiveIssue(member);
  if (!issue) return "";
  const target = String(issue.title || "").trim() ? `#${issue.number} ${issue.title}` : `#${issue.number}`;
  return t("chat.teamMember.workingOn", { issue: target });
}

/** 运行时三态：后端 busy/idle/error，缺失按空闲兜底，不停在空徽章上 */
function memberState(member: TeamMemberTileItem): "busy" | "idle" | "error" {
  const raw = String(member.memberState || "").trim();
  return raw === "busy" || raw === "error" ? raw : "idle";
}

function memberStateChip(member: TeamMemberTileItem): string {
  return MEMBER_STATE_CHIP[memberState(member)];
}

function memberStateLabel(member: TeamMemberTileItem): string {
  return t(`chat.teamMember.state.${memberState(member)}`);
}

type SubmenuKey = "branch" | "interaction" | "appearance";
const activeSubmenu = ref<SubmenuKey | null>(null);
/** details 原生展开/收起与 activeSubmenu 双向同步，保证同时只展开一组 */
function handleDetailsToggle(event: ToggleEvent, key: SubmenuKey) {
  const details = event.target as HTMLDetailsElement | null;
  if (details?.open) {
    activeSubmenu.value = key;
  } else if (activeSubmenu.value === key) {
    activeSubmenu.value = null;
  }
}
const branchSubmenuEl = ref<HTMLElement | null>(null);
const interactionSubmenuEl = ref<HTMLElement | null>(null);
const appearanceSubmenuEl = ref<HTMLElement | null>(null);
const submenuEls: Record<SubmenuKey, Ref<HTMLElement | null>> = {
  branch: branchSubmenuEl,
  interaction: interactionSubmenuEl,
  appearance: appearanceSubmenuEl,
};

const menuDropdownRef = ref<HTMLElement | null>(null);

/** 目标是否在整套菜单树内（一级菜单容器 + 各二级菜单容器） */
function isInsideMenuTree(target: Node | null): boolean {
  if (!target) return false;
  if (menuDropdownRef.value?.contains(target)) return true;
  for (const key of Object.keys(submenuEls) as SubmenuKey[]) {
    const el = submenuEls[key].value;
    if (el?.contains(target)) return true;
  }
  return false;
}

/** 焦点离开菜单树（含一级菜单整体被关闭）时清理二级菜单，避免残留 */
function handleMenuFocusOut(event: FocusEvent) {
  const nextTarget = event.relatedTarget;
  if (nextTarget instanceof Node && isInsideMenuTree(nextTarget)) return;
  activeSubmenu.value = null;
}

/** 点击菜单树外部时清理二级菜单（主菜单被 daisyui 关闭的兜底） */
function handleGlobalPointerDown(event: PointerEvent) {
  if (!(event.target instanceof Node)) return;
  if (!isInsideMenuTree(event.target)) {
    activeSubmenu.value = null;
  }
}

/* 二级菜单：原生 details 可折叠多级菜单。
   子项在文档流内展开，随主菜单一起滚动，不存在飞出视口问题。
   仅点按 summary 展开，无 hover 预展开。 */

const hasBranchMenuItems = computed(
  () => props.showBranchMenuItem || !!props.sideChatEnabled,
);
const hasInteractionMenuItems = computed(
  () => props.showAutoPushMenuItem || props.showForwardMenuItem,
);
// ========== 操作条右侧的时间线按钮直接打开时间线概览，与上排时间线圆钮并存 ==========

const menuButtonRef = ref<HTMLButtonElement | null>(null);
const menuPlacement = ref<"top" | "bottom">("top");

function updateMenuPlacement() {
  const rect = menuButtonRef.value?.getBoundingClientRect();
  if (!rect) return;
  menuPlacement.value = rect.top >= window.innerHeight / 2 ? "top" : "bottom";
}

onMounted(() => {
  updateMenuPlacement();
  window.addEventListener("resize", updateMenuPlacement);
  window.addEventListener("pointerdown", handleGlobalPointerDown, true);
});

onBeforeUnmount(() => {
  window.removeEventListener("resize", updateMenuPlacement);
  window.removeEventListener("pointerdown", handleGlobalPointerDown, true);
});
</script>

