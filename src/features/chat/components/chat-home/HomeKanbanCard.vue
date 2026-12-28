<template>
  <CardShell
    v-if="visibleCount === 0"
    layout="tile"
    tone="warning"
    icon="task-02"
    :label="t('chat.kanban.cardTitle')"
    :col-span="1"
    :row-span="1"
    interactive
    @select="emit('open')"
  />
  <CardShell
    v-else
    tone="warning"
    icon="task-02"
    :label="t('chat.kanban.cardTitle')"
    class="pai-home-kanban"
    :style="tileSpanStyle"
  >
    <template #leading>
      <span class="grid size-6 shrink-0 place-items-center rounded-lg bg-warning/10 text-warning">
        <AppIcon name="task-02" class="size-3.5 shrink-0" aria-hidden="true" />
      </span>
      <div v-if="visibleCount > 0" class="min-w-0 flex-1 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
        <div role="tablist" class="tabs tabs-border tabs-sm flex-nowrap">
          <button
            v-for="group in orderedTabGroups"
            :key="group.status"
            type="button"
            role="tab"
            class="tab h-7 whitespace-nowrap px-2 text-xs"
            :class="[
              group.status === activeGroupStatus ? 'tab-active font-medium text-base-content/90' : 'text-base-content/50',
              group.total === 0 ? 'tab-disabled opacity-40 cursor-not-allowed' : '',
            ]"
            :disabled="group.total === 0"
            :aria-selected="group.status === activeGroupStatus"
            :title="`${group.label} (${group.total})`"
            @click="group.total > 0 && selectTab(group.status)"
          >
            <span>{{ group.label }}</span>
          </button>
        </div>
      </div>
      <span v-else class="min-w-0 flex-1 truncate text-xs font-medium text-base-content/90">
        {{ t("chat.kanban.cardTitle") }}
      </span>
    </template>

    <template #trailing>
      <div class="flex shrink-0 items-center gap-1.5">
        <span
          v-if="visibleCount > 0"
          class="badge badge-xs shrink-0 border-0 bg-base-content/10 font-mono font-medium text-base-content/70"
          :title="t('chat.kanban.issueCount', { count: visibleCount })"
        >
          {{ visibleCount }}
        </span>
        <!-- 看板本身不可点，由右上角独立按钮打开看板大图 -->
        <button
          type="button"
          class="btn btn-ghost btn-xs h-6 gap-1 px-1.5 text-xs text-base-content/50 transition-colors hover:bg-base-content/10 hover:text-base-content"
          :title="t('chat.kanban.cardOpenBoard')"
          @click.stop="emit('open')"
        >
          <span>{{ t("chat.kanban.cardMoreBtn") }}</span>
          <AppIcon name="arrow-up-right" class="size-3" aria-hidden="true" />
        </button>
      </div>
    </template>

    <div class="flex min-h-0 w-full flex-1 flex-col text-left">
      <!-- 存在可见议题：Tab 栏已上移到头部 #leading，主体直接承接分页内容 -->
      <template v-if="visibleCount > 0">
        <div ref="pagesViewportRef" class="relative min-h-0 w-full flex-1 overflow-hidden">
          <div
            v-for="(group, groupIndex) in activeGroups"
            :key="group.status"
            class="pai-kanban-single-page absolute inset-0"
            :class="pagePositionClass(groupIndex)"
          >
            <OverlayScrollArea
              orientation="vertical"
              hide-scrollbar
              isolate-scroll
              class="pai-fade-bottom touch-pan-y min-h-0 size-full overflow-hidden"
              scroller-class="pai-kanban-list h-full grid content-start grid-cols-[repeat(auto-fill,minmax(min(100%,14rem),1fr))] gap-1.5 pt-1 pb-8 pr-0.5"
              @wheel.stop
            >
              <KanbanIssueCard
                v-for="(issue, index) in group.items"
                :key="issue.number"
                :issue="issue"
                :class="cellDividerClass(index, group.items.length)"
                :assignee-name="resolveAssigneeName(issue.assignee)"
                :avatar-url="resolveAvatar(issue.assignee)"
                :approving-number="approvingNumber"
                :highlighted="highlightedIssueNumber === issue.number"
                density="tile"
                @approve="emit('approve', $event)"
                @open-plan="emit('openPlan', $event)"
                @reference="emit('reference', $event)"
                @jump-to-issue="jumpToIssue"
              />
            </OverlayScrollArea>
          </div>
        </div>
      </template>

      <!-- 全局空态 -->
      <div
        v-else
        class="flex min-h-[90px] flex-1 flex-col items-center justify-center gap-1.5 text-center"
      >
        <p class="text-xs leading-relaxed text-base-content/45">
          {{ t("chat.kanban.cardEmptyAttention") }}
        </p>
      </div>
    </div>
  </CardShell>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import CardShell from "./CardShell.vue";
