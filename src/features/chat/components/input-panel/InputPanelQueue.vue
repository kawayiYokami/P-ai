<template>
  <!-- 队列列表：纯露头内容，无展开动画，显隐由双层卡 extraVisible 统一控制，人格名在前、引导置顶、挂起沉底 -->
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
      <span data-queue-preview class="flex-1 truncate opacity-80">{{ event.messagePreview }}</span>
      <button
        v-if="event.source === 'user' && event.queueMode !== 'guided'"
        data-queue-recall
        class="btn btn-ghost btn-xs shrink-0 whitespace-nowrap"
        :disabled="actionsDisabled"
        :title="t('chat.queue.recallToInput')"
        @pointerdown.prevent
        @mousedown.prevent
        @click="$emit('recallToInput', event)"
      >
        {{ t("chat.queue.recall") }}
      </button>
      <button
        v-if="event.source === 'user'"
        data-queue-guide
        class="btn btn-ghost btn-xs shrink-0 whitespace-nowrap"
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
        普通行点「挂起」压住这一条，挂起行点「排队」解除挂起回正常批。
        引导钮三态都在（挂起行点了就是立刻插队引导），引导行只剩「引导中」禁用钮、不给挂起/排队。
        只对用户自己的消息开放，远程联系人等来源没有入口。后端还会再拒一遍非法组合。
      -->
      <button
        v-if="event.source === 'user' && !event.held && event.queueMode === 'normal'"
        data-queue-hold
        class="btn btn-ghost btn-xs shrink-0 whitespace-nowrap"
        :disabled="actionsDisabled"
        :title="t('chat.queue.hold')"
        @pointerdown.prevent
        @mousedown.prevent
        @click="$emit('setHeld', { eventId: event.id, held: true })"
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
        @click="$emit('setHeld', { eventId: event.id, held: false })"
      >
        {{ t("chat.queue.queued") }}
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
