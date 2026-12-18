<template>
  <!--
    队列露头内容：外层这张卡去掉底色和圆角，直接落在输入区那张卡里；
    里面每条是「轨道」，保留自己的白底、圆角与描边，行间留缝。
    显隐仍由 InputPanelDock 的 hasExtra 按双层卡统一控制，本组件只管「有队列时这一截长什么样」。
    行前 #n 按 orderedQueueEvents 的可视顺序渲染（即发送优先级），不另算一份顺序。
  -->
  <div v-if="orderedQueueEvents.length > 0" class="px-1 pb-1">
    <div class="@container px-2 py-1.5" data-queue-card>
      <OverlayScrollArea scroller-class="max-h-[178px]">
        <TransitionGroup
          name="input-panel-queue-move"
          tag="div"
          class="flex flex-col gap-1.5 px-0.5 pt-0.5"
        >
          <div
            v-for="(event, queueIndex) in orderedQueueEvents"
            :key="event.id"
            class="flex items-center gap-1.5 rounded-xl border border-base-200 bg-base-100 px-2.5 py-2 text-xs transition-colors"
            :class="draggingId === event.id ? 'opacity-50' : ''"
            :data-queue-row="event.id"
            :draggable="canReorderQueueEvent(event)"
            @dragstart="handleRowDragStart(event, $event)"
            @dragover.prevent="handleRowDragOver(event, $event)"
            @drop.prevent="handleRowDrop(event, $event)"
            @dragend="handleRowDragEnd"
          >
            <!-- 把手：拖它调整顺序；只有段内可移动的行才给，别让引导/挂起行看起来能拖 -->
            <span
              v-if="canReorderQueueEvent(event)"
              data-queue-drag-handle
              class="shrink-0 cursor-grab text-base-content/40 transition-colors hover:text-base-content/70 active:cursor-grabbing"
              :title="t('chat.queue.dragToReorder')"
            >
              <AppIcon name="grip" class="size-3.5" />
            </span>
            <!-- 序号：浅灰底小圆角方块 -->
            <span
              data-queue-index
              class="shrink-0 rounded-md bg-base-200 px-1.5 py-0.5 font-mono text-caption font-medium tabular-nums text-base-content"
            >#{{ queueIndex + 1 }}</span>
            <span
              class="badge badge-sm shrink-0 rounded-full"
              :class="sourceBadgeClass(event.source)"
            >
              {{ sourceText(event.source) }}
            </span>
            <span
              data-queue-preview
              class="min-w-0 flex-1 truncate"
              :class="event.held ? 'line-through decoration-base-content/30' : 'text-base-content'"
              :title="queuePreviewTitle(event)"
            ><InlineMarkdownText :text="queuePreviewText(event)" /></span>
            <!--
              操作三级（样板口径：都是「图标 + 文字」的胶囊，主次靠颜色与边框，不用实心重底）：
              从左到右：撤回 → 挂起/排队 → 引导（最弱的在最左，主操作压在最右）。
              - 引导＝主操作：白底 + 蓝边 + 蓝字 + 闪电，hover 反转实心；引导行只剩禁用的「引导中」。
              - 挂起/排队＝状态操作：双竖线（解除时换播放三角）+ 灰字，平静的次级按钮。
              - 撤回＝最弱：回旋箭头 + 灰字，hover 才转玫红。
              挂起行整行置灰加删除线，撤回/引导仍可用（点了就是立刻插队引导）。
              三个按钮都作用于「本地还没投递出去的那条消息」：撤回把它退回输入框、
              挂起把它压住不发，与谁在跑这一轮无关，所以不随外部智能体会话禁用——
              那里禁用的只有调序（顺序由对方决定）。
            -->
            <button
              v-if="event.source === 'user' && event.queueMode !== 'guided'"
              data-queue-recall
              type="button"
              class="btn btn-xs shrink-0 gap-1 whitespace-nowrap border border-transparent bg-transparent text-base-content/60 hover:bg-error/10 hover:text-error"
              :title="t('chat.queue.recallToInput')"
              :aria-label="t('chat.queue.recall')"
              @pointerdown.prevent
              @mousedown.prevent
              @click="handleRecall(event)"
            >
              <AppIcon name="undo" class="size-3.5" />
              <span class="hidden @min-[430px]:inline">{{ t("chat.queue.recall") }}</span>
            </button>
            <button
              v-if="event.source === 'user' && !event.held && event.queueMode === 'normal'"
              data-queue-hold
              type="button"
              class="btn btn-xs shrink-0 gap-1 whitespace-nowrap border border-transparent bg-transparent text-base-content hover:bg-base-content/5 hover:text-base-content"
              :title="t('chat.queue.hold')"
              :aria-label="t('chat.queue.hold')"
              @pointerdown.prevent
              @mousedown.prevent
              @click="handleHold(event)"
            >
              <AppIcon name="pause" class="size-3.5" />
              <span class="hidden @min-[430px]:inline">{{ t("chat.queue.hold") }}</span>
            </button>
            <button
              v-if="event.source === 'user' && event.held"
              data-queue-play
              type="button"
              class="btn btn-xs shrink-0 gap-1 whitespace-nowrap border border-transparent bg-transparent text-base-content hover:bg-primary/10 hover:text-primary"
              :title="t('chat.queue.releaseHold')"
              :aria-label="t('chat.queue.queued')"
              @pointerdown.prevent
              @mousedown.prevent
              @click="handleRelease(event)"
            >
              <AppIcon name="play" class="size-3.5" />
              <span class="hidden @min-[430px]:inline">{{ t("chat.queue.queued") }}</span>
            </button>
            <button
              v-if="event.source === 'user'"
              data-queue-guide
              type="button"
              class="btn btn-xs shrink-0 gap-1 whitespace-nowrap transition-colors"
              :class="guideButtonClass(event)"
              :title="event.queueMode === 'guided' ? t('chat.queue.guiding') : t('chat.queue.guide')"
              :aria-label="event.queueMode === 'guided' ? t('chat.queue.guiding') : t('chat.queue.guide')"
              :disabled="event.queueMode === 'guided'"
              @pointerdown.prevent
              @mousedown.prevent
              @click="handleGuide(event)"
            >
              <AppIcon name="zap" class="size-3.5" />
              <span class="hidden @min-[430px]:inline">{{ event.queueMode === "guided" ? t("chat.queue.guiding") : t("chat.queue.guide") }}</span>
            </button>
          </div>
        </TransitionGroup>
      </OverlayScrollArea>
    </div>
  </div>
