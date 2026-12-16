<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppMarkdownRenderer from "../../markdown/AppMarkdownRenderer.vue";
import AppIcon from "../../../shared/components/AppIcon.vue";
import { estimateTokens, formatTokenCount, isJsonText, prettyJson, roleTone, type PreviewMessage } from "./prompt-preview";

const { t } = useI18n();

const props = defineProps<{
  message: PreviewMessage;
  /** 字符→token 的换算系数，由整轮账单反推，保证逐条加起来对得上总量。 */
  tokenFactor: number;
  /** 折叠阈值：超过这么多行默认收起，避免一条长正文把整页撑开。 */
  collapseLines?: number;
  /** 这条是不是当前以 markdown 渲染的那一条；全局同时只允许一条。 */
  markdownOpen?: boolean;
}>();

const emit = defineEmits<{ (event: "toggle-markdown"): void }>();

const LONG_TEXT_LINES = 16;

const textExpanded = ref(false);
const reasoningOpen = ref(false);
const openAttachments = ref<Record<number, boolean>>({});
const openToolCallJson = ref<Record<number, boolean>>({});

const tone = computed(() => roleTone(props.message.role));
const roleLabel = computed(() => t(`chat.promptPreview.roles.${props.message.role}`));
const tokens = computed(() => estimateTokens(props.message.chars, props.tokenFactor));
/** 工具回执基本是 JSON：走结构化展示，不走 markdown，否则会被压成一坨。 */
const jsonBody = computed(() => (isJsonText(props.message.text) ? prettyJson(props.message.text) : ""));

const textLineCount = computed(() => props.message.text.split("\n").length);
const collapseThreshold = computed(() => props.collapseLines ?? LONG_TEXT_LINES);
const needsCollapse = computed(() => textLineCount.value > collapseThreshold.value);
const collapsed = computed(() => needsCollapse.value && !textExpanded.value);

/** 一行说完的元信息：只留看得懂的，原始 role 与序号进悬浮提示。 */
const metaLine = computed(() => {
  const parts: string[] = [];
  if (props.message.toolName) parts.push(t("chat.promptPreview.toolName", { name: props.message.toolName }));
  if (props.message.images) parts.push(t("chat.promptPreview.imageCount", { count: props.message.images }));
  if (props.message.audios) parts.push(t("chat.promptPreview.audioCount", { count: props.message.audios }));
  if (props.message.userTimeText) parts.push(props.message.userTimeText);
  return parts.join(" · ");
});

const hoverTitle = computed(() =>
  t("chat.promptPreview.hoverTitle", { index: props.message.index, role: props.message.rawRole, chars: props.message.chars }),
);

function toggleToolCallJson(callIndex: number) {
  openToolCallJson.value = {
    ...openToolCallJson.value,
    [callIndex]: !openToolCallJson.value[callIndex],
  };
}

function toggleAttachment(attachmentIndex: number) {
  openAttachments.value = {
    ...openAttachments.value,
    [attachmentIndex]: !openAttachments.value[attachmentIndex],
  };
}

function attachmentSummary(chars: number): string {
  return `${formatTokenCount(estimateTokens(chars, props.tokenFactor))} tok`;
}
</script>

