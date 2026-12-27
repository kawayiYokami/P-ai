<template>
  <!-- 工具抽屉：四类「看」的能力，按行渲染结构化结果。人看画面，这里给模型与排查用。 -->
  <div class="browser-preview-drawer relative flex h-48 shrink-0 flex-col border-t border-base-300/60 bg-base-200/40">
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

    <!--
      控制台级别筛选：只筛已经拉到的条目，不改命令参数、不发新请求。
      单独占一行而不是塞进上面那条：面板最窄 334 时，那一行已经排满，再挤一个下拉会换行把内容区压矮。
    -->
    <div v-if="tab === 'console'" class="flex shrink-0 items-center gap-2 px-2 pb-1">
      <PaiSelect
        class="h-6 min-h-6 w-auto max-w-36 shrink font-mono text-xs"
        size="xs"
        :model-value="consoleLevel"
        :options="consoleLevelSelectOptions"
        :aria-label="t('chat.browserPreview.consoleLevelLabel')"
        @update:model-value="onConsoleLevelChange"
      />
      <span class="ml-auto shrink-0 font-mono text-xs tabular-nums text-base-content/70">
        {{ visibleConsoleEntries.length }} / {{ consoleEntries.length }}
      </span>
    </div>

    <div v-if="errorText" class="shrink-0 px-2 pb-1 text-xs text-error">
      {{ t("chat.browserPreview.toolError", { detail: errorText }) }}
    </div>

    <OverlayScrollArea class="min-h-0 flex-1 px-2 pb-2" scroller-class="h-full">
      <!-- 结构：一行一个节点。点一行复制 uid；拖选文本时不抢着复制。 -->
      <template v-if="tab === 'snapshot'">
        <div v-if="snapshotRows.length > 0" class="flex flex-col">
          <div
            v-for="(row, index) in snapshotRows"
            :key="`node-${index}`"
            class="browser-tool-row browser-tool-row--action"
            :title="row.title"
            @click="handleSnapshotCopy(row)"
          >
            <span class="w-14 shrink-0 truncate text-base-content/70">{{ row.uid }}</span>
            <span v-if="row.role" class="max-w-[30%] shrink-0 truncate text-info">{{ row.role }}</span>
            <span class="min-w-0 flex-1 truncate text-base-content">{{ row.name }}</span>
            <span v-if="row.value" class="max-w-[26%] shrink-0 truncate text-base-content/70">{{ row.value }}</span>
            <AppIcon
              v-if="row.checked"
              name="check"
              class="size-3 shrink-0 text-success"
              :aria-label="t('chat.browserPreview.snapshotChecked')"
            />
          </div>
        </div>
        <pre v-else-if="currentText" class="browser-tool-fallback">{{ currentText }}</pre>
        <div v-else class="browser-tool-placeholder">{{ loading ? t("chat.browserPreview.toolLoading") : emptyText }}</div>
      </template>

      <!-- 控制台：级别着色，时间戳弱色；筛完没条目时直说「这个级别没有」，不拿全量文本顶替。 -->
      <template v-else-if="tab === 'console'">
        <div v-if="consoleRows.length > 0" class="flex flex-col">
          <div
            v-for="(row, index) in consoleRows"
            :key="`log-${index}`"
            class="browser-tool-row"
            :class="row.toneClass"
            :title="row.title"
          >
            <span class="shrink-0 tabular-nums text-base-content/70">{{ row.time }}</span>
            <span v-if="row.level" class="shrink-0 uppercase">{{ row.level }}</span>
            <span class="min-w-0 flex-1 truncate">{{ row.text }}</span>
          </div>
        </div>
        <div v-else-if="consoleEntries.length > 0" class="browser-tool-placeholder">
          {{ t("chat.browserPreview.consoleLevelEmpty") }}
        </div>
        <pre v-else-if="currentText" class="browser-tool-fallback">{{ currentText }}</pre>
        <div v-else class="browser-tool-placeholder">{{ loading ? t("chat.browserPreview.toolLoading") : emptyText }}</div>
      </template>

      <!-- 网络：状态码着色，method 小标签，url 省略中段（尾部固定可见），requestId 放行尾。 -->
      <template v-else-if="tab === 'network'">
        <div v-if="networkRows.length > 0" class="flex flex-col">
          <div
            v-for="(row, index) in networkRows"
            :key="`req-${index}`"
            class="browser-tool-row"
            :title="row.title"
          >
            <span class="shrink-0 tabular-nums" :class="row.statusClass">{{ row.statusText }}</span>
            <span
              v-if="row.method"
              class="shrink-0 rounded bg-base-300/70 px-1 font-semibold uppercase text-base-content"
            >{{ row.method }}</span>
            <span class="min-w-0 flex-1 truncate text-base-content">{{ row.urlHead }}</span>
            <span v-if="row.urlTail" class="shrink-0 text-base-content">{{ row.urlTail }}</span>
            <span v-if="row.requestId" class="max-w-[18%] shrink-0 truncate text-base-content/70">{{ row.requestId }}</span>
          </div>
        </div>
        <pre v-else-if="currentText" class="browser-tool-fallback">{{ currentText }}</pre>
        <div v-else class="browser-tool-placeholder">{{ loading ? t("chat.browserPreview.toolLoading") : emptyText }}</div>
      </template>

      <!-- 求值：结果按行展示，超长行省略，整行全文进 title。 -->
      <template v-else>
        <div v-if="evalLines.length > 0" class="flex flex-col">
          <div
            v-for="(line, index) in evalLines"
            :key="`eval-${index}`"
            class="browser-tool-row text-base-content"
            :title="line"
          >
            <span class="min-w-0 flex-1 truncate">{{ line }}</span>
          </div>
        </div>
        <pre v-else-if="currentText" class="browser-tool-fallback">{{ currentText }}</pre>
        <div v-else class="browser-tool-placeholder">{{ loading ? t("chat.browserPreview.toolLoading") : emptyText }}</div>
      </template>
    </OverlayScrollArea>

    <!--
      求值输入贴底，像 devtools console：输入在下方、结果在上方。
      底下这条不随滚动走，所以永远不会被结果列表顶出视野。
    -->
    <div v-if="tab === 'eval'" class="flex shrink-0 items-center gap-1 border-t border-base-300/40 px-2 py-1">
      <input
        v-model="evalExpression"
        type="text"
        class="input input-xs h-6 min-h-6 min-w-0 flex-1 font-mono text-xs"
        :placeholder="t('chat.browserPreview.evalPlaceholder')"
        spellcheck="false"
        autocomplete="off"
        @keyup.enter="refresh"
      />
      <button type="button" class="btn btn-xs shrink-0" :disabled="loading || !evalExpression.trim()" @click="refresh">
        {{ t("chat.browserPreview.toolRun") }}
      </button>
    </div>

    <!-- 复制结果只用一句轻提示说，绝对定位不占位：提示出现时行列表不跳。 -->
    <span
      v-if="copyTip"
      class="pointer-events-none absolute bottom-1.5 right-2 rounded bg-base-100 px-1.5 py-0.5 font-mono text-xs text-success shadow-sm"
    >{{ copyTip }}</span>
  </div>