import KanbanIssueCard from "../kanban/KanbanIssueCard.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import {
  kanbanDefaultGroupStatus,
  kanbanIssuesInOrder,
  type KanbanIssue,
} from "../../composables/use-kanban-board";

const STATUS_STYLE: Record<
  string,
  {
    /** 色点与选中下划线用同一个背景色 */
    dotClass: string;
    /** 选中时文字色；必须写成字面量，Tailwind 才扫得到 */
    textClass: string;
  }
> = {
  in_review: {
    dotClass: "bg-warning",
    textClass: "text-warning",
  },
  blocked: {
    dotClass: "bg-error",
    textClass: "text-error",
  },
  discussing: {
    dotClass: "bg-info",
    textClass: "text-info",
  },
  todo: {
    dotClass: "bg-base-content/40",
    textClass: "text-base-content/70",
  },
  in_progress: {
    dotClass: "bg-primary",
    textClass: "text-primary",
  },
  done: {
    dotClass: "bg-success",
    textClass: "text-success",
  },
};

const props = withDefaults(defineProps<{
  issues?: KanbanIssue[];
  leaderName?: string;
  leaderAvatarUrl?: string;
  personaNameMap?: Record<string, string>;
  personaAvatarUrlMap?: Record<string, string>;
  teamMembers?: Array<{ teamName?: string; agentId?: string; agentName?: string }>;
  avatarUrlMap?: Record<string, string>;
  approvingNumber?: number | null;
  /** 占几列；0 表示占满整行。由宿主决定，磁贴自己不算。 */
  colSpan?: number;
  /** 占几行。由宿主决定，磁贴自己不算。 */
  rowSpan?: number;
}>(), {
  issues: () => [],
  leaderName: "",
  leaderAvatarUrl: "",
  personaNameMap: () => ({}),
  personaAvatarUrlMap: () => ({}),
  teamMembers: () => [],
  avatarUrlMap: () => ({}),
  approvingNumber: null,
  colSpan: 2,
  rowSpan: 1,
});

const emit = defineEmits<{
  (e: "open"): void;
  (e: "approve", number: number): void;
  (e: "openPlan", path: string): void;
  /** 点议题编号：把这条议题挂到输入框当引用，不打开看板 */
  (e: "reference", issue: KanbanIssue): void;
}>();

const { t } = useI18n();

/** 首页磁贴列出除阻塞与已完成外的全部活跃状态，按关注度排序；阻塞与已完成收进「更多」全屏看板。 */
const HOME_TILE_STATUS_ORDER = ["in_progress", "in_review", "todo", "discussing"] as const;

const visibleList = computed(() => kanbanIssuesInOrder(props.issues, HOME_TILE_STATUS_ORDER));
const visibleCount = computed(() => visibleList.value.length);

/** 进行中按编号倒序（最新优先），其余按编号升序（先来先处理）。 */
const groups = computed(() => {
  const list = visibleList.value;
  return HOME_TILE_STATUS_ORDER.map((status) => {
    const direction = status === "in_progress" ? -1 : 1;
    const items = list
      .filter((issue) => String(issue.status || "").trim() === status)
      .sort((a, b) => (a.number - b.number) * direction);
    const style = STATUS_STYLE[status] || { dotClass: "bg-base-content/40", textClass: "text-base-content/40" };
    return {
      status,
      label: String(t(`chat.kanban.status.${status}`)),
      dotClass: style.dotClass,
      textClass: style.textClass,
      total: items.length,
      items,
    };
  });
});

/** 非空分组（内容分页用） */
const activeGroups = computed(() => groups.value.filter((g) => g.total > 0));

/** Tab 栏顺序：有内容的排前面，禁用（空）的排后面，保持各自原有相对顺序 */
const orderedTabGroups = computed(() =>
  [...groups.value].sort((a, b) => Number(a.total === 0) - Number(b.total === 0)),
);

// ==================== Tab 切换与下划线动画 ====================
/** 默认停在哪一列：优先停在「解决中（进行中）」，没有则退回「待审（待确认）」。 */
const defaultGroupStatus = computed(() => kanbanDefaultGroupStatus(activeGroups.value, "in_progress"));

