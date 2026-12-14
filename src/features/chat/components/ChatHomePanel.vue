<template>
  <div
    class="ecall-home-wall relative flex h-full min-h-0 w-full flex-col overflow-hidden bg-base-200"
    :data-tile-style="homeTileStyle"
  >
    <OverlayScrollArea class="relative min-h-0 flex-1" scroller-class="ecall-chat-scroll-container min-h-0 h-full">
      <HomeTileFlow v-if="hasAnyCard">
        <HomeKanbanCard
          v-if="kanbanVisible"
          :issues="kanbanIssues"
          :leader-name="leaderName"
          :leader-avatar-url="leaderAvatarUrl"
          :persona-name-map="personaNameMap"
          :persona-avatar-url-map="personaAvatarUrlMap || teamMemberAvatarUrlMap"
          :team-members="teamMembers"
          :approving-number="kanbanApprovingNumber"
          :col-span="kanbanTileSpan.colSpan"
          :row-span="kanbanTileSpan.rowSpan"
          @open="emit('openKanban')"
          @approve="(number) => emit('approveKanban', number)"
          @open-plan="(path) => emit('openFile', path)"
          @reference="(issue) => emit('referenceKanbanIssue', issue)"
        />
        <HomeWorkspaceCard
          v-if="workspaceRootPath"
          :workspace-root-path="workspaceRootPath"
          :worktree-path="worktreePath"
          :worktree-branch="worktreeBranch"
          :work-mode="workMode"
          :repo-root="gitRepoRoot || workspaceRootPath"
          :branch="branch"
          :change-count="changeCount"
          :commits="recentCommits"
          :loading="envLoading"
          :col-span="2"
          :row-span="1"
          @open="(path) => emit('openWorkspace', path)"
          @open-changes="emit('openGitChanges')"
          @open-commits="emit('openGitCommits')"
          @branch-switched="emit('branchSwitched', gitRepoRoot || workspaceRootPath)"
          @error="(message) => emit('gitError', message)"
        />
        <HomePlanCard
          v-if="latestPlan"
          :plan="latestPlan"
          :conversation-id="conversationId"
          :col-span="2"
          :row-span="1"
          @open="(path) => emit('openFile', path)"
        />
        <HomeSideChatCreateCard
          v-if="sideChatEnabled"
          @open="emit('openSideChatPanel')"
        />
        <!-- 浏览器磁贴：浏览器跑起来之后才出现，没地址就没有这一格 -->
        <HomeBrowserCard
          v-if="browserTileVisible"
          :url="browserTileUrl"
          :title="browserTileTitle"
          :thumbnail="browserTileThumbnail"
          @open="emit('openBrowser')"
        />
        <CardShell
          v-if="secretaryTile"
          layout="tile"
          :col-span="1"
          :row-span="1"
          tone="info"
          icon="scroll-text"
          :label="secretaryTile.label"
          :unread-count="secretaryTile.unreadCount || 0"
          :busy="Boolean(secretaryTile.busy)"
          interactive
          @select="emit('openSecretaryTile')"
        />
        <!-- 队员状态表：整块收在 HomeTeamMemberBlock 里，占几行几列由这里算好下发
             （demo 页渲染同一个组件，不再各抄一份样式）。点某一格打开该队员会话，走队员面板 -->
        <HomeTeamMemberBlock
          v-if="teamVisible"
          :members="teamMembers"
          :avatar-url-map="teamMemberAvatarUrlMap"
          :col-span="TEAM_TILE_COL_SPAN"
          :row-span="TEAM_TILE_ROW_SPAN"
          @select-member="emit('openTeamMember', $event)"
          @open-team-management="emit('openTeamManagement')"
        />
        <HomeToolCard
          v-if="activeToolBatches.length"
          :batches="activeToolBatches"
          :col-span="2"
          :row-span="1"
          @open="emit('openMonitorTab', 'tools')"
        />
        <HomeShellCard
          v-for="shell in runningShells"
          :key="`shell-${shell.id}`"
          :description="shell.description"
          :command="shell.command"
          :started-at="shell.startedAt"
          :urls="shell.urls"
          :now-ms="nowMs"
          interruptible
          :starter-avatar-url="starterAvatarUrl(shell.agentId)"
          :starter-name="starterName(shell.agentId)"
          @interrupt="emit('interruptShell', shell.id)"
          @open-failed="handleShellOpenFailed"
        />
        <HomeDelegateCard
          v-for="delegate in runningDelegates"
          :key="`delegate-${delegate.delegateId}`"
          :title="delegate.title || delegate.delegateId"
          :elapsed-ms="delegate.elapsedMs"
          :request-count="delegate.requestCount"
          :tool-call-count="delegate.toolCallCount"
          :token-count="delegate.tokenCount"
          :last-tool-name="delegate.lastToolName"
          :col-span="2"
          :row-span="1"
          pulsing
          :starter-avatar-url="starterAvatarUrl(delegate.sourceAgentId)"
          :starter-name="starterName(delegate.sourceAgentId)"
          @open="emit('openMonitorTab', 'delegate')"
        />
        <HomeDelegateCard
          v-if="latestFinishedDelegate"
          :key="`finished-delegate-${latestFinishedDelegate.delegateId}`"
          :title="latestFinishedDelegate.title || latestFinishedDelegate.delegateId"
          :meta-label="finishedDelegateMeta"
          :col-span="2"
          :row-span="1"
          :elapsed-ms="latestFinishedDelegate.elapsedMs"
          :tool-call-count="latestFinishedDelegate.toolCallCount"
          :token-count="latestFinishedDelegate.tokenCount"
          :starter-avatar-url="starterAvatarUrl(latestFinishedDelegate.sourceAgentId)"
          :starter-name="starterName(latestFinishedDelegate.sourceAgentId)"
          @open="emit('openMonitorTab', 'delegate')"
        />
        <HomeTimerCard
          v-for="timer in runningTimers"
          :key="`timer-${timer.id}`"
          :timer="timer"
          :now-ms="nowMs"
          @open="emit('openMonitorTab', 'timers')"
        />
        <HomeAutomationCard
          v-if="automations.length > 0"
          :tasks="automations"
        />
        <HomeFileCard
          v-for="file in openFiles"
          :key="`open-file-${file.path}`"
          :label="file.label"
          :path="file.path"
          @open="emit('openFile', file.path)"
          @close="emit('closeFile', file.path)"
        />
      </HomeTileFlow>
      <div v-else class="flex h-full flex-col items-center justify-center p-6 text-center">
        <div class="max-w-xs space-y-3">
          <div class="mx-auto flex size-12 items-center justify-center rounded-2xl bg-base-300/40 text-base-content/50">
            <AppIcon name="layout-grid" class="size-6" />
          </div>
          <div class="space-y-1">
            <div class="text-sm font-medium text-base-content/80">{{ t("chat.homePanel.emptyAll") }}</div>
            <div class="text-xs text-base-content/50 leading-relaxed">
              {{ t("chat.homePanel.emptyAllHint") }}
            </div>
          </div>
          <div class="pt-2">
            <button
              type="button"
              class="btn btn-sm btn-outline border-base-300 gap-1.5"
              @click="emit('openWorkspace')"
            >
              <AppIcon name="folder-tree" class="size-4" />
              {{ t("chat.homePanel.workspace") }}
            </button>
          </div>
        </div>
      </div>
    </OverlayScrollArea>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import type { BackgroundShellTaskSummary, ConversationDelegateStatusSummary, ShellWorkMode } from "../../../types/app";
