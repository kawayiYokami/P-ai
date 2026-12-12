<template>
  <!--
    队列露头内容：队列头 + 列表/折叠摘要。显隐仍由 InputPanelDock 的 hasExtra 按双层卡统一控制，
    本组件只管「有队列时这一截长什么样」，双层语义不归它。
    行前 #n 按 orderedQueueEvents 的可视顺序渲染（即发送优先级），不另算一份顺序。
  -->
  <div v-if="orderedQueueEvents.length > 0">
    <!-- 队列头：呼吸灯只在有可发消息时动；全部挂起/恢复按当前可挂起口径批量走同一条 setHeld -->
    <div class="flex items-center gap-1.5 px-2 pt-1.5 pb-0.5" data-queue-header>
      <span class="relative flex h-2 w-2 shrink-0" aria-hidden="true">
        <template v-if="hasWaiting">
          <span class="absolute inline-flex h-full w-full animate-ping rounded-full bg-primary opacity-60"></span>
          <span class="relative inline-flex h-2 w-2 rounded-full bg-primary"></span>
        </template>
        <span v-else class="relative inline-flex h-2 w-2 rounded-full bg-warning"></span>
      </span>
      <span data-queue-title class="min-w-0 flex-1 truncate text-xs font-semibold text-base-content/75">{{ queueTitleText }}</span>
      <button
        v-if="canToggleAll"
        data-queue-hold-all
        type="button"
        class="btn btn-ghost btn-xs shrink-0 whitespace-nowrap text-base-content/60"
        :disabled="actionsDisabled"
        :title="toggleAllText"
        @pointerdown.prevent
        @mousedown.prevent
        @click="handleToggleAll"
      >
        {{ toggleAllText }}
      </button>
      <button
        data-queue-collapse
        type="button"
        class="btn btn-ghost btn-xs shrink-0 whitespace-nowrap text-base-content/55"
        :title="isCollapsed ? t('chat.queue.expand') : t('chat.queue.collapse')"
        @pointerdown.prevent
        @mousedown.prevent
        @click="toggleCollapsed"
      >
        {{ isCollapsed ? t("chat.queue.expand") : t("chat.queue.collapse") }}
      </button>
    </div>

    <!-- 折叠态：只剩单行摘要，点整行展开。折叠是本地视图状态，不落盘。 -->
    <div v-if="isCollapsed" class="px-2 pb-1.5">
      <button
        data-queue-collapsed-bar
        type="button"
        class="flex w-full items-center gap-2 rounded-box border border-base-300/70 bg-base-100/60 px-2 py-1 text-left text-xs transition-colors hover:border-primary/40"
        @pointerdown.prevent
        @mousedown.prevent
        @click="expandQueue"
      >
        <span class="badge badge-xs shrink-0" :class="sourceBadgeClass(firstQueueEvent.source)">
          {{ sourceText(firstQueueEvent.source) }}
        </span>
        <span data-queue-collapsed-preview class="min-w-0 flex-1 truncate">{{ firstQueueEvent.messagePreview }}</span>
        <span class="shrink-0 text-base-content/50">{{ collapsedHintText }}</span>
        <span class="shrink-0 font-medium text-primary">{{ t("chat.queue.expandManage") }}</span>
      </button>
    </div>

    <!-- 展开态列表：超过约 3.5 行时内部滚动，容器走统一的 OverlayScrollArea -->
    <OverlayScrollArea v-else scroller-class="max-h-[112px]">
      <TransitionGroup
        name="input-panel-queue-move"
        tag="div"
        class="flex flex-col"
      >
        <div
          v-for="(event, queueIndex) in orderedQueueEvents"
          :key="event.id"
          class="flex items-center gap-1.5 px-2 py-1 text-xs"
          :class="[event.held ? 'opacity-60' : '', dropLineClass(event), draggingEventId === event.id ? 'opacity-40' : '']"
          :data-queue-row="event.id"
          @dragover="handleRowDragOver(event, $event)"
          @dragleave="handleRowDragLeave(event, $event)"
          @drop="handleRowDrop(event, $event)"
        >
          <!--
            拖拽调序手柄：只有段内可移动行（用户 / 普通 / 未挂起）才是 draggable，
            引导、挂起、提醒、非用户来源的行只能当非交互装饰，不给落点也不给拖。
            顺序永远由 orderedQueueEvents（后端快照）给出，本地不改序。
          -->
          <span
            data-queue-drag-handle
            class="shrink-0"
            :class="canReorderQueueEvent(event) ? 'cursor-grab text-base-content/25 active:cursor-grabbing' : 'cursor-default text-base-content/15'"
            :draggable="canReorderQueueEvent(event)"
            :title="canReorderQueueEvent(event) ? t('chat.queue.dragHandle') : undefined"
            @dragstart="handleDragStart(event, $event)"
            @dragend="handleDragEnd"
          >
            <AppIcon name="grip" class="size-3.5" />
          </span>
          <span
            data-queue-index
            class="w-5 shrink-0 text-center font-mono text-[10px] tabular-nums text-base-content/45"
          >#{{ queueIndex + 1 }}</span>
          <span
            class="badge badge-xs shrink-0"
            :class="sourceBadgeClass(event.source)"
          >
            {{ sourceText(event.source) }}
          </span>
          <span
            data-queue-preview
            class="min-w-0 flex-1 truncate"
            :class="event.held ? 'line-through decoration-base-content/30' : 'opacity-80'"
            :title="event.messagePreview"
          >{{ event.messagePreview }}</span>
          <!--
            操作分三级（原型口径）：
            - 引导＝主操作：蓝边蓝字，hover 反转成实心蓝；引导行只剩禁用的「引导中」。
            - 挂起/排队＝状态操作：平时是弱按钮，只有挂起行上的「排队」染琥珀色。
            - 撤回＝最弱：灰字，hover 才转玫红。
            挂起行整行置灰，撤回/引导仍可用（点了就是立刻插队引导）。
          -->
          <!-- 上移一位：只在「上一行也在可移动段内」时出现，首行/上邻跨段都不出现。
               图标方钮，390 窄档下仍留得住点击面积。 -->
          <button
            v-if="canMoveUp(event, queueIndex)"
            data-queue-move-up
            type="button"
            class="btn btn-ghost btn-xs btn-square shrink-0 text-base-content/45 hover:text-primary"
            :title="t('chat.queue.moveUpTitle')"
            :aria-label="t('chat.queue.moveUpTitle')"
            @pointerdown.prevent
            @mousedown.prevent
            @click="handleMoveUp(event, queueIndex)"
          >
            <AppIcon name="arrow-up" class="size-3.5" />
          </button>
          <button
            v-if="event.source === 'user'"
            data-queue-guide
            class="btn btn-xs shrink-0 whitespace-nowrap transition-colors"
            :class="guideButtonClass(event)"
            :title="event.queueMode === 'guided' ? t('chat.queue.guiding') : t('chat.queue.guide')"
            :disabled="event.queueMode === 'guided'"
            @pointerdown.prevent
            @mousedown.prevent
            @click="handleGuide(event)"
          >
            {{ event.queueMode === "guided" ? t("chat.queue.guiding") : t("chat.queue.guide") }}
          </button>
          <button
            v-if="event.source === 'user' && !event.held && event.queueMode === 'normal'"
            data-queue-hold
            class="btn btn-ghost btn-xs shrink-0 whitespace-nowrap text-base-content/55 hover:text-warning"
            :disabled="actionsDisabled"
            :title="t('chat.queue.hold')"
            @pointerdown.prevent
            @mousedown.prevent
            @click="handleHold(event)"
          >
            {{ t("chat.queue.hold") }}
          </button>
          <button
            v-if="event.source === 'user' && event.held"
            data-queue-play
            class="btn btn-warning btn-xs shrink-0 whitespace-nowrap"
            :disabled="actionsDisabled"
            :title="t('chat.queue.releaseHold')"
            @pointerdown.prevent
            @mousedown.prevent
            @click="handleRelease(event)"
          >
            {{ t("chat.queue.queued") }}
          </button>
          <button
            v-if="event.source === 'user' && event.queueMode !== 'guided'"
            data-queue-recall
            class="btn btn-ghost btn-xs shrink-0 whitespace-nowrap text-base-content/45 hover:bg-error/10 hover:text-error"
            :disabled="actionsDisabled"
            :title="t('chat.queue.recallToInput')"
            @pointerdown.prevent
            @mousedown.prevent
            @click="handleRecall(event)"
          >
            {{ t("chat.queue.recall") }}
          </button>
        </div>
      </TransitionGroup>
    </OverlayScrollArea>
  </div>
