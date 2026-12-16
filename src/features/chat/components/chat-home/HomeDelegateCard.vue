<template>
  <CardShell
    class="group"
    :col-span="colSpan"
    :row-span="rowSpan"
    tone="primary"
    icon="network"
    :label="starterDisplayName"
    interactive
    @select="emit('open')"
  >
    <template #leading>
      <div class="flex min-w-0 flex-1 items-center gap-2">
        <span class="flex size-6 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
          <AppIcon name="call-02" class="size-3.5" aria-hidden="true" />
        </span>
        <img
          v-if="starterAvatarUrl"
          :src="starterAvatarUrl"
          :alt="starterDisplayName"
          :title="starterDisplayName"
          class="size-4 shrink-0 rounded-full object-cover ring-1 ring-base-content/10"
        />
        <span class="truncate text-xs font-medium text-base-content/90" :title="starterDisplayName">
          {{ starterDisplayName }}
        </span>
      </div>
    </template>

    <template #trailing>
      <div class="flex shrink-0 items-center gap-1.5">
        <span v-if="pulsing" class="relative flex size-2 shrink-0 items-center justify-center" :title="t('chat.running')">
          <span class="absolute inline-flex size-full animate-ping rounded-full bg-primary/75 opacity-75" />
          <span class="relative inline-flex size-1.5 rounded-full bg-primary" />
        </span>
        <template v-else>
          <span
            class="inline-flex size-1.5 shrink-0 rounded-full"
            :class="statusDotClass"
            :title="metaLabel || t('chat.ended')"
          />
          <span class="text-xs text-base-content/50" :title="elapsedTitle">
            {{ metaLabel || t("chat.ended") }}
          </span>
        </template>
      </div>
    </template>

    <div class="my-auto min-w-0 py-1">
      <span class="line-clamp-3 text-xs leading-relaxed font-medium text-base-content/85" :title="title">
        {{ title }}
      </span>
    </div>

    <div class="mt-auto flex items-center justify-between gap-2 border-t border-base-content/5 pt-1.5 text-caption text-base-content/50">
      <div class="flex min-w-0 items-center gap-1.5 font-mono">
        <span class="pai-home-num inline-flex shrink-0 items-center gap-1 text-base-content/65" :title="elapsedTitle">
          <AppIcon name="clock" class="size-3 text-base-content/45" aria-hidden="true" />
          <span>{{ elapsedText }}</span>
        </span>
        <template v-if="toolCallCount > 0">
          <span class="shrink-0 text-base-content/30">·</span>
          <span class="inline-flex shrink-0 items-center gap-0.5" :title="t('chat.toolCallCount', { count: toolCallCount })">
            <AppIcon name="wrench" class="size-3 text-base-content/45" aria-hidden="true" />
            <span class="pai-home-num">{{ toolCallCount }}</span>
          </span>
        </template>
        <template v-if="tokenText">
          <span class="shrink-0 text-base-content/30">·</span>
          <span class="pai-home-num truncate" :title="tokenTitle">
            {{ tokenText }}
          </span>
        </template>
      </div>
      <AppIcon
        name="arrow-up-right"
        class="size-3.5 shrink-0 text-base-content/45 transition-transform duration-150 group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-base-content/75"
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
import { formatElapsedChinese, formatElapsedTimer } from "./elapsed-format";

const props = withDefaults(defineProps<{
  title: string;
  elapsedMs?: number;
  requestCount?: number;
  toolCallCount?: number;
  tokenCount?: number;
  lastToolName?: string;
  /** 右上角状态标签：历史委托显示状态（已完成 / 已失败 / 被中断） */
  metaLabel?: string;
  /** 运行中的委托卡显示脉冲点；已结束的委托卡不显示 */
  pulsing?: boolean;
  /** 占几列：宿主 ChatHomePanel 算好下发 */
  colSpan?: number;
  /** 占几行：宿主 ChatHomePanel 算好下发 */
  rowSpan?: number;
  /** 发起这次委托的人格头像（不是被派的那位）；没有就不渲染 */
  starterAvatarUrl?: string;
  /** 发起者角色名，只用于头像的 hover 提示与 alt */
  starterName?: string;
}>(), {
  elapsedMs: 0,
  requestCount: 0,
  toolCallCount: 0,
  tokenCount: 0,
  lastToolName: "",
  metaLabel: "",
  pulsing: false,
  colSpan: 1,
  rowSpan: 1,
  starterAvatarUrl: "",
  starterName: "",
});

const emit = defineEmits<{
  (e: "open"): void;
}>();

const { t } = useI18n();

const starterDisplayName = computed(() => props.starterName || t("chat.homePanel.delegateLabel"));

const elapsedText = computed(() => formatElapsedTimer(props.elapsedMs || 0));

const elapsedTitle = computed(() => {
  if (props.metaLabel && props.elapsedMs) {
    return `${props.metaLabel} · ${t("chat.elapsed")} ${formatElapsedChinese(props.elapsedMs)}`;
  }
  return props.elapsedMs ? `${t("chat.elapsed")} ${formatElapsedChinese(props.elapsedMs)}` : "";
});

const statusDotClass = computed(() => {
  if (props.metaLabel === "已失败") return "bg-error/80";
  if (props.metaLabel === "被中断") return "bg-warning/80";
  return "bg-success/80";
});

const tokenText = computed(() => {
  if (!props.tokenCount || props.tokenCount <= 0) return "";
  return `${formatTokenK(props.tokenCount)} tok`;
});

const tokenTitle = computed(() => {
  if (!props.tokenCount || props.tokenCount <= 0) return "";
  return `${props.tokenCount.toLocaleString()} Tokens`;
});

function formatTokenK(value: number) {
  if (!Number.isFinite(value) || value <= 0) return "0k";
  const k = value / 1000;
  if (k < 10) return `${k.toFixed(1)}k`;
  return `${Math.round(k)}k`;
}
</script>

<style scoped>
.pai-home-num {
  font-variant-numeric: tabular-nums;
}
</style>
