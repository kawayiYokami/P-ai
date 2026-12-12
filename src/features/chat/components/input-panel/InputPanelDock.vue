<template>
  <!-- 输入面板独立底座：直接套双层卡，底卡包面卡永远两层，队列为露头、输入为面卡，手机桌面共用单布局 -->
  <DoubleDeckCard :extra-visible="hasExtra" :is-rounded="!!isRounded" :bg="dockBg">
    <template #extra>
      <!-- 留中被后端拒绝时原文摊在队列上方一行：一次点击一条，不弹窗；下次 setHeld 时清掉 -->
      <div
        v-if="heldActionError"
        class="mx-2 mt-1 rounded bg-error/10 px-2 py-1 text-xs text-error"
        role="alert"
      >{{ heldActionError }}</div>
      <InputPanelQueue
        :queue-events="queueEvents"
        :user-persona-name="userPersonaName"
        :executor-name="queueExecutorName"
        :session-state="queueSessionState"
        :actions-disabled="queueActionsDisabled"
        @recall-to-input="emit('recallToInput', $event)"
        @mark-guided="emit('markGuided', $event)"
        @set-held="emit('setHeld', $event)"
        @move-queue-event="emit('moveQueueEvent', $event)"
      />
      <div v-if="deckExtraVisible" :class="{ 'border-t border-base-300': hasQueue }">
        <slot name="deck-extra" />
      </div>
    </template>
    <template #main>
      <div v-if="$slots.attachments">
        <slot name="attachments" />
      </div>
      <slot name="deck-top" />
      <div>
        <slot name="body" />
      </div>
      <div class="mt-2 pt-0">
        <slot name="footer" />
      </div>
    </template>
  </DoubleDeckCard>
</template>

<script setup lang="ts">
import { computed } from "vue";
import DoubleDeckCard from "./DoubleDeckCard.vue";
import InputPanelQueue from "./InputPanelQueue.vue";
import type { ChatQueueEvent, MainSessionState } from "../../composables/use-chat-queue";

const props = withDefaults(defineProps<{
  queueEvents?: ChatQueueEvent[];
  userPersonaName?: string;
  queueVisible?: boolean;
  deckExtraVisible?: boolean;
  isRounded?: boolean;
  dockBg?: "base-100" | "base-200" | "base-300" | "chat-surface";
  /** 队列副标题的执行者名（前台人格名）与主会话状态：都为空/idle 时副标题不渲染 */
  queueExecutorName?: string;
  queueSessionState?: MainSessionState;
  /** 外部智能体会话：队列上的撤回与引导都不适用 */
  queueActionsDisabled?: boolean;
  /** 留中被后端拒绝的原文：非空时在队列上方显示一行 */
  heldActionError?: string;
}>(), {
  queueEvents: () => [],
  userPersonaName: "",
  queueVisible: true,
  deckExtraVisible: false,
  isRounded: false,
  dockBg: "base-200",
  queueExecutorName: "",
  queueSessionState: "idle",
  queueActionsDisabled: false,
  heldActionError: "",
});

/** 有队列露头时，建议条与队列之间才需要分割线 */
const hasQueue = computed(
  () => !!props.queueVisible && (props.queueEvents?.length ?? 0) > 0,
);

/** 露头显隐：底座内容为空时只见底卡包面卡，有队列或额外露头内容时露头在面卡上方 */
const hasExtra = computed(() => hasQueue.value || !!props.deckExtraVisible);

const emit = defineEmits<{
  (e: "recallToInput", event: ChatQueueEvent): void;
  (e: "markGuided", eventId: string): void;
  (e: "setHeld", payload: { eventId: string; held: boolean }): void;
  (e: "moveQueueEvent", payload: { eventId: string; beforeEventId: string | null }): void;
}>();
</script>