</template>

<style scoped>
.input-panel-queue-move-move {
  transition: transform 0.3s ease-in-out;
}
</style>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import type { ChatQueueEvent } from "../../composables/use-chat-queue";

const props = withDefaults(
  defineProps<{
    queueEvents?: ChatQueueEvent[];
    userPersonaName?: string;
    /** 外部智能体会话：撤回/引导都由外部智能体那边决定，PAI 队列不提供这两个动作 */
    actionsDisabled?: boolean;
  }>(),
  {
    queueEvents: () => [],
    userPersonaName: "",
    actionsDisabled: false,
  },
);

const emit = defineEmits<{
  (e: "recallToInput", event: ChatQueueEvent): void;
  (e: "markGuided", eventId: string): void;
  (e: "setHeld", payload: { eventId: string; held: boolean }): void;
  (e: "moveQueueEvent", payload: { eventId: string; beforeEventId: string | null }): void;
}>();

const { t } = useI18n();

/** 折叠态：只影响本组件视图，队列在后端照常排队，不落盘。 */
const isCollapsed = ref(false);

/** 正在拖的行 id；空串表示没有拖拽在进行。只驱动视觉反馈，不参与顺序计算。 */
const draggingEventId = ref("");
/** 当前落点：目标行 + 落在它上沿（放到它之前）还是下沿（放到它之后）。 */
const dropTarget = ref<{ eventId: string; edge: "before" | "after" } | null>(null);