import type { TimerEntry } from "../utils/timer-entry";
import type { ToolReviewBatchSummary } from "../composables/use-chat-tool-review";
import type { ChatMonitorPanelMode } from "../composables/chat-ui-layout-storage";
import { KANBAN_STAGE_ORDER, kanbanIssuesByStatus, type KanbanIssue } from "../composables/use-kanban-board";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import HomeKanbanCard from "./chat-home/HomeKanbanCard.vue";
import HomeFileCard from "./chat-home/HomeFileCard.vue";
import HomeWorkspaceCard from "./chat-home/HomeWorkspaceCard.vue";
import HomeSideChatCreateCard from "./chat-home/HomeSideChatCreateCard.vue";
import CardShell from "./chat-home/CardShell.vue";
import HomeTileFlow from "./chat-home/HomeTileFlow.vue";
import HomeTeamMemberBlock from "./chat-home/HomeTeamMemberBlock.vue";
import HomeToolCard from "./chat-home/HomeToolCard.vue";
import HomeShellCard from "./chat-home/HomeShellCard.vue";
import HomeDelegateCard from "./chat-home/HomeDelegateCard.vue";
import HomeTimerCard from "./chat-home/HomeTimerCard.vue";
import HomeAutomationCard from "./chat-home/HomeAutomationCard.vue";
import HomePlanCard, { type LatestPlanSummary } from "./chat-home/HomePlanCard.vue";
import HomeBrowserCard from "./chat-home/HomeBrowserCard.vue";
import { useHomeTileStyle } from "../composables/use-home-tile-style";
import { useBrowserHomeTile } from "../composables/use-browser-home-tile";