/** 用户点过的 Tab 高于默认判定；他选的那个分类消失后（比如待审已清空）自动退回默认。 */
const manualGroupStatus = ref<string>("");
const activeGroupStatus = computed(() => {
  const manual = manualGroupStatus.value;
  if (manual && activeGroups.value.some((group) => group.status === manual)) return manual;
  return defaultGroupStatus.value;
});

const activeGroupIndex = computed(() => {
  const idx = activeGroups.value.findIndex((group) => group.status === activeGroupStatus.value);
  return idx >= 0 ? idx : 0;
});

function pagePositionClass(groupIndex: number): string {
  const current = activeGroupIndex.value;
  if (groupIndex === current) return "is-active";
  return groupIndex < current ? "is-before" : "is-after";
}

/** 选中即写入手动选择。 */
function selectTab(status: string) {
  manualGroupStatus.value = status;
}

const pagesViewportRef = ref<HTMLElement | null>(null);
const columnCount = ref(1);
let viewportResizeObserver: ResizeObserver | null = null;

function updateColumnCount() {
  const root = pagesViewportRef.value;
  const list = root?.querySelector<HTMLElement>(".is-active .pai-kanban-list")
    ?? root?.querySelector<HTMLElement>(".pai-kanban-list");
  if (!list) return;
  const cols = getComputedStyle(list).gridTemplateColumns.trim();
  if (!cols || cols === "none") {
    columnCount.value = 1;
    return;
  }
  columnCount.value = Math.max(1, cols.split(/\s+/).length);
}

function cellDividerClass(index: number, total: number): string {
  const cols = columnCount.value;
  const col = index % cols;
  const row = Math.floor(index / cols);
  const lastRow = Math.floor(Math.max(0, total - 1) / cols);
  const classes: string[] = [];
  if (col > 0) classes.push("pai-kanban-cell--div-left");
  if (row < lastRow) classes.push("pai-kanban-cell--div-bottom");
  if (row === 0) classes.push("pai-kanban-cell--first-row");
  if (row === lastRow) classes.push("pai-kanban-cell--last-row");
  return classes.join(" ");
}

watch(pagesViewportRef, (el) => {
  viewportResizeObserver?.disconnect();
  viewportResizeObserver = null;
  if (!el) return;
  if (typeof ResizeObserver !== "undefined") {
    viewportResizeObserver = new ResizeObserver(() => updateColumnCount());
    viewportResizeObserver.observe(el);
  }
  void nextTick(updateColumnCount);
}, { immediate: true });

watch([activeGroupStatus, visibleCount], () => {
  void nextTick(updateColumnCount);
});

const highlightedIssueNumber = ref<number | null>(null);
let highlightTimer: ReturnType<typeof setTimeout> | null = null;

async function jumpToIssue(targetNumber: number) {
  const target = props.issues.find((item) => item.number === targetNumber);
  if (!target) {
    emit("open");
    return;
  }
  const targetStatus = String(target.status || "").trim();
  const inTile = (HOME_TILE_STATUS_ORDER as readonly string[]).includes(targetStatus)
    && activeGroups.value.some((group) => group.status === targetStatus);
  if (!inTile) {
    emit("open");
    return;
  }
  manualGroupStatus.value = targetStatus;
  await nextTick();
  const root = pagesViewportRef.value;
  const el = root?.querySelector<HTMLElement>(`.is-active [data-issue-number="${targetNumber}"]`);
  el?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  highlightedIssueNumber.value = targetNumber;
  if (highlightTimer) clearTimeout(highlightTimer);
  highlightTimer = setTimeout(() => {
    highlightedIssueNumber.value = null;
    highlightTimer = null;
  }, 1600);
}

onBeforeUnmount(() => {
  viewportResizeObserver?.disconnect();
  viewportResizeObserver = null;
  if (highlightTimer) {
    clearTimeout(highlightTimer);
    highlightTimer = null;
  }
});

// ==================== 尺寸（由宿主给定） ====================
/** 占几列几行由宿主算好传进来；磁贴只把它套到网格上，不参与尺寸决策，也不靠内容把格子撑大。 */
const tileSpanStyle = computed(() => ({
  gridColumn: props.colSpan > 0 ? `span ${props.colSpan}` : "1 / -1",
  gridRow: `span ${props.rowSpan}`,
}));

