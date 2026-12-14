<template>
  <div
    class="overflow-visible select-none [--radius-field:0.5rem]"
    :class="headerRootClass"
    :style="viewMode === 'chat' ? chatHeaderGridStyle : undefined"
    data-tauri-drag-region
    @pointerdown="handleTitlebarPointerDown"
    @dblclick="handleTitlebarDoubleClick"
  >
    <div
      v-if="viewMode !== 'chat' && !overlay"
      class="absolute inset-0"
      aria-hidden="true"
      data-tauri-drag-region
    ></div>
    <div
      v-else
      class="absolute inset-0 z-10"
      aria-hidden="true"
      data-tauri-drag-region
    ></div>
    <div
      v-if="viewMode === 'chat'"
      class="relative z-30 flex h-full min-w-0 items-center gap-1 px-2"
      data-tauri-drag-region
    >
      <div v-if="leftHeaderInLayout" class="indicator" @mousedown.stop @dblclick.stop>
        <span
          v-if="conversationUnreadTotal > 0"
          class="indicator-item indicator-top indicator-start z-10 h-2.5 w-2.5 -translate-x-0.5 -translate-y-0.5 rounded-full bg-error"
          aria-hidden="true"
        ></span>
        <button
          class="btn btn-ghost btn-sm h-8 w-8 min-h-8 px-0"
          :title="t('chat.conversationList')"
          @click.stop="emit('toggle-side-conversation-list')"
        >
          <AppIcon name="panel-left-close" v-if="sideConversationListVisible" class="size-4" />
          <AppIcon name="panel-left" v-else class="size-4" />
        </button>
      </div>
    </div>

    <div
      v-if="viewMode === 'chat'"
      class="relative z-30 grid h-full min-w-0 grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-1 px-2"
      data-tauri-drag-region
    >
      <div class="relative z-40 flex min-w-0 items-center gap-1" @mousedown.stop @dblclick.stop>
        <div v-if="!leftHeaderInLayout" class="indicator">
          <span
            v-if="conversationUnreadTotal > 0"
            class="indicator-item indicator-top indicator-start z-10 h-2.5 w-2.5 -translate-x-0.5 -translate-y-0.5 rounded-full bg-error"
            aria-hidden="true"
          ></span>
          <button
            class="btn btn-ghost btn-sm h-8 w-8 min-h-8 px-0"
            :title="t('chat.conversationList')"
            @click.stop="emit('toggle-side-conversation-list')"
          >
            <AppIcon name="panel-left-close" v-if="sideConversationListVisible" class="size-4" />
            <AppIcon name="panel-left" v-else class="size-4" />
          </button>
        </div>
        <button
          class="btn btn-ghost btn-sm h-8 w-8 min-h-8 px-0"
          :title="t('chat.newConversation')"
          @click.stop="$emit('create-conversation')"
        >
          <AppIcon name="square-pen" class="size-4" />
        </button>
      </div>

      <div
        class="relative z-30 flex min-w-0 flex-1 self-stretch items-center justify-start gap-1 px-2"
        :title="combinedTitleTooltip"
        data-tauri-drag-region
      >
        <!-- 文字本身不接收指针：Tauri 只认「按下时命中的那个元素」带 data-tauri-drag-region，
             子元素挡住时容器就收不到 mousedown，标题文字便成拖动空洞。与运行日志窗口同一手法。 -->
        <span
          class="pointer-events-none truncate text-sm font-semibold text-base-content"
        >{{ combinedTitle }}</span>
      </div>

      <div class="relative z-40 flex min-w-0 items-center justify-end gap-1" @mousedown.stop @dblclick.stop>
      </div>
    </div>

    <div
      v-if="viewMode === 'chat'"
      ref="rightActionsRowRef"
      class="relative z-30 flex h-full min-w-0 flex-nowrap items-center justify-between gap-1 overflow-hidden pl-2 pr-0"
      data-tauri-drag-region
      @dblclick.stop
    >
      <!-- 右面板工具区：宽度与右面板同列（grid 第三列），右侧面板的导航按钮由 ChatView 传送进来。
           最左边是右面板左边界在标题栏里的延伸：
           热区满高、横向 8px，和面板里那条 splitter 用同一个缩放逻辑；
           视觉线只是热区里居中的一小段，pointer-events-none，上下自然断开。
           A 组：放不下时整组让位（v-show 保留 DOM，Teleport 的落点不能消失）。 -->
      <div v-show="!hideNavActions" ref="navActionsRef" class="flex min-w-0 items-center gap-1">
        <div
          class="-ml-3 flex h-full w-2 shrink-0 cursor-col-resize items-center justify-center"
          role="separator"
          aria-orientation="vertical"
          @pointerdown="handleRightPaneResizeStart"
          @mousedown.stop
          @dblclick.stop
        >
          <span class="pointer-events-none h-6 w-px bg-base-300" aria-hidden="true"></span>
        </div>
        <div
          id="chat-titlebar-right-tools"
          ref="navToolsRef"
          class="flex min-w-0 items-center gap-1 overflow-hidden"
          @mousedown.stop
          @dblclick.stop
        ></div>
      </div>
      <div class="ml-auto flex min-w-0 flex-nowrap items-center justify-end gap-1 overflow-hidden">
      <!-- 快捷入口的落点：桌面端的打开目标 / 文件夹管理器 / 队伍由 ChatView 传送进来，
           放在右面板开关左边，整条右侧栏保持向右对齐。
           B 组：空间不够时先让位，v-show 保留 DOM 供 Teleport 挂载。 -->
      <div
        v-show="!hideQuickActions"
        id="chat-titlebar-quick-actions"
        ref="quickActionsRef"
        class="flex min-w-0 items-center justify-end gap-1 overflow-hidden"
        @mousedown.stop
        @dblclick.stop
      ></div>
      <!-- C 组：右面板开关 / 设置 / 窗口三键，任何时候都不隐藏 -->
      <div ref="fixedActionsRef" class="flex h-full shrink-0 items-center gap-1">
      <button
        v-if="showUpdateToLatestButton"
        class="btn btn-success btn-sm h-7 min-h-7 gap-1.5 px-2 relative shadow-sm"
        :title="updateToLatestTitle || ''"
        @mousedown.stop
        @click.stop="$emit('update-to-latest')"
      >
        <span
          v-if="hasAvailableUpdate && !checkingUpdate"
          class="absolute right-1.5 top-1.5 h-2 w-2 rounded-full bg-error"
          aria-hidden="true"
        ></span>
        <span v-if="checkingUpdate" class="loading loading-spinner loading-xs"></span>
        <AppIcon name="download" v-else class="h-4 w-4" />
        <span>{{ updateToLatestLabel }}</span>
      </button>

      <button
        class="btn btn-ghost btn-sm h-8 w-8 min-h-8 px-0"
        :title="t('chat.rightSidebarToggle')"
        @mousedown.stop
        @click.stop="$emit('toggle-tool-review-panel')"
      >
        <AppIcon name="panel-right-close" v-if="toolReviewPanelOpenVisible" class="size-4" />
        <AppIcon name="panel-right" v-else class="size-4" />
      </button>

      <button
        v-if="!hideSettings"
        class="btn btn-ghost btn-sm h-8 w-8 min-h-8 px-0"
        :title="openSettingsTitle || t('common.settings')"
        @mousedown.stop
        @click.stop="$emit('open-settings')"
      >
        <AppIcon name="settings" class="size-4" />
      </button>

      <!--
        Windows 式窗口按钮：46×40、圆角 0、无左右内边距，三颗零间距贴住窗口右上角。
        标题栏内边距留在容器上（pl-2 pr-0）而不是给按钮，否则关闭按钮永远离窗口边 8px。
      -->
      <div v-if="showWindowControls" class="flex h-full shrink-0 items-center">
        <button
          class="btn btn-ghost btn-sm h-full min-h-10 w-[46px] shrink-0 rounded-none border-0 px-0 hover:bg-base-300"
          :title="t('window.minimize')"
          @mousedown.stop
          @click.stop="$emit('minimize-window')"
          :disabled="!windowReady"
        >
          <AppIcon name="minus" class="h-4 w-4" />
        </button>
        <button
          class="btn btn-ghost btn-sm h-full min-h-10 w-[46px] shrink-0 rounded-none border-0 px-0 hover:bg-base-300"
          :title="maximized ? t('window.restore') : t('window.maximize')"
          @mousedown.stop
          @click.stop="$emit('toggle-maximize-window')"
          :disabled="!windowReady"
        >
          <AppIcon name="square" class="h-4 w-4" />
        </button>
        <button
          class="btn btn-ghost btn-sm h-full min-h-10 w-[46px] shrink-0 rounded-none border-0 px-0 hover:bg-[#e81123] hover:text-white"
          :title="closeTitle || t('common.close')"
          @mousedown.stop
          @click.stop="$emit('close-window')"
          :disabled="!windowReady"
        >
          <AppIcon name="close" class="h-4 w-4" />
        </button>
      </div>
      </div>
      </div>
    </div>

    <div v-if="viewMode !== 'chat' && !overlay" class="relative z-10 min-w-0 justify-self-start flex items-center gap-1" @mousedown.stop @dblclick.stop>
      <button
        v-if="viewMode === 'config' && !simpleSetupMode && showUpdateToLatestButton"
        class="btn btn-success btn-sm h-7 min-h-7 gap-1.5 px-2 relative shadow-sm"
        :title="updateToLatestTitle || ''"
        @click.stop="$emit('update-to-latest')"
      >
        <span
          v-if="hasAvailableUpdate && !checkingUpdate"
          class="absolute right-1.5 top-1.5 h-2 w-2 rounded-full bg-error"
          aria-hidden="true"
        ></span>
        <span v-if="checkingUpdate" class="loading loading-spinner loading-xs"></span>
        <AppIcon name="download" v-else class="h-4 w-4" />
        <span>{{ updateToLatestLabel }}</span>
      </button>
    </div>

    <div
      v-if="viewMode !== 'chat' && !overlay"
      class="relative z-10 w-fit min-w-0 flex items-center justify-center justify-self-center"
      @mousedown.stop
      @dblclick.stop
      data-tauri-drag-region
    >
      <div class="pointer-events-none flex items-center px-2">
        <span class="font-semibold text-sm">{{ titleText }}</span>
      </div>
    </div>

    <div
      v-if="viewMode !== 'chat'"
      class="relative z-10 flex shrink-0 flex-nowrap justify-self-end gap-1 pl-2 pr-0"
      :class="overlay ? 'pointer-events-auto' : ''"
      @mousedown.stop
      @dblclick.stop
    >
      <button
        v-if="overlay && !simpleSetupMode && showUpdateToLatestButton"
        class="btn btn-success btn-sm h-7 min-h-7 gap-1.5 px-2 relative shadow-sm"
        :title="updateToLatestTitle || ''"
        @mousedown.stop
        @click.stop="$emit('update-to-latest')"
      >
        <span
          v-if="hasAvailableUpdate && !checkingUpdate"
          class="absolute right-1.5 top-1.5 h-2 w-2 rounded-full bg-error"
          aria-hidden="true"
        ></span>
        <span v-if="checkingUpdate" class="loading loading-spinner loading-xs"></span>
        <AppIcon name="download" v-else class="h-4 w-4" />
        <span>{{ updateToLatestLabel }}</span>
      </button>
      <!-- 与 chat 视图同一套 Windows 式窗口按钮：46×40、零圆角、零间距、贴住右上角 -->
      <div v-if="showWindowControls" class="flex h-full shrink-0 items-center">
        <button
          class="btn btn-ghost btn-sm h-full min-h-10 w-[46px] shrink-0 rounded-none border-0 px-0 hover:bg-base-300"
          :title="t('window.minimize')"
          @click.stop="$emit('minimize-window')"
          :disabled="!windowReady"
        >
          <AppIcon name="minus" class="h-4 w-4" />
        </button>
        <button
          class="btn btn-ghost btn-sm h-full min-h-10 w-[46px] shrink-0 rounded-none border-0 px-0 hover:bg-base-300"
          :title="maximized ? t('window.restore') : t('window.maximize')"
          @click.stop="$emit('toggle-maximize-window')"
          :disabled="!windowReady"
        >
          <AppIcon name="square" class="h-4 w-4" />
        </button>
        <button
          class="btn btn-ghost btn-sm h-full min-h-10 w-[46px] shrink-0 rounded-none border-0 px-0 hover:bg-[#e81123] hover:text-white"
          :title="closeTitle || t('common.close')"
          @click.stop="$emit('close-window')"
          :disabled="!windowReady"
        >
          <AppIcon name="close" class="h-4 w-4" />
        </button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { getTransportCapabilities } from "../../../services/tauri-api";