</template>

<script setup lang="ts">
/**
 * 抽屉自己持有工具状态：关掉再打开就是重新拉一次——页面内容一直在变，
 * 沿用上一次的文本更容易误导。
 *
 * 四格都按行渲染结构化结果（一行一条、单行省略、整行全文进 title），
 * 文本只作「拿不到结构」时的兜底与整段复制来源。
 * 「拉过但没内容」与「还没拉过」分开说：一片空白会让人以为按钮坏了。
 */
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import PaiSelect, { type PaiSelectOption } from "../../../shared/components/PaiSelect.vue";
import { writeTransportClipboardText } from "../../../../services/tauri-api";
import { BROWSER_TOOL_TABS, useBrowserTools } from "../../composables/use-browser-tools";
import {
  BROWSER_CONSOLE_LEVELS,
  consoleLevelTone,
  consoleRowText,
  formatConsoleTime,
  formatEvalText,
  networkRowText,
  networkStatusText,
  networkStatusTone,
  snapshotRowText,
  splitUrlForDisplay,
  type BrowserToolTone,
} from "../../utils/browser-preview-tools";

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

const CONSOLE_LEVEL_OPTIONS = Object.freeze(
  BROWSER_CONSOLE_LEVELS.map((value) => ({
    value,
    labelKey: `chat.browserPreview.consoleLevel.${value}`,
  })),
);

const consoleLevelSelectOptions = computed<PaiSelectOption[]>(() =>
  CONSOLE_LEVEL_OPTIONS.map((level) => ({
    value: level.value,
    label: t(level.labelKey),
  })),
);

function onConsoleLevelChange(value: string | number) {
  const next = BROWSER_CONSOLE_LEVELS.find((level) => level === value);
  if (next) consoleLevel.value = next;
}

const {
  tab,
  texts,
  loaded,
  loading,
  errorText,
  evalExpression,
  lastEvalValue,
  snapshotNodes,
  consoleEntries,
  networkEntries,
  consoleLevel,
  visibleConsoleEntries,
  refresh,
  selectTab,
} = useBrowserTools(() => props.conversationId || null);

const currentText = computed(() => texts.value[tab.value] ?? "");

const emptyText = computed(() => {
  if (!loaded.value[tab.value]) return t("chat.browserPreview.toolIdle");
  return t(`chat.browserPreview.toolEmpty.${tab.value}`);
});

/** 求值结果按行切：结构化渲染与文本兜底用的是同一份格式化结果。 */
const evalLines = computed(() => {
  if (lastEvalValue.value === null || lastEvalValue.value === undefined) return [];
  const text = currentText.value || formatEvalText(lastEvalValue.value);
  return text.split("\n");
});