<template>
  <section class="pai-prompt-preview-message" :data-role="message.role" :title="hoverTitle">
    <header class="flex min-w-0 items-baseline gap-2">
      <span class="pai-prompt-preview-message__dot" :style="{ background: tone.accent }" aria-hidden="true" />
      <span class="pai-prompt-preview-message__role" :style="{ color: tone.accent }">{{ roleLabel }}</span>
      <span v-if="message.toolCallId" class="pai-prompt-preview-message__id font-mono">{{ message.toolCallId }}</span>
      <button
        v-if="message.text.trim()"
        type="button"
        class="pai-prompt-preview-mode ml-auto"
        :class="{ 'is-active': markdownOpen }"
        @click="emit('toggle-markdown')"
      >
        {{ markdownOpen ? t("chat.promptPreview.source") : "Markdown" }}
      </button>
      <span class="shrink-0 text-caption tabular-nums text-base-content/35" :class="message.text.trim() ? '' : 'ml-auto'">~{{ formatTokenCount(tokens) }} tok</span>
    </header>

    <p v-if="metaLine" class="pai-prompt-preview-message__faint mt-0.5">{{ metaLine }}</p>

    <!-- 附加块：system-reminder、时间、记忆注入这类注入内容，默认折成一行，点开看原文 -->
    <div v-if="message.attachments.length" class="pai-prompt-preview-attachments mt-1">
      <div v-for="(attachment, attachmentIndex) in message.attachments" :key="`${attachment.label}-${attachmentIndex}`">
        <button type="button" class="pai-prompt-preview-toggle" @click="toggleAttachment(attachmentIndex)">
          <AppIcon :name="openAttachments[attachmentIndex] ? 'chevron-down' : 'chevron-right'" class="size-3" aria-hidden="true" />
          {{ t("chat.promptPreview.attachment", { label: attachment.label }) }}
          <span class="pai-prompt-preview-message__faint tabular-nums">{{ attachmentSummary(attachment.chars) }}</span>
        </button>
        <pre v-if="openAttachments[attachmentIndex]" class="pai-prompt-preview-json">{{ attachment.text }}</pre>
      </div>
    </div>

    <!-- 思考内容：默认收起，展开后按纯文本等宽呈现 -->
    <div v-if="message.reasoning" class="mt-1">
      <button type="button" class="pai-prompt-preview-toggle" @click="reasoningOpen = !reasoningOpen">
        <AppIcon :name="reasoningOpen ? 'chevron-down' : 'chevron-right'" class="size-3" aria-hidden="true" />
        {{ t("chat.promptPreview.reasoning") }}
      </button>
      <pre v-if="reasoningOpen" class="pai-prompt-preview-reasoning">{{ message.reasoning }}</pre>
    </div>

    <!-- 工具调用：名字 + 参数长度一行，点开看完整 JSON -->
    <div v-if="message.toolCalls.length" class="pai-prompt-preview-calls mt-1.5">
      <div v-for="(call, callIndex) in message.toolCalls" :key="`${call.id}-${callIndex}`">
        <button type="button" class="pai-prompt-preview-call" @click="toggleToolCallJson(callIndex)">
          <AppIcon name="wrench" class="pai-prompt-preview-call__icon size-3" aria-hidden="true" />
          <span class="min-w-0 flex-1 truncate">{{ call.name }}</span>
          <span class="pai-prompt-preview-message__faint shrink-0 tabular-nums">
            {{ call.argumentsJson ? t("chat.promptPreview.chars", { count: call.argumentsJson.length }) : t("chat.promptPreview.noArguments") }}
          </span>
          <AppIcon
            :name="openToolCallJson[callIndex] ? 'chevron-down' : 'chevron-right'"
            class="pai-prompt-preview-call__icon size-3 shrink-0"
            aria-hidden="true"
          />
        </button>
        <pre v-if="openToolCallJson[callIndex]" class="pai-prompt-preview-json">{{ call.argumentsJson || "{}" }}</pre>
      </div>
    </div>

    <!-- 正文：JSON 走结构化展示；其余只把原始字符串交给渲染器，禁止在外面预解析 -->
    <div v-if="jsonBody" class="mt-1.5">
      <pre class="pai-prompt-preview-bodyjson" :class="{ 'is-collapsed': collapsed }">{{ jsonBody }}</pre>
      <button
        v-if="jsonBody.split('\n').length > collapseThreshold"
        type="button"
        class="pai-prompt-preview-toggle mt-0.5"
        @click="textExpanded = !textExpanded"
      >
        <AppIcon :name="textExpanded ? 'chevron-up' : 'chevron-down'" class="size-3" aria-hidden="true" />
        {{ textExpanded ? t("chat.promptPreview.collapse") : t("chat.promptPreview.expandAll", { count: jsonBody.split("\n").length }) }}
      </button>
    </div>
    <div v-else-if="message.text" class="pai-prompt-preview-body mt-1" :class="{ 'is-collapsed': collapsed && markdownOpen }">
      <AppMarkdownRenderer v-if="markdownOpen" :text="message.text" :variant="'chat'" />
      <pre v-else class="pai-prompt-preview-source" :class="{ 'is-collapsed': collapsed }">{{ message.text }}</pre>
      <div v-if="collapsed" class="pai-prompt-preview-body__fade" aria-hidden="true" />
    </div>
    <button
      v-if="!jsonBody && needsCollapse"
      type="button"
      class="pai-prompt-preview-toggle mt-0.5"
      @click="textExpanded = !textExpanded"
    >
      <AppIcon :name="textExpanded ? 'chevron-up' : 'chevron-down'" class="size-3" aria-hidden="true" />
      {{ textExpanded ? t("chat.promptPreview.collapse") : t("chat.promptPreview.expandFull", { count: textLineCount }) }}
    </button>
  </section>