import AppIcon from "../../shared/components/AppIcon.vue";
import { usesMacWindowChrome } from "../../shared/host-platform";
import type { ChatConversationOverviewItem } from "../../../types/app";
import { resolveConversationDisplayTitle } from "../../chat/utils/conversation-title";
import { usePipelineStatus } from "../composables/use-pipeline-status";

const props = withDefaults(defineProps<{
  viewMode: "chat" | "archives" | "config";
  currentTheme: string;
  titleText: string;
  currentPersonaName: string;
  sideConversationListVisible: boolean;
  toolReviewPanelOpenVisible: boolean;
  chatSidePanelWidths: { leftWidth: number; rightWidth: number };
  activeConversationId: string;
  conversationItems: ChatConversationOverviewItem[];
  userAlias: string;
  userAvatarUrl: string;
  personaNameMap: Record<string, string>;
  personaAvatarUrlMap: Record<string, string>;
  maximized: boolean;
  windowReady: boolean;
  openSettingsTitle: string;
  /** 隐藏标题栏设置按钮（聊天窗口由侧边栏头像菜单承担入口） */
  hideSettings?: boolean;
  closeTitle?: string;
  simpleSetupMode?: boolean;
  showUpdateToLatestButton?: boolean;
  hasAvailableUpdate?: boolean;
  checkingUpdate?: boolean;
  updateToLatestLabel?: string;
  updateToLatestTitle?: string;
  windowControlsVisible?: boolean;
  pipelineStatusEnabled?: boolean;
  /**
   * 覆盖式标题栏：整条不占布局高度，只留右上角窗口按钮浮在内容之上，标题与左列都不渲染。
   * 用于设置窗口——侧栏与内容直接顶到窗口上沿，面包屑自己占住标题栏那一行。
   */
  overlay?: boolean;
}>(), {
  windowControlsVisible: true,
  pipelineStatusEnabled: true,
  overlay: false,
  simpleSetupMode: false,
  hideSettings: false,
});