/** 语义色调 → daisyUI 类名。纯函数层只给语义，类名只在这一处写。 */
function toneClass(tone: BrowserToolTone): string {
  switch (tone) {
    case "error": return "text-error";
    case "warning": return "text-warning";
    case "info": return "text-info";
    case "success": return "text-success";
    default: return "text-base-content";
  }
}

/** 状态码单独着色；pending（没有状态码）用弱色，不用任何语义色假装它在跑或出错。 */
function networkStatusClass(status: unknown): string {
  const tone = networkStatusTone(status);
  return tone ? toneClass(tone) : "text-base-content/70";
}

/** 行内文本压成一行：换行会把 20px 的行高撑破，这里统一折叠成空格。 */
function flatLine(value: unknown): string {
  return String(value ?? "").replace(/\s+/g, " ").trim();
}

/**
 * 四格的渲染行都在这里算好再交给模板：模板里逐行调格式化/拆分会每帧重算一遍，
 * 行数上百时这笔开销白花；这里按数据变化算一次。
 */
const snapshotRows = computed(() => snapshotNodes.value.map((node) => ({
  uid: String(node.uid ?? "").trim() || "-",
  role: flatLine(node.role),
  name: flatLine(node.name),
  value: flatLine(node.value),
  checked: node.checked === true,
  title: snapshotRowText(node),
})));

const consoleRows = computed(() => visibleConsoleEntries.value.map((entry) => ({
  time: formatConsoleTime(entry.ts),
  level: flatLine(entry.level),
  text: flatLine(entry.text),
  toneClass: toneClass(consoleLevelTone(entry.level)),
  title: consoleRowText(entry),
})));

const networkRows = computed(() => networkEntries.value.map((entry) => {
  const url = splitUrlForDisplay(entry.url);
  return {
    statusText: networkStatusText(entry.status),
    statusClass: networkStatusClass(entry.status),
    method: flatLine(entry.method),
    urlHead: url.head,
    urlTail: url.tail,
    requestId: flatLine(entry.requestId),
    title: networkRowText(entry),
  };
}));

const copyTip = ref("");
let copyTipTimer: ReturnType<typeof setTimeout> | null = null;

function flashCopyTip(text: string): void {
  copyTip.value = text;
  if (copyTipTimer !== null) clearTimeout(copyTipTimer);
  copyTipTimer = setTimeout(() => {
    copyTip.value = "";
    copyTipTimer = null;
  }, 1200);
}

/**
 * 点结构行复制 uid：模型后续在 browser_operate 里用 `click "@uid"` 点回同一个元素，
 * 这里点一下就能拿到，不用手动描。
 * 用户正在框选文本时不抢着写剪贴板——选完一松手 uid 就被覆盖，是最烦的一种「帮忙」。
 */
async function handleSnapshotCopy(row: { uid: string }): Promise<void> {
  if (typeof window !== "undefined" && (window.getSelection()?.toString() || "").trim()) return;
  // 行上占位的 `-` 不是 uid：没有 uid 的节点点了只提示复制不了，不往剪贴板写一个杠。
  const uid = row.uid === "-" ? "" : row.uid;
  if (!uid) {
    flashCopyTip(t("chat.browserPreview.toolUidMissing"));
    return;
  }
  const copied = await writeTransportClipboardText(uid);
  flashCopyTip(copied
    ? t("chat.browserPreview.toolUidCopied", { uid })
    : t("chat.browserPreview.toolCopyFailed"));
}

onMounted(() => {
  void refresh();
});

onBeforeUnmount(() => {
  if (copyTipTimer !== null) {
    clearTimeout(copyTipTimer);
    copyTipTimer = null;
  }
});
</script>

<style scoped>
/* 一行一条的公共骨架：定高、单行、省略；等宽字体由行上统一声明。 */
.browser-tool-row {
  display: flex;
  height: 20px;
  min-height: 20px;
  align-items: center;
  gap: 8px;
  padding: 0 4px;
  overflow: hidden;
  border-radius: 4px;
  font-family: ui-monospace, SFMono-Regular, "SF Mono", Consolas, monospace;
  font-size: var(--text-xs);
  line-height: 20px;
  white-space: nowrap;
  user-select: text;
}

/* hover 用主题正文色兑一点透明：不写死颜色，换主题也不偏。 */
.browser-tool-row:hover {
  background: color-mix(in oklab, var(--color-base-content) 8%, transparent);
}

/* 可点复制的行给一个手型：光靠 hover 底色看不出「点一下会做事」。 */
.browser-tool-row--action {
  cursor: copy;
}

/* 拿不到结构时的文本兜底：整段可选中复制。 */
.browser-tool-fallback {
  margin: 0;
  font-family: ui-monospace, SFMono-Regular, "SF Mono", Consolas, monospace;
  font-size: var(--text-xs);
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-word;
  color: color-mix(in oklab, var(--color-base-content) 80%, transparent);
  user-select: text;
}

.browser-tool-placeholder {
  font-size: var(--text-xs);
  color: color-mix(in oklab, var(--color-base-content) 70%, transparent);
}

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
