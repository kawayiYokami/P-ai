<template>
  <div class="flex w-[19.5rem] max-w-full flex-col gap-2 px-3.5 py-3">
    <div class="flex items-center gap-2">
      <span class="size-[7px] shrink-0 rounded-full" :class="stateDotClass" aria-hidden="true"></span>
      <span class="min-w-0 flex-1 truncate text-[13px] font-semibold">{{ title }}</span>
      <span v-if="stateLabel" class="shrink-0 text-[11px] text-base-content/60">{{ stateLabel }}</span>
    </div>

    <div
      v-for="(fact, index) in facts"
      :key="index"
      class="flex items-baseline gap-2 text-xs"
    >
      <span v-if="fact.label" class="shrink-0 text-base-content/40">{{ fact.label }}</span>
      <span
        class="min-w-0 break-all text-base-content/60"
        :class="{ 'font-mono text-[11.5px]': fact.mono }"
      >{{ fact.value }}</span>
    </div>

    <div v-if="issue" class="flex items-baseline gap-1.5 text-xs">
      <span v-if="issue.number" class="shrink-0 font-semibold tabular-nums text-base-content/55">{{ issue.number }}</span>
      <span class="min-w-0 text-base-content/60">{{ issue.title }}</span>
    </div>

    <template v-if="todos.length > 0">
      <div class="my-px h-px bg-base-300"></div>
      <div class="flex items-center gap-2.5 text-xs text-base-content/60">
        <span>{{ t("common.todo") }} <b class="font-semibold tabular-nums text-base-content">{{ doneCount }}/{{ todos.length }}</b></span>
        <span class="h-[3px] flex-1 overflow-hidden rounded-full bg-base-300">
          <i class="block h-full rounded-full bg-base-content/40 transition-[width] duration-200" :style="{ width: `${donePercent}%` }"></i>
        </span>
      </div>
      <ul class="flex flex-col gap-1.5">
        <li
          v-for="(item, index) in todos"
          :key="index"
          class="grid grid-cols-[14px_minmax(0,1fr)] items-start gap-2 text-xs leading-snug"
        >
          <span
            v-if="item.status === 'in_progress'"
            class="mt-0.5 size-3.5 shrink-0 animate-spin rounded-full border-2 border-base-content/20 border-t-base-content/70"
            aria-hidden="true"
          ></span>
          <span
            v-else-if="item.status === 'completed'"
            class="mt-0.5 flex size-3.5 shrink-0 items-center justify-center rounded-full bg-base-content/20 text-base-content/60"
            aria-hidden="true"
          >
            <AppIcon name="check" class="size-2.5" :stroke-width="2.5" />
          </span>
          <span
            v-else
            class="mt-0.5 size-3.5 shrink-0 rounded-full border-[1.5px] border-base-content/40"
            aria-hidden="true"
          ></span>
          <span :class="todoTextClass(item)">{{ item.content }}</span>
        </li>
      </ul>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "./AppIcon.vue";
import type { ChatTodoItem } from "../../../types/app";

/**
 * 悬浮情报卡：队员磁贴与委托行共用同一张卡。
 * 调用方按自己拿得到的字段传值，缺的字段不占行——队员有模型与待办，
 * 委托有耗时与调用步数，视觉骨架与状态口径保持一致。
 */
type IntelCardState = "busy" | "idle" | "error";

type IntelCardFact = {
  /** 留空则整行只显示 value，用于「用时 1分」这种已经拼好的整句 */
  label?: string;
  value: string;
  mono?: boolean;
};

type IntelCardIssue = {
  /** 已经带前缀的编号文本，如 `#5`；没有编号时省略 */
  number?: string;
  title: string;
};

const props = withDefaults(defineProps<{
  title: string;
  state?: IntelCardState;
  stateLabel?: string;
  facts?: IntelCardFact[];
  issue?: IntelCardIssue | null;
  todos?: ChatTodoItem[];
}>(), {
  state: "idle",
  stateLabel: "",
  facts: () => [],
  issue: null,
  todos: () => [],
});

const { t } = useI18n();

/** 状态点走灰阶：忙碌最深、空闲最浅，只有出错留一点语义色 */
const STATE_DOT_CLASS: Record<IntelCardState, string> = {
  busy: "bg-base-content/70",
  idle: "bg-base-content/25",
  error: "bg-error/70",
};

const stateDotClass = computed(() => STATE_DOT_CLASS[props.state] || STATE_DOT_CLASS.idle);

const doneCount = computed(() => props.todos.filter((item) => item.status === "completed").length);

const donePercent = computed(() => (
  props.todos.length > 0 ? Math.round((doneCount.value / props.todos.length) * 100) : 0
));

function todoTextClass(item: ChatTodoItem): string {
  if (item.status === "in_progress") return "font-medium text-base-content";
  if (item.status === "completed") return "text-base-content/40 line-through";
  return "text-base-content/60";
}
</script>