const pipelineStatus = props.pipelineStatusEnabled
  ? usePipelineStatus({
    activeConversationId: computed(() => String(props.activeConversationId || "").trim()),
  })
  : null;

const emit = defineEmits<{
  (e: "open-settings"): void;
  (e: "open-archives"): void;
  (e: "toggle-side-conversation-list"): void;
  (e: "toggle-tool-review-panel"): void;
  /** 标题栏里那条右面板分界线开始拖动：交给面板自己的缩放逻辑处理 */
  (e: "start-pane-resize", side: "left" | "right", event: PointerEvent): void;
  (e: "minimize-window"): void;
  (e: "toggle-maximize-window"): void;
  (e: "switch-conversation", payload: { conversationId: string; kind?: "local_unarchived" | "remote_im_contact" | "acp_session"; remoteContactId?: string }): void;
  (e: "rename-conversation", payload: { conversationId: string; title: string }): void;
  (e: "toggle-pin-conversation", conversationId: string): void;
  (e: "archive-conversation", conversationId: string): void;
  (e: "delete-conversation", conversationId: string): void;
  (e: "create-conversation", payload?: { workspaceRootPath?: string }): void;
  (e: "trimConversation"): void;
  (e: "startDrag"): void;
  (e: "close-window"): void;
  (e: "update-to-latest"): void;
  (e: "update:simple-setup-mode", value: boolean): void;
}>();