// ==================== 人格名称与头像反查 ====================
function resolveAssigneeName(raw: string): string {
  const value = String(raw || "").trim();
  if (!value || value === "none" || value === "unassigned") {
    return String(t("chat.kanban.assigneeNone"));
  }
  if (value === "leader") {
    return props.leaderName || "Claude";
  }
  const key = value.startsWith("member:") ? value.slice(7).trim() : value;
  const matched = props.teamMembers.find(
    (m) => m.teamName === key || m.agentName === key || m.agentId === key,
  );
  if (matched?.agentName) return matched.agentName;
  if (matched?.teamName) return matched.teamName;
  if (props.personaNameMap[key]) return props.personaNameMap[key];
  return key;
}

function resolveAvatar(raw: string): string {
  const value = String(raw || "").trim();
  if (!value) return "";
  if (value === "leader") {
    return props.leaderAvatarUrl || props.avatarUrlMap["leader"] || "";
  }
  const key = value.startsWith("member:") ? value.slice(7).trim() : value;
  if (!key) return "";

  if (props.avatarUrlMap[key]) return props.avatarUrlMap[key];
  if (props.personaAvatarUrlMap[key]) return props.personaAvatarUrlMap[key];

  const matched = props.teamMembers.find(
    (m) => m.teamName === key || m.agentName === key || m.agentId === key,
  );
  if (matched?.agentId) {
    if (props.avatarUrlMap[matched.agentId]) return props.avatarUrlMap[matched.agentId];
    if (props.personaAvatarUrlMap[matched.agentId]) return props.personaAvatarUrlMap[matched.agentId];
  }

  for (const [id, name] of Object.entries(props.personaNameMap)) {
    if (name === key) {
      if (props.avatarUrlMap[id]) return props.avatarUrlMap[id];
      if (props.personaAvatarUrlMap[id]) return props.personaAvatarUrlMap[id];
    }
  }

  return "";
}
</script>

<style scoped>
/* 高度 100% 贴住宿主给的格子；内容超出在卡片内部滚动 */
.pai-home-kanban {
  width: 100%;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  transition: all 0.24s cubic-bezier(0.2, 0.8, 0.2, 1);
}

/* 移动端/窄屏横向泳道轻吸附与平滑触摸体验 */
.pai-kanban-horizontal :deep(.overlay-scroll-area-scroller) {
  scroll-snap-type: x proximity;
  -webkit-overflow-scrolling: touch;
}

.pai-kanban-column {
  scroll-snap-align: start;
}

/* 网格态：议题与泳道之间用分割线分区，线宽/颜色由磁贴墙下发；
   没有下发时宽度为 0，相当于磁贴态完全不画。
   条目之间的线用 inset 阴影画、不走 border：悬停改的是 border-color，
   用 border 画线会被 :hover 的四边改色一起抹掉。
   scroller 是 OverlayScrollArea 内部节点，必须走 :deep 才命得中。 */
:deep(.pai-kanban-list) {
  gap: var(--pai-kanban-item-gap, 0.375rem);
}

/* 网格态分割线：仅画在列间与行间，首尾及左右保留 --pai-kanban-divider-gap 留白，不顶着基线或外框 */
:deep(.pai-kanban-list) > * {
  position: relative;
}

:deep(.pai-kanban-cell--div-left)::before {
  content: "";
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  width: var(--pai-kanban-divider-width, 0px);
  background-color: var(--pai-kanban-divider-color, transparent);
  pointer-events: none;
}

:deep(.pai-kanban-cell--div-left.pai-kanban-cell--first-row)::before {
  top: var(--pai-kanban-divider-gap, 0.625rem);
}

:deep(.pai-kanban-cell--div-left.pai-kanban-cell--last-row)::before {
  bottom: var(--pai-kanban-divider-gap, 0.625rem);
}

:deep(.pai-kanban-cell--div-bottom)::after {
  content: "";
  position: absolute;
  left: var(--pai-kanban-divider-gap, 0.625rem);
  right: var(--pai-kanban-divider-gap, 0.625rem);
  bottom: 0;
  height: var(--pai-kanban-divider-width, 0px);
  background-color: var(--pai-kanban-divider-color, transparent);
  pointer-events: none;
}

/* Tab 内容页：随 Tab 顺序左右轻滑并交叉淡入，与 UnderlineTabs 下划线方向一致 */
.pai-kanban-single-page {
  opacity: 0;
  pointer-events: none;
  transition:
    opacity 0.18s cubic-bezier(0.4, 0, 0.2, 1),
    transform 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}

.pai-kanban-single-page.is-before {
  transform: translateX(-14px);
}

.pai-kanban-single-page.is-after {
  transform: translateX(14px);
}

.pai-kanban-single-page.is-active {
  opacity: 1;
  transform: translateX(0);
  pointer-events: auto;
}
</style>