const props = withDefaults(defineProps<{
  conversationId?: string;
  latestPlan?: LatestPlanSummary | null;
  workspaceRootPath?: string;
  worktreePath?: string;
  worktreeBranch?: string;
  workMode?: ShellWorkMode;
  /** Git 仓库根；与工作目录可能不同（仓库在上级目录），为空时回落到工作目录 */
  gitRepoRoot?: string;
  branch?: string;
  changeCount?: number;
  /** 当前仓库最近几条提交；来源与分支、更改列表同一处 */
  recentCommits?: Array<{ hash: string; message: string }>;
  /** 仓库与状态正在解析：环境卡三行值位置显示骨架，不显示上一份或空值 */
  envLoading?: boolean;
  /** 已打开文件，path 为绝对路径，label 仅用于展示 */
  openFiles?: Array<{ path: string; label: string }>;
  /** 追问能力是否可用；不可用时首页不出现「追问」入口磁贴 */
  sideChatEnabled?: boolean;
  /** 群聊秘书会话磁贴：群聊会话始终显示 */
  secretaryTile?: {
    conversationId: string;
    label: string;
    unreadCount?: number;
    busy?: boolean;
  } | null;
  /** 队伍状态表是否可见；只有能拥有名册的会话（chat / 远程私聊）才显示 */
  teamVisible?: boolean;
  /** 队员状态表数据：字段形状对齐队员磁贴 */
  teamMembers?: Array<{
    conversationId: string;
    title: string;
    teamName?: string;
    agentId?: string;
    agentName?: string;
    /** 他手上在办的那条议题；没有就退回 memberState */
    activeIssue?: { number: number; title: string; status: string };
    /** 运行时三态：busy / idle / error */
    memberState?: string;
  }>;
  /** 队员磁贴的头像来源：按 agentId 查 */
  teamMemberAvatarUrlMap?: Record<string, string>;
  leaderName?: string;
  leaderAvatarUrl?: string;
  personaNameMap?: Record<string, string>;
  personaAvatarUrlMap?: Record<string, string>;
  delegates?: ConversationDelegateStatusSummary[];
  runningTimers?: TimerEntry[];
  shells?: BackgroundShellTaskSummary[];
  /** 当前会话的自动化任务：每个任务一张磁贴，只作提示，不可关闭 */
  automations?: Array<{ id: string; description: string }>;
  /** 工具评审批次；只传有工具调用的批次（由 ChatHomePanel 过滤） */
  toolBatches?: ToolReviewBatchSummary[];
  /** 议题看板磁贴是否可见；只有本地主会话才有看板 */
  kanbanVisible?: boolean;
  /** 看板数据与看板页同源，磁贴只截取需要用户参与的四类 */
  kanbanIssues?: KanbanIssue[];
  /** 正在审批中的议题编号；与看板页共用同一份，磁贴里点通过时按钮进入加载态 */
  kanbanApprovingNumber?: number | null;
}>(), {
  conversationId: "",
  latestPlan: null,
  workspaceRootPath: "",
  worktreePath: "",
  worktreeBranch: "",
  workMode: "directory",
  gitRepoRoot: "",
  branch: "",
  changeCount: 0,
  recentCommits: () => [],
  envLoading: false,
  openFiles: () => [],
  sideChatEnabled: false,
  secretaryTile: null,
  teamVisible: false,
  teamMembers: () => [],
  teamMemberAvatarUrlMap: () => ({}),
  leaderName: "",
  leaderAvatarUrl: "",
  personaNameMap: () => ({}),
  personaAvatarUrlMap: () => ({}),
  delegates: () => [],
  runningTimers: () => [],
  shells: () => [],
  automations: () => [],
  toolBatches: () => [],
  kanbanVisible: false,
  kanbanIssues: () => [],
  kanbanApprovingNumber: null,
});