/**
 * 队列可视顺序即优先级：引导置顶（立刻），其余未挂起按创建时间正常排，挂起沉底。
 * 沉底只是界面表达——后端认领照样是「跳过 held、取第一个未挂起」，解除后回到创建时间
 * 本该在的位置，不插队头、不留在底部，这条由同档按 createdAt 决定。
 */
function queueDisplayRank(event: ChatQueueEvent): number {
  if (event.queueMode === "guided") return 0;
  if (event.held) return 2;
  return 1;
}

const orderedQueueEvents = computed(() => {
  const events = Array.isArray(props.queueEvents) ? [...props.queueEvents] : [];
  const timeOf = (event: ChatQueueEvent): number => {
    const parsed = Date.parse(String(event.createdAt || ""));
    return Number.isFinite(parsed) ? parsed : 0;
  };
  return events.sort((a, b) => {
    const rankA = queueDisplayRank(a);
    const rankB = queueDisplayRank(b);
    if (rankA !== rankB) return rankA - rankB;
    return timeOf(a) - timeOf(b);
  });
});

const firstQueueEvent = computed(() => orderedQueueEvents.value[0] as ChatQueueEvent);
const heldQueueEvents = computed(() => orderedQueueEvents.value.filter((event) => event.held));
const heldCount = computed(() => heldQueueEvents.value.length);
const waitingCount = computed(() => orderedQueueEvents.value.length - heldCount.value);
const hasWaiting = computed(() => waitingCount.value > 0);

/** 能被「挂起」压住的行：与行内挂起钮同一口径（用户消息、未挂起、非引导行）。 */
const holdableQueueEvents = computed(() =>
  orderedQueueEvents.value.filter(
    (event) => event.source === "user" && !event.held && event.queueMode === "normal",
  ),
);

/** 只要还有一行能挂、或还有一行挂着，这个批量开关就该在；外部会话禁用时不给。 */
const canToggleAll = computed(
  () => !props.actionsDisabled && (holdableQueueEvents.value.length > 0 || heldCount.value > 0),
);

const toggleAllText = computed(() =>
  holdableQueueEvents.value.length > 0 ? t("chat.queue.holdAll") : t("chat.queue.releaseAll"),
);

