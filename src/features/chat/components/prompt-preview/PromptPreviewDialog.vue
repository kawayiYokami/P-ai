<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import PromptPreviewMessage from "./PromptPreviewMessage.vue";
import PromptPreviewToolDialog from "./PromptPreviewToolDialog.vue";
import {
  estimateTokens,
  formatTokenCount,
  resolveTokenFactor,
  roleTone,
  type PreviewMessage,
  type PreviewTool,
} from "./prompt-preview";

const props = defineProps<{
  open: boolean;
  /** 会话标题，写在表头左侧。 */
  title?: string;
  /** 模型名，没有就不铺这一格。 */
  model?: string;
  messages: PreviewMessage[];
  tools: PreviewTool[];
  loading?: boolean;
  /** 后端账单里的正文 token 数，用来反推字符→token 系数。 */
  messageTokens?: number;
  /** 上下文窗口，铺一条占比条用。 */
  contextWindowTokens?: number;
  errorText?: string;
}>();

const emit = defineEmits<{ (event: "close"): void }>();
const { t } = useI18n();

const toolsOpen = ref(false);
/** 同一时刻只允许一条消息以 markdown 渲染；null 表示全是原文。 */
const markdownMessageIndex = ref<number | null>(null);

function toggleMarkdown(index: number) {
  markdownMessageIndex.value = markdownMessageIndex.value === index ? null : index;
}

const totalChars = computed(() => props.messages.reduce((sum, message) => sum + message.chars, 0));
const tokenFactor = computed(() => resolveTokenFactor(totalChars.value, props.messageTokens));
const totalTokens = computed(() => estimateTokens(totalChars.value, tokenFactor.value));
const windowTokens = computed(() => Math.max(0, Number(props.contextWindowTokens) || 0));
const windowPercent = computed(() => {
  if (windowTokens.value <= 0) return 0;
  return Math.min(100, Math.max(0, Math.round((totalTokens.value / windowTokens.value) * 100)));
});
const systemTokens = computed(() => {
  const systemChars = props.messages
    .filter((message) => message.role === "system")
    .reduce((sum, message) => sum + message.chars, 0);
  return estimateTokens(systemChars, tokenFactor.value);
});

/** 按 role 统计条数与 token，画一条占比条，一眼看出钱花在哪。 */
const roleStats = computed(() => {
  const buckets = new Map<string, { role: PreviewMessage["role"]; label: string; accent: string; count: number; tokens: number }>();
  for (const message of props.messages) {
    const tone = roleTone(message.role);
    const existing = buckets.get(message.role);
    const tokens = estimateTokens(message.chars, tokenFactor.value);
    if (existing) {
      existing.count += 1;
      existing.tokens += tokens;
      continue;
    }
    buckets.set(message.role, {
      role: message.role,
      label: t(`chat.promptPreview.roles.${message.role}`),
      accent: tone.accent,
      count: 1,
      tokens,
    });
  }
  return Array.from(buckets.values()).sort((a, b) => b.tokens - a.tokens);
});
</script>