const emit = defineEmits<{
  (e: "selectPanel", value: "reader" | "monitor" | "sideChat"): void;
  (e: "openFile", path: string): void;
  (e: "closeFile", path: string): void;
  /** 追问入口磁贴：只切面板，新建留在追问面板里 */
  (e: "openSideChatPanel"): void;
  /** 群聊秘书磁贴：打开秘书只读会话 */
  (e: "openSecretaryTile"): void;
  /** 队员状态表点某一格：打开该队员会话（切队员面板 + 激活会话） */
  (e: "openTeamMember", conversationId: string): void;
  /** 队员状态表右上角「更多」：打开队员页 */
  (e: "openTeamManagement"): void;
  /** 浏览器磁贴：把右侧面板切到内置浏览器 */
  (e: "openBrowser"): void;
  (e: "openWorkspace", path?: string): void;
  (e: "openGitChanges"): void;
  (e: "openGitCommits"): void;
  (e: "branchSwitched", workspacePath: string): void;
  (e: "gitError", message: string): void;
  (e: "openMonitorTab", value: ChatMonitorPanelMode): void;
  (e: "interruptShell", taskId: string): void;
  /** 后台服务磁贴里点地址没打开成功：走磁贴墙现有的提示通道 */
  (e: "shellOpenFailed", message: string): void;
  (e: "openKanban"): void;
  /** 磁贴里点「通过」：与看板页同一个审批入口，只是换了个触发点 */
  (e: "approveKanban", number: number): void;
  /** 磁贴里点议题编号：挂到输入框当引用，走的是和 `#` 候选同一个上层入口 */
  (e: "referenceKanbanIssue", issue: KanbanIssue): void;
}>();

const { t } = useI18n();

/** 磁贴墙的呈现样式：两态只差卡面底色与悬停色，形状不变 */
const { homeTileStyle } = useHomeTileStyle();

/** 浏览器磁贴：浏览器跑起来之后才出现，地址与标题跟面板同源 */
// 会话 id 走现成的 conversationId prop：后端按会话取实例，磁贴状态跟着当前会话走。
const {
  url: browserTileUrl,
  title: browserTileTitle,
  thumbnail: browserTileThumbnail,
  visible: browserTileVisible,
  syncConversation: syncBrowserTileConversation,
} = useBrowserHomeTile(() => props.conversationId || null);

// 切会话时磁贴状态重置并按新会话重查，不把上一会话的地址留到新会话首页上。
watch(
  () => props.conversationId,
  () => syncBrowserTileConversation(),
);

/** 地址打不开：交给上层用磁贴墙同一条提示通道说一句。 */
function handleShellOpenFailed(message: string): void {
  emit("shellOpenFailed", message);
}

/**
 * 发起者人格头像：委托看 `sourceAgentId`，后台任务看 `agentId`。
 * 空串、undefined、映射里没有这个 id，三种都返回空串，卡片那边按「无头像」不渲染。
 */
function starterAvatarUrl(agentId?: string): string {
  const id = String(agentId || "").trim();
  if (!id) return "";
  const map = props.personaAvatarUrlMap || props.teamMemberAvatarUrlMap;
  return String(map?.[id] || "").trim();
}

/** 头像的 hover 提示用角色名，取不到就留空，不拿 id 顶上。 */
function starterName(agentId?: string): string {
  const id = String(agentId || "").trim();
  if (!id) return "";
  return String(props.personaNameMap?.[id] || "").trim();
}

const runningShells = computed(() =>
  props.shells.filter((task) => String(task.status || "").trim() === "running"),
);

/** 看板磁贴尺寸由宿主算：分类数定宽（1 类占 2 列，多类整行），列内最多条数定高，最高 2 行。
    磁贴自己不算尺寸，也不许被内容撑大。整行用 colSpan=0 表示，交给 grid 的 1 / -1，
    不写死具体列数——写死会在窄容器里撑出隐式列，把整页列宽和别的卡一起搞乱。 */
