<template>
  <CardShell
    class="group"
    :col-span="colSpan"
    :row-span="rowSpan"
    tone="success"
    icon="clock"
    :label="t('chat.homePanel.timerLabel')"
    interactive
    @select="emit('open')"
  >
    <template #trailing>
      <span class="ml-auto relative flex size-2 shrink-0 items-center justify-center" :title="nextRunTitle || t('chat.homePanel.timerLabel')">
        <span class="absolute inline-flex size-full animate-ping rounded-full bg-warning/75 opacity-75" />
        <span class="relative inline-flex size-1.5 rounded-full bg-warning" />
      </span>
    </template>

    <div class="my-auto min-w-0 py-1">
      <span class="line-clamp-3 text-xs leading-relaxed text-base-content/85" :title="heading">{{ heading }}</span>
    </div>

    <div class="mt-auto flex min-w-0 items-center justify-between gap-2 border-t border-base-content/5 pt-1.5 text-caption text-base-content/50">
      <span
        v-if="nextRunText"
        class="ecall-home-num inline-flex min-w-0 items-center gap-1 text-base-content/65"
        :title="nextRunTitle"
      >
        <AppIcon name="clock" class="size-3 shrink-0 text-base-content/45" aria-hidden="true" />
        <span class="truncate">{{ nextRunText }}</span>
      </span>
      <AppIcon
        name="arrow-up-right"
        class="ml-auto size-3.5 shrink-0 text-base-content/45 transition-transform duration-150 group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-base-content/75"
        aria-hidden="true"
      />
    </div>
  </CardShell>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import CardShell from "./CardShell.vue";
import { formatTimerTime, type TimerEntry } from "../../utils/timer-entry";

const props = withDefaults(defineProps<{
  timer: TimerEntry;
  /** 由容器统一驱动的时钟，避免每张卡片各起一个定时器 */
  nowMs?: number;
  /** 占几列：宿主 ChatHomePanel 算好下发 */
  colSpan?: number;
  /** 占几行：宿主 ChatHomePanel 算好下发 */
  rowSpan?: number;
}>(), {
  nowMs: 0,
  colSpan: 1,
  rowSpan: 1,
});

const emit = defineEmits<{
  (e: "open"): void;
}>();

const { t } = useI18n();

const heading = computed(() => String(props.timer.message || "").trim() || t("chat.timerSidebar.empty"));

const nextRunText = computed(() => {
  const targetMs = Date.parse(String(props.timer.nextRunAt || "").trim());
  const nowMs = Number(props.nowMs || 0);
  if (!Number.isFinite(targetMs) || targetMs <= 0 || !nowMs) return "";
  const minutes = Math.max(1, Math.floor((targetMs - nowMs) / 60000));
  if (minutes < 60) return t("chat.toolReview.overviewNextRunMinutes", { n: minutes });
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return t("chat.toolReview.overviewNextRunHours", { n: hours });
  return t("chat.toolReview.overviewNextRunDays", { n: Math.floor(hours / 24) });
});

const nextRunTitle = computed(() => formatTimerTime(props.timer.nextRunAt));
</script>

<style scoped>
.ecall-home-num {
  font-variant-numeric: tabular-nums;
}
</style>