<template>
  <dialog class="modal" :open="open" @cancel.prevent="emit('close')">
    <div
      class="modal-box pai-preview-dialog flex h-[90vh] w-[90vw] max-w-3xl flex-col gap-0 overflow-hidden rounded-2xl border border-base-300 bg-base-100 p-0"
    >
      <!-- 表头：标题 + 四个计数 + 关闭 -->
      <header class="pai-preview-dialog__header flex flex-col gap-2 border-b border-base-300/70 px-5 py-3">
        <div class="flex items-center gap-2">
          <AppIcon name="file-text" class="size-4 text-primary" aria-hidden="true" />
          <h2 class="min-w-0 flex-1 truncate text-sm font-semibold">
            {{ t("chat.promptPreview.title") }}<template v-if="title"> · {{ title }}</template>
          </h2>
          <button type="button" class="pai-preview-dialog__close" :aria-label="t('common.close')" @click="emit('close')">
            <AppIcon name="close" class="size-4" aria-hidden="true" />
          </button>
        </div>

        <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-caption text-base-content/45">
          <span v-if="model">{{ model }}</span>
          <span v-if="model" aria-hidden="true">·</span>
          <span>{{ t("chat.promptPreview.messageCount", { count: messages.length }) }}</span>
          <span aria-hidden="true">·</span>
          <span>{{ t("chat.promptPreview.systemTokens", { tokens: formatTokenCount(systemTokens) }) }}</span>
          <span aria-hidden="true">·</span>
          <button type="button" class="pai-preview-dialog__tools" @click="toolsOpen = true">{{ t("chat.promptPreview.tools", { count: tools.length }) }}</button>
          <span class="ml-auto tabular-nums">{{ t("chat.promptPreview.totalTokens", { tokens: formatTokenCount(totalTokens) }) }}</span>
          <span v-if="windowTokens" class="tabular-nums">{{ t("chat.promptPreview.windowPercent", { percent: windowPercent }) }}</span>
        </div>

        <!-- 占比条：role 越占钱越先画，颜色与消息色条同源 -->
        <div v-if="messages.length" class="pai-preview-dialog__bar">
          <span
            v-for="item in roleStats"
            :key="item.role"
            class="pai-preview-dialog__bar-seg"
            :style="{ background: item.accent, flexGrow: item.tokens }"
            :title="t('chat.promptPreview.roleStatTitle', { label: item.label, count: item.count, tokens: formatTokenCount(item.tokens) })"
          />
        </div>
      </header>

      <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
        <p v-if="loading" class="py-10 text-center text-xs text-base-content/45">{{ t("chat.promptPreview.loading") }}</p>
        <p v-else-if="errorText" class="py-10 text-center text-xs text-error">{{ errorText }}</p>
        <p v-else-if="!messages.length" class="py-10 text-center text-xs text-base-content/45">{{ t("chat.promptPreview.empty") }}</p>
        <div v-else class="pai-preview-dialog__list">
          <PromptPreviewMessage
            v-for="message in messages"
            :key="message.index"
            :message="message"
            :token-factor="tokenFactor"
            :collapse-lines="message.role === 'system' ? 9999 : 16"
            :markdown-open="markdownMessageIndex === message.index"
            @toggle-markdown="toggleMarkdown(message.index)"
          />
        </div>
      </div>

      <footer class="flex items-center gap-2 border-t border-base-300/70 px-5 py-2 text-caption text-base-content/40">
        <span>{{ t("chat.promptPreview.footerHint") }}</span>
        <span class="ml-auto">{{ t("chat.promptPreview.escToClose") }}</span>
      </footer>
    </div>
    <PromptPreviewToolDialog
      :open="toolsOpen"
      :tools="tools"
      @close="toolsOpen = false"
    />
    <form method="dialog" class="modal-backdrop" @click="emit('close')"><button>close</button></form>
  </dialog>
</template>

<style scoped>
.pai-preview-dialog__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 1.75rem;
  height: 1.75rem;
  border-radius: 0.45rem;
  color: color-mix(in srgb, var(--color-base-content) 45%, transparent);
}

.pai-preview-dialog__close:hover {
  background: var(--color-base-200);
  color: var(--color-base-content);
}

.pai-preview-dialog__tools {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  color: color-mix(in srgb, var(--color-base-content) 55%, transparent);
  text-decoration: underline;
  text-decoration-color: color-mix(in srgb, var(--color-base-content) 25%, transparent);
  text-underline-offset: 0.2em;
}

.pai-preview-dialog__tools:hover {
  color: var(--color-primary);
  text-decoration-color: currentColor;
}

.pai-preview-dialog__bar {
  display: flex;
  height: 5px;
  gap: 2px;
  overflow: hidden;
  border-radius: 9999px;
  background: color-mix(in srgb, var(--color-base-content) 8%, transparent);
}

.pai-preview-dialog__bar-seg {
  min-width: 3px;
  border-radius: 9999px;
  opacity: 0.85;
}
</style>