const KANBAN_TILE_MAX_ROWS = 2;
const kanbanTileSpan = computed(() => {
  const groups = KANBAN_STAGE_ORDER
    .map((status) => kanbanIssuesByStatus(props.kanbanIssues, status))
    .filter((items) => items.length > 0);
  if (!groups.length) return { colSpan: 2, rowSpan: 1 };
  const colSpan = groups.length <= 1 ? 2 : 0;
  // 一行高度装不下「标题行 + 分类行 + 一张议题卡」，所以有议题就占满 2 行；
  // 超过 2 行的部分在卡内滚动，磁贴绝不因此变高。
  return { colSpan, rowSpan: KANBAN_TILE_MAX_ROWS };
});

/** 队员磁贴尺寸由宿主固定：恒为 2 列 1 行，不随人数变化——首页布局不因人数跳动，超出 3 人在卡内滚动。 */
const TEAM_TILE_COL_SPAN = 2;

/**
 * 队伍块占几行高，按人数算：一行高（164px）扣掉卡内 padding 与标题行之后
 * 正好放得下 3 行，所以 3 人以内不占第二行；4 人起撑到 2 行高，
 * 2 行高（344px）容得下 8 人。再多的在卡内滚动，不继续往上长。
 */
const TEAM_TILE_ROW_SPAN = computed(() => (props.teamMembers.length > 3 ? 2 : 1));

const runningDelegates = computed(() =>
  props.delegates.filter((delegate) => {
    const status = String(delegate.status || "").trim();
    return delegate.active && (status === "running" || status === "delivered");
  }),
);

/** 最近一条已结束的委托：跑完不消失，像「最近工具」那样留一张卡 */
const latestFinishedDelegate = computed<ConversationDelegateStatusSummary | null>(() => {
  const finished = props.delegates.filter((delegate) => !delegate.active);
  if (!finished.length) return null;
  return finished
    .slice()
    .sort((left, right) => timestampMs(right.updatedAt) - timestampMs(left.updatedAt))[0] || null;
});

const finishedDelegateMeta = computed(() => {
  const status = String(latestFinishedDelegate.value?.status || "").trim();
  if (status === "failed") return "已失败";
  if (status === "completed") return "已完成";
  return "被中断";
});

function timestampMs(value: unknown) {
  const ms = Date.parse(String(value || ""));
  return Number.isFinite(ms) ? ms : 0;
}

/** 没有工具调用的轮次不构成卡片：红豆口径是「没工具自然就不显示」 */
const activeToolBatches = computed(() =>
  props.toolBatches.filter((batch) => Number(batch.itemCount || 0) > 0),
);

/**
 * 浏览器入口磁贴常驻首页（模板里无条件渲染），所以磁贴墙至少有一条内容。
 * 写成 `boolean` 而不是字面量 `true`，避免 computed 被收窄成恒真、把空态分支判成死代码。
 */
const BROWSER_TILE_VISIBLE: boolean = true;

const hasAnyCard = computed(
  () =>
    BROWSER_TILE_VISIBLE
    || Boolean(String(props.workspaceRootPath || "").trim())
    || Boolean(props.latestPlan)
    || props.sideChatEnabled
    || Boolean(props.secretaryTile)
    || Boolean(props.teamVisible)
    || Boolean(props.kanbanVisible)
    || props.openFiles.length > 0
    || runningShells.value.length > 0
    || runningDelegates.value.length > 0
    || props.runningTimers.length > 0
    || props.automations.length > 0
    || activeToolBatches.value.length > 0,
);

// 后台终端时长与任务倒计时不逐秒推送，由容器统一提供一个时钟；无需要计时的卡片时不空转
const nowMs = ref(Date.now());
let clockTimer: ReturnType<typeof window.setInterval> | null = null;

const needsClock = computed(
  () => runningShells.value.length > 0 || props.runningTimers.some((timer) => Boolean(String(timer.nextRunAt || "").trim())),
);

