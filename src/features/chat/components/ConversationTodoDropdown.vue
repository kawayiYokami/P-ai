<template>
  <div
    v-if="hasActiveOrPendingTodo"
    class="ecall-message-card ecall-todo-card rounded-xl border border-base-300/80 bg-base-100/90 p-4 shadow-xs"
    data-selection-ignore="true"
    :aria-label="t('common.todo')"
  >
    <div class="flex items-center justify-between gap-3">
      <span class="text-sm font-medium text-base-content">{{ t("common.todo") }}</span>
      <span class="text-xs tabular-nums text-base-content/55">{{ completedCount }}/{{ todos.length }}</span>
    </div>
    <ul class="mt-2.5 flex flex-col gap-1.5">
      <li
        v-for="(item, index) in todos"
        :key="`${item.status}-${index}-${item.content}`"
        class="flex items-start gap-2.5"
        :title="item.content"
      >
        <span
          class="mt-1 grid size-4 shrink-0 place-items-center"
          aria-hidden="true"
        >
          <AppIcon
            v-if="item.status === 'completed'"
            name="check-circle-02"
            class="ecall-todo-check size-4 text-success"
          />
          <span
            v-else-if="item.status === 'in_progress'"
            class="ecall-todo-loading loading loading-spinner loading-xs text-primary"
          ></span>
          <AppIcon
            v-else
            name="circle-dashed"
            class="ecall-todo-pending size-4 text-base-content/40"
          />
        </span>
        <span
          class="min-w-0 flex-1 wrap-break-word text-sm leading-6"
          :class="todoTextClass(item.status)"
        >{{ item.content }}</span>
      </li>
    </ul>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";

export interface NormalizedTodo {
  content: string;
  status: "pending" | "in_progress" | "completed";
}

const props = defineProps<{
  todos: ReadonlyArray<NormalizedTodo>;
}>();

const { t } = useI18n();

const hasActiveOrPendingTodo = computed(() =>
  props.todos.some((item) => item.status === "pending" || item.status === "in_progress"),
);

const completedCount = computed(() => props.todos.filter((item) => item.status === "completed").length);

function todoTextClass(status: NormalizedTodo["status"]): string {
  if (status === "completed") return "text-base-content/50 line-through";
  if (status === "in_progress") return "text-base-content font-medium";
  return "text-base-content/70";
}
</script>