const { t, locale } = useI18n();
const transportCapabilities = getTransportCapabilities();

/**
 * macOS 上用系统交通灯（关闭/最小化/全屏），标题栏左侧要留出它们的位置。
 * 不设这个分支的话，系统交通灯会压住标题栏最左边的按钮。
 */
const macWindowChrome = usesMacWindowChrome();
const TITLEBAR_CONTROLS_INSET_CLASS = "pl-[72px]";

/** 标题栏里的右面板分界线：热区在标题栏，缩放逻辑在面板里，事件原样转出去 */
function handleRightPaneResizeStart(event: PointerEvent) {
  emit("start-pane-resize", "right", event);
}

const localPathPickerAvailable = transportCapabilities.localPathPicker;

const headerRootClass = computed(() => {
  const leftInset = macWindowChrome ? TITLEBAR_CONTROLS_INSET_CLASS : "pl-2";
  if (props.viewMode === "chat") {
    return `shrink-0 relative z-40 grid h-10 min-h-10 items-center ${macWindowChrome ? TITLEBAR_CONTROLS_INSET_CLASS : ""}`;
  }
  if (props.overlay) {
    // 不占布局：绝对定位浮在内容之上，只有按钮组可交互，其余穿透给页面。
    // 注意不能同时留 relative/shrink-0：定位类互斥，留下的那个会把它重新塞回布局流。
    return `pointer-events-none absolute inset-x-0 top-0 z-50 flex h-10 min-h-10 items-center justify-end gap-1 ${leftInset} pr-0`;
  }
  return `shrink-0 relative z-40 grid h-10 min-h-10 grid-cols-[1fr_auto_1fr] items-center ${leftInset} pr-0`;
});

