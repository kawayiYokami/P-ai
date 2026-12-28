<template>
  <CardShell
    class="pai-home-delegate-block"
    :label="''"
    icon="call-02"
    tone="primary"
    :pulsing="false"
    :col-span="colSpan"
    :row-span="rowSpan"
    interactive
    @select="emit('open')"
  >
    <template #trailing>
      <span class="shrink-0 whitespace-nowrap text-xs text-base-content/50">
        <template v-if="runningCount > 0">{{ t("chat.homePanel.delegateRunningCount", { n: runningCount }) }}</template>
        <template v-if="runningCount > 0 && finishedCount > 0"> · </template>
        <template v-if="finishedCount > 0">{{ t("chat.homePanel.delegateFinishedCount", { n: finishedCount }) }}</template>
      </span>
    </template>

    <OverlayScrollArea
      v-if="orderedDelegates.length"
      class="flex-1 min-h-0 w-full"
      scroller-class="pai-home-delegate-scroller h-full"
    >
      <div class="flex min-w-0 flex-col gap-0.5">
        <button
          v-for="delegate in orderedDelegates"
          :key="delegate.delegateId"
          type="button"
          class="flex min-w-0 items-center gap-2 rounded-md px-1 py-1 text-left transition-colors hover:bg-base-content/5"
          :title="delegate.title || delegate.delegateId"
          @click.stop="emit('openDelegate', delegate)"
        >
          <span class="flex size-3 shrink-0 items-center justify-center" aria-hidden="true">
            <AppLoading
              v-if="isRunning(delegate)"
              size="xs"
              class="shrink-0 text-base-content/60"
            />
            <AppIcon
              v-else
              :name="isFailed(delegate) ? 'circle-alert' : 'check'"
              class="size-3 text-base-content/40"
            />
          </span>
          <span class="min-w-0 flex-1 truncate text-xs text-base-content/85">
            {{ delegate.title || delegate.delegateId }}
          </span>
          <span class="pai-home-num shrink-0 text-xs tabular-nums text-base-content/50">
            {{ formatElapsedTimer(delegate.elapsedMs || 0) }}
          </span>
        </button>
      </div>
    </OverlayScrollArea>
    <div v-else class="flex flex-1 items-center justify-center px-2 text-center text-xs text-base-content/50">
      最近 24 小时无委托记录
    </div>
  </CardShell>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { ConversationDelegateStatusSummary } from "../../../../types/app";
import AppIcon from "../../../shared/components/AppIcon.vue";
import AppLoading from "../../../shared/components/AppLoading.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import CardShell from "./CardShell.vue";
import { formatElapsedTimer } from "./elapsed-format";

/**
 * 首页「委托」整块：一张卡聚合全部委托，不再一条委托一张卡。
 *
 * 运行中的委托全部列出（排在最前），已结束的跟在后面；不显示头像，
 * 每行只留状态点、标题与耗时，点整块或任意一行打开委托监控页。
 * 占几行几列由宿主 ChatHomePanel 算好下发，超出高度在卡内滚动。
 */
const props = withDefaults(defineProps<{
  delegates?: ConversationDelegateStatusSummary[];
  /** 占几列：宿主算好下发 */
  colSpan?: number;
  /** 占几行：宿主算好下发 */
  rowSpan?: number;
}>(), {
  delegates: () => [],
  colSpan: 2,
  rowSpan: 1,
});

const emit = defineEmits<{
  (e: "open"): void;
  (e: "openDelegate", delegate: ConversationDelegateStatusSummary): void;
}>();

const { t } = useI18n();

const DELEGATE_RECENT_WINDOW_MS = 24 * 60 * 60 * 1000;

function isRunning(delegate: ConversationDelegateStatusSummary): boolean {
  const status = String(delegate.status || "").trim();
  return delegate.active && (status === "running" || status === "delivered");
}

function isFailed(delegate: ConversationDelegateStatusSummary): boolean {
  return String(delegate.status || "").trim() === "failed";
}

function timestampMs(value: unknown) {
  const ms = Date.parse(String(value || ""));
  return Number.isFinite(ms) ? ms : 0;
}

const recentDelegates = computed(() => {
  const cutoff = Date.now() - DELEGATE_RECENT_WINDOW_MS;
  return props.delegates.filter((delegate) => {
    if (isRunning(delegate)) return true;
    const ms = timestampMs(delegate.completedAt || delegate.updatedAt || delegate.startedAt);
    return ms >= cutoff;
  });
});

const runningCount = computed(() => recentDelegates.value.filter(isRunning).length);
const finishedCount = computed(() => recentDelegates.value.length - runningCount.value);

const orderedDelegates = computed(() => {
  const running = recentDelegates.value
    .filter(isRunning)
    .slice()
    .sort((left, right) => Number(right.elapsedMs || 0) - Number(left.elapsedMs || 0));
  const finished = recentDelegates.value
    .filter((delegate) => !isRunning(delegate))
    .slice()
    .sort((left, right) => timestampMs(right.completedAt || right.updatedAt) - timestampMs(left.completedAt || left.updatedAt));
  return [...running, ...finished];
});
</script>

<style scoped>
.pai-home-num {
  font-variant-numeric: tabular-nums;
}
</style>
