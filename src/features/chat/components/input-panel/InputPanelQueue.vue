<template>
  <!-- 队列列表：纯露头内容，无展开动画，显隐由双层卡 extraVisible 统一控制，人格名在前、引导置顶、留中沉底 -->
  <TransitionGroup
    v-if="orderedQueueEvents.length > 0"
    name="input-panel-queue-move"
    tag="div"
    class="flex flex-col"
  >
    <div
      v-for="event in orderedQueueEvents"
      :key="event.id"
      class="flex items-center gap-2 px-2 py-1 text-xs"
    >
      <span
        class="badge badge-xs shrink-0"
        :class="{
          'badge-primary': event.source === 'user',
          'badge-info': event.source === 'task',
          'badge-secondary': event.source === 'delegate',
          'badge-neutral': event.source === 'system',
          'badge-accent': event.source === 'remote_im',
        }"
      >
        {{ sourceText(event.source) }}
      </span>
      <!-- 留中徽章：压住不发，且整行沉到队列底部（见 orderedQueueEvents），不混在正常排队里 -->
      <span
        v-if="event.held"
        data-queue-held-badge
        class="badge badge-xs badge-warning shrink-0"
      >
        {{ t("chat.queue.held") }}
      </span>
      <span data-queue-preview class="flex-1 truncate opacity-80">{{ event.messagePreview }}</span>
      <button
        v-if="event.source === 'user' && event.queueMode !== 'guided'"
        data-queue-recall
        class="btn btn-ghost btn-xs btn-square shrink-0"
        :disabled="actionsDisabled"
        :title="t('chat.queue.recallToInput')"
        @pointerdown.prevent
        @mousedown.prevent
        @click="$emit('recallToInput', event)"
      >
        <AppIcon name="undo" class="h-3 w-3" />
      </button>
      <button
        v-if="event.source === 'user' && !event.held"
        data-queue-guide
        class="btn btn-ghost btn-xs shrink-0"
        :class="event.queueMode === 'guided' ? 'pointer-events-none text-primary' : ''"
        :title="event.queueMode === 'guided' ? t('chat.queue.guiding') : t('chat.queue.guide')"
        :disabled="event.queueMode === 'guided'"
        @pointerdown.prevent
        @mousedown.prevent
        @click="event.queueMode === 'guided' ? undefined : $emit('markGuided', event.id)"
      >
        {{ event.queueMode === "guided" ? t("chat.queue.guiding") : t("chat.queue.guide") }}
      </button>
      <!--
        留中与引导互斥：普通行可选引导或留中；留中行藏起引导钮只剩解除；引导行不给留中钮。
        留中钮是暂停图标钮（与撤回 undo 同规格），文案只进 title / tooltip，不铺字面挤这一行。
        只对用户自己的消息开放，远程联系人等来源没有入口。后端还会再拒一遍非法组合。
      -->
      <button
        v-if="event.source === 'user' && !event.held && event.queueMode === 'normal'"
        data-queue-hold
        class="btn btn-ghost btn-xs btn-square shrink-0"
        :disabled="actionsDisabled"
        :title="t('chat.queue.hold')"
        @pointerdown.prevent
        @mousedown.prevent
        @click="$emit('setHeld', { eventId: event.id, held: true })"
      >
        <AppIcon name="pause" class="h-3 w-3" />
      </button>
      <button
        v-if="event.source === 'user' && event.held"
        data-queue-release-held
        class="btn btn-ghost btn-xs shrink-0"
        :disabled="actionsDisabled"
        :title="t('chat.queue.releaseHold')"
        @pointerdown.prevent
        @mousedown.prevent
        @click="$emit('setHeld', { eventId: event.id, held: false })"
      >
        {{ t("chat.queue.releaseHold") }}
      </button>
    </div>
  </TransitionGroup>
</template>

<style scoped>
.input-panel-queue-move-move {
  transition: transform 0.3s ease-in-out;
}
</style>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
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

defineEmits<{
  (e: "recallToInput", event: ChatQueueEvent): void;
  (e: "markGuided", eventId: string): void;
  (e: "setHeld", payload: { eventId: string; held: boolean }): void;
}>();

const { t } = useI18n();

/**
 * 队列可视顺序即优先级：引导置顶（立刻），其余未留中按创建时间正常排，留中沉底。
 * 沉底只是界面表达——后端认领照样是「跳过 held、取第一个未留中」，解除后回到创建时间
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