const showWindowControls = computed(() =>
  props.windowControlsVisible !== false && transportCapabilities.windowControls && !macWindowChrome,
);

// ========== responsive header pane layout ==========

const windowWidth = ref(typeof window === "undefined" ? 0 : window.innerWidth);

// Tauri 原生拖动（data-tauri-drag-region）为首选，JS 拖动仅 WEB 回退
const TITLEBAR_DRAG_START_DISTANCE = 8;

let pendingTitlebarDrag: { x: number; y: number } | null = null;
let lastToggleMaximizeAt = 0;

function clearPendingTitlebarDrag() {
  pendingTitlebarDrag = null;
}

function handleWindowMouseMove(event: MouseEvent) {
  if (transportCapabilities.windowControls) return;
  const start = pendingTitlebarDrag;
  if (!start) return;
  if ((event.buttons & 1) === 0) {
    clearPendingTitlebarDrag();
    return;
  }
  if (Math.hypot(event.clientX - start.x, event.clientY - start.y) < TITLEBAR_DRAG_START_DISTANCE) return;
  clearPendingTitlebarDrag();
  emit("startDrag");
}

function updateWindowWidth() {
  windowWidth.value = typeof window === "undefined" ? 0 : window.innerWidth;
}

function isInteractiveTitlebarTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return !!target.closest("button,input,textarea,select,a,label,summary,details,[role='button'],[contenteditable='true']");
}

function handleTitlebarDoubleClick(event: MouseEvent) {
  if (!props.windowReady || !showWindowControls.value) return;
  if (event.button !== 0) return;
  // 按钮容器已 @dblclick.stop，冒泡到这里说明点在拖动区
  if (isInteractiveTitlebarTarget(event.target)) return;
  // 避免单击按钮后极短时间内的双击误判
  if (Date.now() - lastToggleMaximizeAt < 300) return;
  lastToggleMaximizeAt = Date.now();
  event.preventDefault();
  event.stopPropagation();
  emit("toggle-maximize-window");
}

function handleTitlebarPointerDown(event: PointerEvent) {
  if (!props.windowReady || !showWindowControls.value) return;
  if (event.button !== 0) return;
  if (isInteractiveTitlebarTarget(event.target)) return;
  // Tauri 原生拖动区接管（windowControls 代理原生能力），无需 JS 起拖
  if (transportCapabilities.windowControls) return;
  if (event.detail >= 2) {
    clearPendingTitlebarDrag();
    event.preventDefault();
    event.stopPropagation();
    return;
  }
  pendingTitlebarDrag = { x: event.clientX, y: event.clientY };
}

// 兼容旧 @mousedown 绑定（若残留）
function handleTitlebarMouseDown(event: MouseEvent) {
  handleTitlebarPointerDown(event as unknown as PointerEvent);
}

