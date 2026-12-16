<template>
  <div class="text-xs text-base-content/65">
    <template v-if="hasProgress">
      <template v-if="startedLabel">
        <span>{{ startedLabel }}</span>
        <span class="mx-1">·</span>
      </template>
      <span>{{ elapsedText }}</span>
      <span class="mx-1">·</span>
      <span>{{ t("chat.delegateStatus.steps", { count: requestCount }) }}</span>
      <span class="mx-1">·</span>
      <span>{{ tokenText }}</span>
      <template v-if="lastToolName">
        <span class="mx-1">·</span>
        <span>{{ lastToolName }}</span>
      </template>
    </template>
    <span v-else>{{ text || "--" }}</span>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const props = defineProps<{
  elapsedMs?: number;
  requestCount?: number;
  tokenCount?: number;
  lastToolName?: string;
  text?: string;
  running?: boolean;
  startedLabel?: string;
}>();

const elapsedText = computed(() => formatElapsedMs(props.elapsedMs ?? 0));
const requestCount = computed(() => props.requestCount ?? 0);
const tokenText = computed(() => formatTokenK(props.tokenCount ?? 0));
const hasProgress = computed(() => props.running || props.elapsedMs != null || props.requestCount != null || props.tokenCount != null);

function formatTokenK(value: number) {
  if (!Number.isFinite(value) || value <= 0) return "0K";
  const k = value / 1000;
  if (k < 10) return `${k.toFixed(1)}K`;
  return `${Math.round(k)}K`;
}

function formatElapsedMs(value: number) {
  if (!Number.isFinite(value) || value <= 0) return t("chat.delegateStatus.durationZero");
  const totalSeconds = Math.floor(value / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  if (hours > 0) return t("chat.delegateStatus.durationHoursMinutes", { hours, minutes });
  if (minutes > 0) return t("chat.delegateStatus.durationMinutesSeconds", { minutes, seconds });
  return t("chat.delegateStatus.durationSeconds", { seconds });
}
</script>