watch(
  needsClock,
  (shouldTick) => {
    if (shouldTick && clockTimer == null) {
      clockTimer = window.setInterval(() => {
        nowMs.value = Date.now();
      }, 1000);
      return;
    }
    if (!shouldTick && clockTimer != null) {
      window.clearInterval(clockTimer);
      clockTimer = null;
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  if (clockTimer != null) {
    window.clearInterval(clockTimer);
    clockTimer = null;
  }
});
</script>

<style scoped>
/* 磁贴墙的网格参数收在 chat-home/HomeTileFlow.vue 里；占几行几列由本组件算好后
   通过 colSpan / rowSpan 下发给各磁贴，磁贴自己不算尺寸。
   demo 页渲染同一套组件，不再各抄一份样式。 */

/*
 * 两套完整的样式参数，不只换颜色：间距、圆角、描边、格线、卡面与悬停色都跟着走。
 * - 磁贴：旧样式——容器留边、卡间留缝、卡面用对比色、圆角描边
 * - 网格：无缝直角——去掉留边与缝，卡面同墙色，只靠右下格线分区
 */
.ecall-home-wall[data-tile-style='tile'] {
  --ecall-home-wall-pad: 1rem;
  --ecall-home-gap-size: 1rem;
  --ecall-home-card-bg: var(--color-base-100);
  --ecall-home-card-bg-hover: color-mix(in oklab, var(--color-base-200) 70%, transparent);
  --ecall-home-card-radius: var(--radius-box);
  --ecall-home-card-shadow: inset 0 0 0 1px color-mix(in oklab, var(--color-base-content) 10%, transparent);
  /* 卡内次级面（胶囊、议题条）：始终取与卡面相反的那一档，悬停再推一格，
     否则网格态下「卡面 base-200 + 块 base-200」会看不出有反应 */
  --ecall-home-layer: color-mix(in oklab, var(--color-base-200) 55%, transparent);
  --ecall-home-layer-hover: color-mix(in oklab, var(--color-base-200) 85%, transparent);
}

.ecall-home-wall[data-tile-style='grid'] {
  --ecall-home-wall-pad: 0px;
  --ecall-home-gap-size: 0px;
  --ecall-home-card-bg: var(--color-base-200);
  /* 网格态的卡面：45° 从 base-100 渐到 base-100 的一半透明度，末端透出墙色，
     无缝直角墙里靠这一层斜向明暗区分卡面，而不是靠描边。 */
  --ecall-home-card-image: linear-gradient(
    45deg,
    var(--color-base-100) 0%,
    color-mix(in oklab, var(--color-base-100) 50%, transparent) 100%
  );
  --ecall-home-card-bg-hover: var(--color-base-100);
  --ecall-home-card-radius: 0px;
  --ecall-home-card-shadow:
    inset -1px 0 0 var(--color-base-300),
    inset 0 -1px 0 var(--color-base-300);
  /* 卡内按钮/胶囊（.ecall-home-chip、环境卡行按钮）：卡面是 base-100 到半透明的渐变，
     底色再取 base-100 系就等于没有，所以这两档取比卡面深的 base-300 系。 */
  --ecall-home-layer: color-mix(in oklab, var(--color-base-300) 55%, transparent);
  --ecall-home-layer-hover: color-mix(in oklab, var(--color-base-300) 85%, transparent);
  /* 议题条走自己的两档，不跟着卡内按钮走。 */
  --ecall-issue-bg: color-mix(in oklab, var(--color-base-200) 55%, transparent);
  --ecall-issue-bg-hover: color-mix(in oklab, var(--color-base-200) 85%, transparent);
  /* 网格态：议题条目不再各自画框，改用条目之间的分割线分区——
     这点跟整面墙的自洽方式一致：无缝、直角、靠线分区。
     条目本身不再压一层底色（压了会看见方块），所以议题条的两档在这里是透明的，
     跟卡内按钮那两档分开写，互不影响。 */
  --ecall-issue-bg: transparent;
  --ecall-issue-bg-hover: color-mix(in oklab, var(--color-base-100) 45%, transparent);
  --ecall-issue-border: transparent;
  --ecall-issue-border-hover: transparent;
  --ecall-issue-border-review: transparent;
  --ecall-issue-border-blocked: transparent;
  --ecall-issue-radius: 0px;
  --ecall-kanban-divider-width: 1px;
  --ecall-kanban-divider-color: color-mix(in oklab, var(--color-base-content) 8%, transparent);
  --ecall-kanban-divider-gap: 0.625rem;
  --ecall-kanban-item-gap: 0px;
}

</style>