function headerPaneWidth(side: "left" | "right"): number {
  const raw = side === "left"
    ? Number(props.chatSidePanelWidths?.leftWidth || 0)
    : Number(props.chatSidePanelWidths?.rightWidth || 0);
  const min = 260;
  return Math.max(min, Number.isFinite(raw) && raw > 0 ? Math.round(raw) : min);
}

function headerCanFit(leftW: number, rightW: number): boolean {
  return windowWidth.value <= 0 || leftW + 300 + rightW <= windowWidth.value;
}

const leftHeaderInLayout = computed(() => {
  if (props.viewMode !== "chat" || !props.sideConversationListVisible) return false;
  return headerCanFit(headerPaneWidth("left"), 0);
});

const rightHeaderInLayout = computed(() => {
  if (props.viewMode !== "chat" || !props.toolReviewPanelOpenVisible) return false;
  const rightW = headerPaneWidth("right");
  return leftHeaderInLayout.value
    ? headerCanFit(headerPaneWidth("left"), rightW)
    : headerCanFit(0, rightW);
});

const chatHeaderGridStyle = computed(() => {
  const leftColumn = leftHeaderInLayout.value
    ? `${headerPaneWidth("left")}px`
    : "0px";
  const rightColumn = rightHeaderInLayout.value
    ? `${headerPaneWidth("right")}px`
    : "max-content";
  return {
    gridTemplateColumns: `${leftColumn} minmax(0, 1fr) ${rightColumn}`,
  };
});


const currentConversationItem = computed(() => {
  const activeId = String(props.activeConversationId || "").trim();
  if (!activeId) return null;
  return props.conversationItems.find((i) => i.conversationId === activeId) || null;
});

const currentConversationTitle = computed(() => {
  const item = currentConversationItem.value;
  if (!item) return "";
  return resolveConversationDisplayTitle(item, {
    locale: locale.value,
    untitledLabel: t("chat.untitledConversation"),
    systemNotificationLabel: t("chat.systemPersona"),
  });
});

const conversationUnreadTotal = computed(() =>
  props.conversationItems.reduce((total, item) => total + Math.max(0, Number(item.unreadCount || 0)), 0),
);

const combinedTitle = computed(() => {
  const title = currentConversationTitle.value || props.currentPersonaName;
  return title;
});

const combinedTitleTooltip = computed(() => {
  return combinedTitle.value;
});

watch(
  () => props.activeConversationId,
  (conversationId) => pipelineStatus?.markConversationRead(conversationId),
  { immediate: true },
);
function isInteractiveHeaderTarget(target: HTMLElement): boolean {
  return Boolean(
    target.closest("button, input, textarea, select, option, a, label, summary, [role='button'], [contenteditable='true'], [data-no-drag]"),
  );
}

function handleOpenDraftConversationEvent(event: Event) {
  const detail = (event as CustomEvent<{ workspaceRootPath?: string }>).detail || {};
  emit("create-conversation", {
    workspaceRootPath: String(detail.workspaceRootPath || "").trim() || undefined,
  });
}

// ========== 标题栏右侧三组的让位规则 ==========

/** 标题栏这一行：宽度等于右面板那一列，也就是这一行真正可用的空间 */
const rightActionsRowRef = ref<HTMLElement | null>(null);
/** A 组：右面板导航（后退 / 主页 / 样式），它左边还挂着右面板分界线 */
const navActionsRef = ref<HTMLElement | null>(null);
/** A 组里真正装按钮的那层（带 overflow-hidden，能量到内容宽） */
const navToolsRef = ref<HTMLElement | null>(null);
/** B 组：快捷入口（文件夹 / 队伍 / 打开目标） */
const quickActionsRef = ref<HTMLElement | null>(null);
/** C 组：右面板开关 / 设置 / 窗口三键，任何情况下都不隐藏 */
const fixedActionsRef = ref<HTMLElement | null>(null);

const hideQuickActions = ref(false);
const hideNavActions = ref(false);