</template>

<style scoped>
.pai-prompt-preview-message {
  padding: 0.7rem 0.15rem;
}

/* 条目之间只用一条线分区：不画卡片，不铺底色 */
.pai-prompt-preview-message + .pai-prompt-preview-message {
  border-top: 1px solid color-mix(in srgb, var(--color-base-content) 8%, transparent);
}

.pai-prompt-preview-message__dot {
  width: 6px;
  height: 6px;
  flex: none;
  border-radius: 2px;
  transform: translateY(-1px);
}

.pai-prompt-preview-message__role {
  font-size: var(--app-text-caption-size, 0.6875rem);
  font-weight: 600;
  letter-spacing: 0.02em;
}

.pai-prompt-preview-message__faint {
  color: color-mix(in srgb, var(--color-base-content) 45%, transparent);
  font-size: var(--app-text-caption-size, 0.6875rem);
  line-height: 1.4;
}

/* 工具调用 id 只是对账用，压到最小，不跟角色抢视线 */
.pai-prompt-preview-message__id {
  max-width: 12rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: color-mix(in srgb, var(--color-base-content) 28%, transparent);
  font-size: var(--app-text-micro-size, 0.5625rem);
  letter-spacing: 0.01em;
}

.pai-prompt-preview-toggle {
  display: inline-flex;
  align-items: center;
  gap: 0.15rem;
  color: color-mix(in srgb, var(--color-base-content) 48%, transparent);
  font-size: var(--app-text-caption-size, 0.6875rem);
  line-height: 1.4;
}

.pai-prompt-preview-toggle:hover {
  color: var(--color-primary);
}

.pai-prompt-preview-reasoning {
  margin: 0.2rem 0 0;
  max-height: 12rem;
  overflow: auto;
  border-left: 1px solid color-mix(in srgb, var(--color-base-content) 14%, transparent);
  padding: 0.1rem 0 0.1rem 0.55rem;
  color: color-mix(in srgb, var(--color-base-content) 55%, transparent);
  font-size: var(--app-text-caption-size, 0.6875rem);
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-word;
}

.pai-prompt-preview-calls {
  border-left: 1px solid color-mix(in srgb, var(--color-base-content) 14%, transparent);
  padding-left: 0.45rem;
}

.pai-prompt-preview-call {
  display: flex;
  align-items: center;
  gap: 0.3rem;
  width: 100%;
  border-radius: 0.3rem;
  padding: 0.1rem 0.15rem;
  font-size: var(--app-text-xs-size, 0.75rem);
  text-align: left;
  color: color-mix(in srgb, var(--color-base-content) 72%, transparent);
}

.pai-prompt-preview-call:hover {
  background: color-mix(in srgb, var(--color-base-content) 5%, transparent);
}

.pai-prompt-preview-call__icon {
  flex: none;
  color: color-mix(in srgb, var(--color-base-content) 40%, transparent);
}