</template>

<style scoped>
.input-panel-queue-move-move {
  transition: transform 0.3s ease-in-out;
}
</style>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import InlineMarkdownText from "../../markdown/InlineMarkdownText.vue";
import type { ChatQueueEvent } from "../../composables/use-chat-queue";
import { normalizePreviewInlineMarkdown, stripPreviewMarkdown } from "../../../../utils/chat-message-semantics";

const props = withDefaults(
  defineProps<{
    queueEvents?: ChatQueueEvent[];
    userPersonaName?: string;
    /** 外部智能体会话：队列顺序由外部智能体那边决定，PAI 只禁调序，撤回/挂起照常 */
    reorderDisabled?: boolean;
  }>(),
  {
    queueEvents: () => [],
    userPersonaName: "",
    reorderDisabled: false,
  },
);

const emit = defineEmits<{
  (e: "recallToInput", event: ChatQueueEvent): void;
  (e: "markGuided", eventId: string): void;
  (e: "setHeld", payload: { eventId: string; held: boolean }): void;
  (e: "moveQueueEvent", payload: { eventId: string; beforeEventId: string | null }): void;
}>();

const { t } = useI18n();

/**
 * 队列可视顺序即优先级：引导置顶（立刻），其余未挂起居中，挂起沉底。
 * 同段之内不再按 createdAt 重排——段内顺序就是后端 pending_queue 的顺序，
 * 拖拽调序改的正是它；前端再排一次会把刚拖好的结果洗回原样。
 */
function queueDisplayRank(event: ChatQueueEvent): number {
  if (event.queueMode === "guided") return 0;
  if (event.held) return 2;
  return 1;
}

const orderedQueueEvents = computed(() => {
  const events = Array.isArray(props.queueEvents) ? [...props.queueEvents] : [];
  // Array#sort 稳定：同 rank 保持快照原序，即后端顺序。
  return events.sort((a, b) => queueDisplayRank(a) - queueDisplayRank(b));
});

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
 * 外部智能会话（reorderDisabled）里顺序由对方决定，只禁调序——
 * 撤回与挂起作用的是本地还没投递的那条消息，照常可用。
 */
function canReorderQueueEvent(event?: ChatQueueEvent): boolean {
  return !!event
    && !props.reorderDisabled
    && event.source === "user"
    && event.queueMode === "normal"
    && !event.held;
}

/** 正在拖的行：只用于拖拽反馈，落点判定一律认事件 id。 */
const draggingId = ref<string | null>(null);

function handleRowDragStart(event: ChatQueueEvent, dragEvent: DragEvent): void {
  if (!canReorderQueueEvent(event)) return;
  draggingId.value = event.id;
  if (dragEvent.dataTransfer) {
    dragEvent.dataTransfer.effectAllowed = "move";
    dragEvent.dataTransfer.setData("text/plain", event.id);
  }
}

function handleRowDragOver(event: ChatQueueEvent, dragEvent: DragEvent): void {
  if (!draggingId.value || draggingId.value === event.id) return;
  if (dragEvent.dataTransfer) dragEvent.dataTransfer.dropEffect = "move";
}

/** 拖到某行上＝插到那一行之前，与后端「移到前一条之前」是同一语义。 */
function handleRowDrop(target: ChatQueueEvent, dragEvent: DragEvent): void {
  const sourceId = draggingId.value || dragEvent.dataTransfer?.getData("text/plain") || "";
  draggingId.value = null;
  if (!sourceId || sourceId === target.id) return;
  const source = orderedQueueEvents.value.find((item) => item.id === sourceId);
  if (!canReorderQueueEvent(source) || !canReorderQueueEvent(target)) return;
  emit("moveQueueEvent", { eventId: sourceId, beforeEventId: target.id });
}

function handleRowDragEnd(): void {
  draggingId.value = null;
}

/** 引导钮主操作样式：白底蓝边蓝字，hover 反转实心；已在引导时只去掉边框强调，字色仍是实色。 */
function guideButtonClass(event: ChatQueueEvent): string {
  if (event.queueMode === "guided") {
    // 已生效：实心主色，与「可点的引导」线框形成明确对比，不是只换一个词
    return "border border-primary bg-primary text-primary-content";
  }
  return "border border-primary/50 bg-base-100 text-primary hover:border-primary hover:bg-primary hover:text-primary-content";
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

function queuePreviewText(event: ChatQueueEvent): string {
  return normalizePreviewInlineMarkdown(event.messagePreview || event.messageText || "");
}

function queuePreviewTitle(event: ChatQueueEvent): string {
  return stripPreviewMarkdown(event.messagePreview || event.messageText || "");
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