/** 组与组之间的间隔（gap-1） */
const TITLEBAR_ACTION_GAP = 4;
/** A 组最左边那条分界线热区的宽度 */
const NAV_SPLITTER_WIDTH = 8;
/** 收起与恢复之间留一点余量，避免贴着边界反复切换 */
const TITLEBAR_ACTION_SLACK = 8;
/** 被隐藏的组量不到宽度，缓存最后一次的自然宽 */
let navNaturalWidth = 0;
let quickNaturalWidth = 0;
let measureFrame = 0;
let titlebarActionObserver: ResizeObserver | null = null;

/**
 * 位置不够时整组收掉 B（快捷入口），还不够再收掉 A（右面板导航），C 永不让位。
 * B 一收就是整组消失，不逐个按钮隐藏；恢复要等空间多出 8px 才发生，免得贴着边界抖。
 */
function measureTitlebarActions() {
  const row = rightActionsRowRef.value;
  const fixed = fixedActionsRef.value;
  if (!row || !fixed) return;

  if (!hideNavActions.value && navToolsRef.value?.scrollWidth) {
    navNaturalWidth = navToolsRef.value.scrollWidth + NAV_SPLITTER_WIDTH;
  }
  if (!hideQuickActions.value && quickActionsRef.value?.scrollWidth) {
    quickNaturalWidth = quickActionsRef.value.scrollWidth;
  }

  const available = row.clientWidth - fixed.offsetWidth;
  const needBoth = navNaturalWidth + quickNaturalWidth + TITLEBAR_ACTION_GAP;

  if (hideQuickActions.value) {
    if (available > needBoth + TITLEBAR_ACTION_SLACK) hideQuickActions.value = false;
  } else if (available < needBoth) {
    hideQuickActions.value = true;
  }

  if (hideNavActions.value) {
    if (available > navNaturalWidth + TITLEBAR_ACTION_SLACK) hideNavActions.value = false;
  } else if (available < navNaturalWidth) {
    hideNavActions.value = true;
  }
}

function scheduleTitlebarActionMeasure() {
  if (measureFrame) return;
  measureFrame = window.requestAnimationFrame(() => {
    measureFrame = 0;
    measureTitlebarActions();
  });
}

/** 这一行是 v-if 出来的，挂载时机不定：每次重新绑定观察目标，替换掉上一次的 */
function bindTitlebarActionObserver() {
  titlebarActionObserver?.disconnect();
  titlebarActionObserver = null;
  const row = rightActionsRowRef.value;
  if (!row) return;
  titlebarActionObserver = new ResizeObserver(scheduleTitlebarActionMeasure);
  [row, fixedActionsRef.value, navActionsRef.value, navToolsRef.value, quickActionsRef.value]
    .forEach((target) => {
      if (target) titlebarActionObserver?.observe(target);
    });
  scheduleTitlebarActionMeasure();
}

watch(
  () => [props.viewMode, props.toolReviewPanelOpenVisible] as const,
  async () => {
    await nextTick();
    bindTitlebarActionObserver();
  },
);

onMounted(() => {
  window.addEventListener("mousemove", handleWindowMouseMove);
  window.addEventListener("mouseup", clearPendingTitlebarDrag);
  window.addEventListener("blur", clearPendingTitlebarDrag);
  // 侧栏分节 + 与 composer「新会话」按钮通过全局事件请求打开会话草稿
  window.addEventListener("easy-call:open-draft-conversation", handleOpenDraftConversationEvent);
  updateWindowWidth();
  window.addEventListener("resize", updateWindowWidth, { passive: true });
  scheduleTitlebarActionMeasure();
});

onBeforeUnmount(() => {
  window.removeEventListener("mousemove", handleWindowMouseMove);
  window.removeEventListener("mouseup", clearPendingTitlebarDrag);
  window.removeEventListener("blur", clearPendingTitlebarDrag);
  window.removeEventListener("easy-call:open-draft-conversation", handleOpenDraftConversationEvent);
  window.removeEventListener("resize", updateWindowWidth);
  titlebarActionObserver?.disconnect();
  titlebarActionObserver = null;
  if (measureFrame) window.cancelAnimationFrame(measureFrame);
  measureFrame = 0;
});
</script>

<style scoped>
</style>