.pai-prompt-preview-json {
  margin: 0.2rem 0 0;
  max-height: 16rem;
  overflow: auto;
  border-radius: 0.35rem;
  background: color-mix(in srgb, var(--color-base-content) 5%, transparent);
  padding: 0.35rem 0.5rem;
  font-family: var(--app-code-font-family);
  font-size: var(--app-text-caption-size, 0.6875rem);
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-word;
}

.pai-prompt-preview-body {
  position: relative;
  font-size: var(--app-text-xs-size, 0.75rem);
  line-height: 1.62;
}

/* 预览里正文按「日志」读，不按「文章」读：标题压到一档，段距收紧 */
.pai-prompt-preview-body :deep(h1),
.pai-prompt-preview-body :deep(h2),
.pai-prompt-preview-body :deep(h3),
.pai-prompt-preview-body :deep(h4),
.pai-prompt-preview-body :deep(h5),
.pai-prompt-preview-body :deep(h6) {
  margin: 0.55rem 0 0.2rem;
  font-size: var(--app-text-xs-size, 0.75rem);
  font-weight: 600;
  line-height: 1.4;
}

.pai-prompt-preview-body :deep(h1:first-child),
.pai-prompt-preview-body :deep(h2:first-child),
.pai-prompt-preview-body :deep(h3:first-child) {
  margin-top: 0;
}

.pai-prompt-preview-body :deep(p) {
  margin: 0.2rem 0;
}

.pai-prompt-preview-body :deep(ul),
.pai-prompt-preview-body :deep(ol) {
  margin: 0.2rem 0;
  padding-left: 1.1rem;
}

.pai-prompt-preview-body :deep(li) {
  margin: 0.05rem 0;
}

.pai-prompt-preview-body :deep(.pai-md-code-block) {
  margin: 0.35rem 0;
}

.pai-prompt-preview-body.is-collapsed {
  max-height: 15rem;
  overflow: hidden;
}

.pai-prompt-preview-body__fade {
  position: absolute;
  inset: auto 0 0 0;
  height: 2.5rem;
  background: linear-gradient(to bottom, transparent, var(--color-base-100));
  pointer-events: none;
}

/* 原文态：等宽、不铺底色，和 markdown 态一眼能分辨 */
.pai-prompt-preview-source {
  margin: 0;
  font-family: var(--app-code-font-family);
  font-size: var(--app-text-caption-size, 0.6875rem);
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-word;
  color: color-mix(in srgb, var(--color-base-content) 78%, transparent);
}

.pai-prompt-preview-source.is-collapsed {
  max-height: 15rem;
  overflow: hidden;
}

/* 每条消息的原文 / markdown 开关：同一时刻全局只有一条处于 markdown 态 */
.pai-prompt-preview-mode {
  flex: none;
  border-radius: 0.3rem;
  padding: 0 0.3rem;
  color: color-mix(in srgb, var(--color-base-content) 45%, transparent);
  font-size: var(--app-text-micro-size, 0.5625rem);
  line-height: 1.5;
}

.pai-prompt-preview-mode:hover {
  background: color-mix(in srgb, var(--color-base-content) 6%, transparent);
  color: var(--color-primary);
}

.pai-prompt-preview-mode.is-active {
  color: var(--color-primary);
  background: color-mix(in srgb, var(--color-primary) 12%, transparent);
}

.pai-prompt-preview-bodyjson {
  margin: 0;
  max-height: 15rem;
  overflow: auto;
  border-radius: 0.35rem;
  background: color-mix(in srgb, var(--color-base-content) 5%, transparent);
  padding: 0.4rem 0.55rem;
  font-family: var(--app-code-font-family);
  font-size: var(--app-text-caption-size, 0.6875rem);
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-word;
}

.pai-prompt-preview-bodyjson.is-collapsed {
  max-height: 11rem;
  overflow: hidden;
  mask-image: linear-gradient(to bottom, #000 78%, transparent);
}
</style>