const queueTitleText = computed(() => {
  if (heldCount.value > 0) {
    return t("chat.queue.titleSplit", { waiting: waitingCount.value, held: heldCount.value });
  }
  return t("chat.queue.title", { count: orderedQueueEvents.value.length });
});

const collapsedHintText = computed(() => {
  const total = orderedQueueEvents.value.length;
  return total <= 1 ? t("chat.queue.collapsedHintOne") : t("chat.queue.collapsedHint", { count: total });
});

/** 队列清空后折叠态自动复位：下一批进来时别默认缩在摘要里让人找不到。 */
watch(
  () => orderedQueueEvents.value.length,
  (length) => {
    if (length === 0) isCollapsed.value = false;
  },
);

function toggleCollapsed(): void {
  isCollapsed.value = !isCollapsed.value;
}

function expandQueue(): void {
  isCollapsed.value = false;
}

/**
 * 全部挂起 = 把当前每一行可挂起的行逐条走既有 setHeld(true)；
 * 已全部没有可挂起行时，改为把每一行挂起行逐条 setHeld(false)。
 * 不新开批量命令：后端仍是一条一条拒/收，拒绝文案经 heldActionError 照常摊出来。
 */
function handleToggleAll(): void {
  if (props.actionsDisabled) return;
  if (holdableQueueEvents.value.length > 0) {
    for (const event of holdableQueueEvents.value) {
      emit("setHeld", { eventId: event.id, held: true });
    }
    return;
  }
  for (const event of heldQueueEvents.value) {
    emit("setHeld", { eventId: event.id, held: false });
  }
}

function handleGuide(event: ChatQueueEvent): void {
  if (event.queueMode === "guided") return;
  emit("markGuided", event.id);
}

function handleHold(event: ChatQueueEvent): void {
  emit("setHeld", { eventId: event.id, held: true });
}

function handleRelease(event: ChatQueueEvent): void {
  emit("setHeld", { eventId: event.id, held: false });
}

function handleRecall(event: ChatQueueEvent): void {
  emit("recallToInput", event);
}

/**
 * 段内可移动行：用户 + 普通 + 未挂起，与后端 queue_event_is_movable 同一口径。
 * 外部智能体会话（actionsDisabled）里队列由对方决定，不给调序。
 */
function canReorderQueueEvent(event?: ChatQueueEvent): boolean {
  return !!event
    && !props.actionsDisabled
    && event.source === "user"
    && event.queueMode === "normal"
    && !event.held;
}

/** 落点上/下边线：用 inset shadow 画，不占布局高度，不会让行跳动。 */
function dropLineClass(event: ChatQueueEvent): string {
  const target = dropTarget.value;
  if (!target || target.eventId !== event.id) return "";
  return target.edge === "before"
    ? "shadow-[inset_0_2px_0_var(--color-primary)]"
    : "shadow-[inset_0_-2px_0_var(--color-primary)]";
}

/** 从 index 之后找第一条可移动行 id；没有则是段尾（null）。 */
function movableIdAfter(index: number): string | null {
  const rows = orderedQueueEvents.value;
  for (let cursor = index + 1; cursor < rows.length; cursor += 1) {
    if (canReorderQueueEvent(rows[cursor])) return rows[cursor].id;
  }
  return null;
}

/** 拖拽中在段内找下一条可移动行；没有则是段尾（beforeEventId = null）。 */
function nextMovableEventId(eventId: string): string | null {
  const index = orderedQueueEvents.value.findIndex((row) => row.id === eventId);
  return index < 0 ? null : movableIdAfter(index);
}

/** 落点解析成命令参数：上沿＝放到该行之前；下沿＝放到下一条可移动行之前（无则段尾）。 */
function resolveBeforeEventId(target: ChatQueueEvent, edge: "before" | "after"): string | null {
  if (edge === "before") return target.id;
  const index = orderedQueueEvents.value.findIndex((row) => row.id === target.id);
  return index < 0 ? null : movableIdAfter(index);
}

function resetDragState(): void {
  draggingEventId.value = "";
  dropTarget.value = null;
}

