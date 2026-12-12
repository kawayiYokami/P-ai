<template>
  <!-- 工具抽屉：四类「看」的能力，只出纯文本。人看画面，这里给模型与排查用。 -->
  <div class="browser-preview-drawer flex h-48 shrink-0 flex-col border-t border-base-300/60 bg-base-200/40">
    <div class="flex shrink-0 flex-wrap items-center gap-1 px-2 py-1">
      <div class="join">
        <button
          v-for="item in TAB_OPTIONS"
          :key="item.value"
          type="button"
          class="btn btn-xs join-item"
          :class="tab === item.value ? 'btn-active' : ''"
          @click="selectTab(item.value)"
        >
          {{ t(item.labelKey) }}
        </button>
      </div>
      <button
        type="button"
        class="btn btn-xs shrink-0 gap-1"
        :class="recording ? 'btn-error' : 'btn-ghost border border-base-300'"
        :disabled="recordBusy || !ready"
        :title="recording ? t('chat.browserPreview.recordStop') : t('chat.browserPreview.recordStart')"
        @click="emit('toggleRecord')"
      >
        <span class="browser-preview-record-dot" :class="recording ? 'is-recording' : ''" />
        <span v-if="recording" class="tabular-nums">{{ recordingLabel }}</span>
        <span v-else>{{ t("chat.browserPreview.recordStart") }}</span>
      </button>
      <button
        type="button"
        class="btn btn-ghost btn-xs btn-square ml-auto"
        :title="t('chat.browserPreview.toolRefresh')"
        :aria-label="t('chat.browserPreview.toolRefresh')"
        :disabled="loading"
        @click="refresh"
      >
        <AppIcon name="refresh-cw" class="size-3.5" />
      </button>
      <button
        type="button"
        class="btn btn-ghost btn-xs btn-square"
        :title="t('chat.browserPreview.toolClose')"
        :aria-label="t('chat.browserPreview.toolClose')"
        @click="emit('close')"
      >
        <AppIcon name="chevron-down" class="size-3.5" />
      </button>
    </div>

    <div v-if="tab === 'eval'" class="flex shrink-0 items-center gap-1 px-2 pb-1">
      <input
        v-model="evalExpression"
        type="text"
        class="input input-xs min-w-0 flex-1 font-mono text-caption"
        :placeholder="t('chat.browserPreview.evalPlaceholder')"
        spellcheck="false"
        autocomplete="off"
        @keyup.enter="refresh"
      />
      <button type="button" class="btn btn-xs shrink-0" :disabled="loading || !evalExpression.trim()" @click="refresh">
        {{ t("chat.browserPreview.toolRun") }}
      </button>
    </div>

    <div v-if="errorText" class="shrink-0 px-2 pb-1 text-caption text-error">
      {{ t("chat.browserPreview.toolError", { detail: errorText }) }}
    </div>

    <OverlayScrollArea class="min-h-0 flex-1 px-2 pb-2" scroller-class="h-full">
      <pre v-if="currentText" class="m-0 whitespace-pre-wrap break-words font-mono text-caption leading-relaxed text-base-content/80">{{ currentText }}</pre>
      <div v-else class="text-caption text-base-content/50">{{ loading ? t("chat.browserPreview.toolLoading") : emptyText }}</div>
    </OverlayScrollArea>
  </div>
</template>

<script setup lang="ts">
/**
 * 抽屉自己持有工具状态：关掉再打开就是重新拉一次——页面内容一直在变，
 * 沿用上一次的文本更容易误导。
 *
 * 「拉过但没内容」与「还没拉过」分开说：一片空白会让人以为按钮坏了。
 */
import { computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import { BROWSER_TOOL_TABS, useBrowserTools } from "../../composables/use-browser-tools";

const props = defineProps<{
  /** 是否正在录制 GIF。 */
  recording: boolean;
  /** 已录时长，形如 `0:12`。 */
  recordingLabel: string;
  /** 起停过程中：按钮先禁用，避免连点。 */
  recordBusy: boolean;
  /** 有没有画面。没有画面时录制按钮也不该点。 */
  ready: boolean;
  /** 当前会话 id：工具命令按会话取实例，由面板现成的 prop 传进来。 */
  conversationId?: string;
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "toggleRecord"): void;
}>();

const { t } = useI18n();

const TAB_OPTIONS = Object.freeze(
  BROWSER_TOOL_TABS.map((value) => ({
    value,
    labelKey: `chat.browserPreview.toolTab.${value}`,
  })),
);

const { tab, texts, loaded, loading, errorText, evalExpression, refresh, selectTab } = useBrowserTools(() => props.conversationId || null);

const currentText = computed(() => texts.value[tab.value] ?? "");
const emptyText = computed(() => {
  if (!loaded.value[tab.value]) return t("chat.browserPreview.toolIdle");
  return t(`chat.browserPreview.toolEmpty.${tab.value}`);
});

onMounted(() => {
  void refresh();
});
</script>

<style scoped>
.browser-preview-record-dot {
  display: inline-block;
  width: 8px;
  height: 8px;
  border-radius: 9999px;
  background: currentColor;
  opacity: 0.55;
}

/* 录制中：实心白点 + 呼吸，别让人以为按钮只是被按过一下 */
.browser-preview-record-dot.is-recording {
  background: #fff;
  opacity: 1;
  animation: browser-preview-record-pulse 1s ease-in-out infinite;
}

@keyframes browser-preview-record-pulse {
  0%,
  100% {
    opacity: 1;
  }
  50% {
    opacity: 0.35;
  }
}
</style>