function handleDragStart(event: ChatQueueEvent, native: DragEvent): void {
  if (!canReorderQueueEvent(event)) {
    native.preventDefault();
    return;
  }
  draggingEventId.value = event.id;
  dropTarget.value = null;
  if (native.dataTransfer) {
    native.dataTransfer.effectAllowed = "move";
    native.dataTransfer.setData("text/plain", event.id);
  }
}

function handleDragEnd(): void {
  resetDragState();
}

/** 只有「拖的是段内行、落点也是段内行、且不是自己」才接住 dragover，其余一律不认。 */
function handleRowDragOver(event: ChatQueueEvent, native: DragEvent): void {
  const dragging = draggingEventId.value;
  if (!dragging || dragging === event.id || !canReorderQueueEvent(event)) {
    if (dropTarget.value?.eventId === event.id) dropTarget.value = null;
    return;
  }
  native.preventDefault();
  if (native.dataTransfer) native.dataTransfer.dropEffect = "move";
  const row = native.currentTarget as HTMLElement | null;
  const rect = row?.getBoundingClientRect?.();
  const edge: "before" | "after" = rect && native.clientY > rect.top + rect.height / 2 ? "after" : "before";
  dropTarget.value = { eventId: event.id, edge };
}

function handleRowDragLeave(event: ChatQueueEvent, native: DragEvent): void {
  const related = native.relatedTarget as Node | null;
  const row = native.currentTarget as Node | null;
  if (related && row && row.contains(related)) return;
  if (dropTarget.value?.eventId === event.id) dropTarget.value = null;
}

/**
 * 落点触发调序：把被拖行移到 beforeEventId 之前（null＝本段末尾）。
 * 顺序没变的落点直接吞掉，不发命令、不指望后端空转一次广播。
 */
function handleRowDrop(event: ChatQueueEvent, native: DragEvent): void {
  native.preventDefault();
  const target = dropTarget.value;
  const dragging = draggingEventId.value;
  resetDragState();
  if (!target || !dragging || target.eventId !== event.id) return;
  const beforeEventId = resolveBeforeEventId(event, target.edge);
  if (beforeEventId === dragging) return;
  if ((beforeEventId ?? null) === nextMovableEventId(dragging)) return;
  emit("moveQueueEvent", { eventId: dragging, beforeEventId });
}

/** 上移钮只在「上一行也在段内」时出现：首行、上邻是引导/挂起/提醒/远程都不出现。 */
function canMoveUp(event: ChatQueueEvent, queueIndex: number): boolean {
  if (queueIndex <= 0 || !canReorderQueueEvent(event)) return false;
  return canReorderQueueEvent(orderedQueueEvents.value[queueIndex - 1]);
}

/** 上移一位 = 移到前一条之前，与拖到上一行上沿等价。 */
function handleMoveUp(event: ChatQueueEvent, queueIndex: number): void {
  if (!canMoveUp(event, queueIndex)) return;
  const previous = orderedQueueEvents.value[queueIndex - 1];
  if (!previous) return;
  emit("moveQueueEvent", { eventId: event.id, beforeEventId: previous.id });
}

/** 引导钮主操作样式：蓝边蓝字，hover 反转实心；已在引导时只剩弱化的禁用态。 */
function guideButtonClass(event: ChatQueueEvent): string {
  if (event.queueMode === "guided") {
    return "border border-primary/40 bg-transparent text-primary/70 opacity-70";
  }
  return "border border-primary/60 bg-transparent text-primary hover:bg-primary hover:text-primary-content";
}

function sourceBadgeClass(source: string): string {
  switch (source) {
    case "user": return "badge-primary";
    case "task": return "badge-info";
    case "delegate": return "badge-secondary";
    case "system": return "badge-neutral";
    case "remote_im": return "badge-accent";
    default: return "badge-neutral";
  }
}

function sourceText(source: string): string {
  switch (source) {
    case "user":
      return String(props.userPersonaName || "").trim() || t("archives.roleUser");
    case "task":
      return t("chat.queue.sourceTask");
    case "delegate":
      return t("chat.queue.sourceDelegate");
    case "system":
      return t("chat.queue.sourceSystem");
    case "remote_im":
      return t("chat.queue.sourceRemoteIm");
    default:
      return source;
  }
}
</script>
