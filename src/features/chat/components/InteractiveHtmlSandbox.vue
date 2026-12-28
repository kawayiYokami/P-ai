<template>
  <div class="pai-sandbox">
    <!--
      内联 html：srcdoc + 注入 CSP。这一份 iframe 的沙箱属性不许动：
      规范要求组件只跑脚本，表单、弹窗、同源权限一律不给。
    -->
    <div v-if="viewMode === 'preview'" class="pai-sandbox-stage" :class="{ 'pai-sandbox-stage-overflow': heightOverflow }">
      <iframe
        ref="frameRef"
        class="pai-sandbox-frame"
        :class="{ 'pai-sandbox-frame-capped': heightOverflow }"
        sandbox="allow-scripts"
        :srcdoc="srcdoc"
        :style="[frameStyle, frameColorSchemeStyle]"
        title="interactive-html-sandbox"
        @load="handleFrameLoad"
      />
      <div v-if="!frameReady && !frameError" class="pai-sandbox-loading">
        <span class="pai-sandbox-loading-dot" />
        {{ loadingText }}
      </div>
    </div>
    <pre v-else class="pai-sandbox-source"><code>{{ code }}</code></pre>

    <div v-if="frameError" class="pai-sandbox-error">
      <AppIcon name="circle-alert" class="pai-sandbox-error-icon" />
      <span class="pai-sandbox-error-text">{{ frameError }}</span>
    </div>

    <div class="pai-sandbox-foot">
      <span v-if="titleText" class="pai-sandbox-title" :title="titleHint">{{ titleText }}</span>
      <div class="pai-sandbox-actions">
        <button
          type="button"
          class="pai-sandbox-action"
          :class="{ 'pai-sandbox-action-active': viewMode === 'code' }"
          :title="viewMode === 'code' ? previewTitle : codeTitle"
          :aria-label="viewMode === 'code' ? previewTitle : codeTitle"
          @click="toggleViewMode"
        >
          <AppIcon name="code" v-if="viewMode === 'preview'" class="pai-sandbox-action-icon" />
          <AppIcon name="eye" v-else class="pai-sandbox-action-icon" />
        </button>
        <button
          type="button"
          class="pai-sandbox-action"
          :title="copyFailed ? copyFailedText : (copied ? copiedText : copyTitle)"
          :aria-label="copyTitle"
          @click="copyCode"
        >
          <AppIcon name="check" v-if="copied" class="pai-sandbox-action-icon" />
          <AppIcon name="copy" v-else class="pai-sandbox-action-icon" />
        </button>
        <button
          type="button"
          class="pai-sandbox-action"
          :title="exportTitle"
          :aria-label="exportTitle"
          @click="exportHtml"
        >
          <AppIcon name="download" class="pai-sandbox-action-icon" />
        </button>
        <button
          v-if="exitTitle"
          type="button"
          class="pai-sandbox-action"
          :title="exitTitle"
          :aria-label="exitTitle"
          @click="emit('exit')"
        >
          <AppIcon name="close" class="pai-sandbox-action-icon" />
        </button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import AppIcon from "../../shared/components/AppIcon.vue";
import {
  SANDBOX_MAX_HEIGHT,
  SANDBOX_MESSAGE_TYPE_WIDGET_ERROR,
  SANDBOX_MESSAGE_TYPE_WIDGET_RESIZE,
  SANDBOX_MESSAGE_TYPE_WIDGET_THEME,
  SANDBOX_MIN_HEIGHT,
  type SandboxThemeTokens,
  buildSandboxSrcdoc,
  getCachedSandboxHeight,
  hashSandboxCode,
  setCachedSandboxHeight,
} from "../utils/sandbox-html-builder";
import { isDarkAppTheme, useAppTheme } from "../../shell/composables/use-app-theme";
import { saveTransportTextFileAs, writeTransportClipboardText } from "../../../services/tauri-api";

const props = withDefaults(defineProps<{
  code: string;
  /** 显式传入的宿主明暗模式；缺省时自动读取文档 data-theme 与 useAppTheme */
  themeMode?: "light" | "dark";
  loadingText?: string;
  codeTitle?: string;
  previewTitle?: string;
  copyTitle?: string;
  copiedText?: string;
  copyFailedText?: string;
  exportTitle?: string;
  /** 非空时显示「退出预览、回到代码」按钮 */
  exitTitle?: string;
  /** 底部左侧的来源名：html-widget 围栏里写文件路径时用它标出正在挂哪个文件 */
  titleText?: string;
  /** 悬停标题，一般给完整路径 */
  titleHint?: string;
}>(), {
  themeMode: undefined,
  titleText: '',
  titleHint: '',
  loadingText: "正在运行组件…",
  codeTitle: "查看源码",
  previewTitle: "返回预览",
  copyTitle: "复制代码",
  copiedText: "已复制",
  copyFailedText: "复制失败",
  exportTitle: "导出为 HTML",
});

const emit = defineEmits<{
  (e: "exit"): void;
}>();

const { currentTheme } = useAppTheme();
const domThemeRevision = ref(0);
let themeObserver: MutationObserver | null = null;

function readHostThemeTokens(explicitMode?: "light" | "dark"): SandboxThemeTokens {
  if (typeof document === "undefined") {
    const isDark = explicitMode === "dark" || (explicitMode !== "light" && isDarkAppTheme(currentTheme.value));
    return { isDark };
  }
  const root = document.documentElement;
  const domTheme = String(root.getAttribute("data-theme") || "").trim();
  const isDark = explicitMode === "dark"
    ? true
    : explicitMode === "light"
      ? false
      : isDarkAppTheme(domTheme || currentTheme.value);
  const baseContent = typeof window.getComputedStyle === "function"
    ? window.getComputedStyle(root).getPropertyValue("--color-base-content").trim()
    : "";
  const fallbackPrimary = isDark ? "#e6e8ee" : "#1f2328";
  const textPrimary = baseContent || fallbackPrimary;
  return {
    isDark,
    textPrimary,
    textSecondary: `color-mix(in oklab, ${textPrimary} 70%, transparent)`,
    surfaceCard: `color-mix(in oklab, ${textPrimary} 6%, transparent)`,
    surfaceHover: `color-mix(in oklab, ${textPrimary} 11%, transparent)`,
    borderSubtle: `color-mix(in oklab, ${textPrimary} 18%, transparent)`,
  };
}

const hostThemeTokens = computed<SandboxThemeTokens>(() => {
  domThemeRevision.value;
  currentTheme.value;
  return readHostThemeTokens(props.themeMode);
});

const frameColorSchemeStyle = computed(() => ({
  colorScheme: hostThemeTokens.value.isDark ? "dark" : "light",
}));

const frameRef = ref<HTMLIFrameElement | null>(null);
const viewMode = ref<"preview" | "code">("preview");
const codeCacheKey = computed(() => hashSandboxCode(props.code || ""));
const initialCachedHeight = getCachedSandboxHeight(codeCacheKey.value);
const frameHeight = ref(initialCachedHeight !== undefined ? Math.min(initialCachedHeight, SANDBOX_MAX_HEIGHT) : 0);
const frameReady = ref(false);
const frameError = ref("");
const heightOverflow = ref(initialCachedHeight !== undefined && initialCachedHeight > SANDBOX_MAX_HEIGHT);
const copied = ref(false);
const copyFailed = ref(false);
let copyTimer = 0;
let loadingFallbackTimer = 0;
/** 上一次生效的高度，用于两条上报路径（注入 bridge 与模型脚本）去重 */
let lastReportedHeight = -1;

// 仅在源码变化时重建 srcdoc；运行期主题切换通过 postMessage 同步，避免销毁组件内部交互态
const srcdoc = computed(() => buildSandboxSrcdoc(props.code, readHostThemeTokens(props.themeMode)));

const frameStyle = computed(() => {
  if (heightOverflow.value) return { height: `${SANDBOX_MAX_HEIGHT}px` };
  const height = Math.max(frameHeight.value, SANDBOX_MIN_HEIGHT);
  return { height: `${height}px` };
});

function clampHeight(height: number): number {
  if (!Number.isFinite(height) || height <= 0) return 0;
  return Math.min(Math.max(Math.ceil(height), SANDBOX_MIN_HEIGHT), SANDBOX_MAX_HEIGHT * 4);
}

let shrinkTimer = 0;

function applyFrameHeight(height: number) {
  const next = height > SANDBOX_MAX_HEIGHT ? SANDBOX_MAX_HEIGHT : height;
  heightOverflow.value = height > SANDBOX_MAX_HEIGHT;
  // 变小防抖、变大立即应用、±2px 抖动忽略，避免 ResizeObserver 回环振荡
  if (next === frameHeight.value) {
    setCachedSandboxHeight(codeCacheKey.value, height);
    return;
  }
  if (frameReady.value && Math.abs(next - frameHeight.value) <= 2) return;
  if (next > frameHeight.value) {
    if (shrinkTimer) {
      window.clearTimeout(shrinkTimer);
      shrinkTimer = 0;
    }
    frameHeight.value = next;
    setCachedSandboxHeight(codeCacheKey.value, height);
    return;
  }
  if (Math.abs(next - frameHeight.value) <= 2) return;
  if (shrinkTimer) window.clearTimeout(shrinkTimer);
  shrinkTimer = window.setTimeout(() => {
    shrinkTimer = 0;
    frameHeight.value = next;
    setCachedSandboxHeight(codeCacheKey.value, height);
  }, 160);
}

function syncThemeToFrame() {
  const win = frameRef.value?.contentWindow;
  if (!win) return;
  try {
    win.postMessage({
      type: SANDBOX_MESSAGE_TYPE_WIDGET_THEME,
      tokens: hostThemeTokens.value,
    }, "*");
  } catch { /* noop */ }
}

function handleFrameLoad() {
  // 不再单独发 ready 消息，iframe 加载完成即视为就绪，并同步最新宿主主题
  frameReady.value = true;
  syncThemeToFrame();
}

function handleReportedHeight(rawHeight: number) {
  const height = clampHeight(rawHeight);
  if (!height) return;
  if (height === lastReportedHeight) return;
  lastReportedHeight = height;
  applyFrameHeight(height);
  frameReady.value = true;
}

function onMessage(event: MessageEvent) {
  const frame = frameRef.value;
  if (!frame || event.source !== frame.contentWindow) return;
  const data = event.data;
  if (!data || typeof data !== "object") return;
  // 注入 bridge 与模型自带脚本共用 widget-resize；同值只处理一次
  if (data.type === SANDBOX_MESSAGE_TYPE_WIDGET_RESIZE) {
    handleReportedHeight(Number(data.height));
    return;
  }
  if (data.type === SANDBOX_MESSAGE_TYPE_WIDGET_ERROR) {
    frameError.value = String(data.message || "沙箱脚本运行错误");
  }
}

function toggleViewMode() {
  viewMode.value = viewMode.value === "preview" ? "code" : "preview";
}

function flashCopyState(failed: boolean) {
  if (copyTimer) window.clearTimeout(copyTimer);
  copied.value = !failed;
  copyFailed.value = failed;
  copyTimer = window.setTimeout(() => {
    copied.value = false;
    copyFailed.value = false;
    copyTimer = 0;
  }, 1500);
}

async function copyCode() {
  try {
    flashCopyState(!(await writeTransportClipboardText(props.code || "")));
  } catch {
    flashCopyState(true);
  }
}

async function exportHtml() {
  const doc = buildSandboxSrcdoc(props.code, hostThemeTokens.value);
  if (!doc) return;
  try {
    await saveTransportTextFileAs(
      `pai-sandbox-${Date.now()}.html`,
      doc,
      [{ name: "HTML", extensions: ["html"] }],
    );
  } catch (error) {
    frameError.value = `导出失败: ${error instanceof Error ? error.message : String(error)}`;
  }
}

function armLoadingFallback() {
  if (loadingFallbackTimer) window.clearTimeout(loadingFallbackTimer);
  loadingFallbackTimer = window.setTimeout(() => {
    // 沙箱内无 Bridge 或脚本异常时保底展示，避免永久 loading
    if (!frameReady.value && !frameError.value) {
      frameReady.value = true;
      frameHeight.value = Math.max(frameHeight.value, 240);
    }
  }, 4000);
}

watch(
  codeCacheKey,
  (key) => {
    lastReportedHeight = -1;
    const cached = getCachedSandboxHeight(key);
    if (cached !== undefined) {
      frameHeight.value = Math.min(cached, SANDBOX_MAX_HEIGHT);
      heightOverflow.value = cached > SANDBOX_MAX_HEIGHT;
    }
  },
);

watch(frameRef, () => {
  frameError.value = "";
  armLoadingFallback();
});

watch(hostThemeTokens, () => {
  syncThemeToFrame();
});

watch([currentTheme, () => props.themeMode], () => {
  void nextTick(() => {
    domThemeRevision.value += 1;
    syncThemeToFrame();
  });
});

onMounted(() => {
  window.addEventListener("message", onMessage);
  if (typeof MutationObserver === "function" && typeof document !== "undefined") {
    themeObserver = new MutationObserver(() => {
      domThemeRevision.value += 1;
    });
    themeObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme", "style"],
    });
  }
  armLoadingFallback();
});

onBeforeUnmount(() => {
  window.removeEventListener("message", onMessage);
  themeObserver?.disconnect();
  themeObserver = null;
  if (copyTimer) window.clearTimeout(copyTimer);
  if (loadingFallbackTimer) window.clearTimeout(loadingFallbackTimer);
  if (shrinkTimer) window.clearTimeout(shrinkTimer);
});
</script>

<style scoped>
.pai-sandbox {
  position: relative;
  margin: 0.25rem 0;
  max-width: 100%;
}

.pai-sandbox-stage {
  position: relative;
  width: 100%;
}

.pai-sandbox-stage-overflow {
  overflow-y: auto;
}

.pai-sandbox-frame {
  display: block;
  width: 100%;
  min-height: 120px;
  border: 0;
  background: transparent;
}

.pai-sandbox-loading {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.45rem;
  font-size: var(--text-xs);
  color: color-mix(in srgb, currentColor 55%, transparent);
  pointer-events: none;
}

.pai-sandbox-loading-dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 999px;
  background: var(--color-primary, currentColor);
  opacity: 0.7;
  animation: pai-sandbox-pulse 1.1s ease-in-out infinite;
}

@keyframes pai-sandbox-pulse {
  0%, 100% { transform: scale(0.7); opacity: 0.4; }
  50% { transform: scale(1); opacity: 0.9; }
}

.pai-sandbox-source {
  margin: 0;
  max-height: 420px;
  overflow: auto;
  padding: 0.75rem;
  border: 1px solid color-mix(in srgb, currentColor 14%, transparent);
  border-radius: 0.5rem;
  background: color-mix(in srgb, currentColor 5%, transparent);
  font-family: var(--app-code-font-family, monospace);
  font-size: var(--text-xs);
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-all;
  color: color-mix(in srgb, currentColor 85%, transparent);
}

.pai-sandbox-error {
  display: flex;
  align-items: flex-start;
  gap: 0.4rem;
  padding: 0.45rem 0.6rem;
  margin-top: 0.25rem;
  border: 1px solid color-mix(in srgb, var(--color-error, #f87272) 40%, transparent);
  border-radius: 0.4rem;
  background: color-mix(in srgb, var(--color-error, #f87272) 10%, transparent);
  font-size: var(--text-xs);
  color: var(--color-error, #f87272);
}

.pai-sandbox-error-icon {
  width: 0.85rem;
  height: 0.85rem;
  flex-shrink: 0;
  margin-top: 0.05rem;
}

.pai-sandbox-error-text {
  min-width: 0;
  word-break: break-all;
}

.pai-sandbox-foot {
  display: flex;
  align-items: center;
  margin-top: 0.5rem;
  min-height: 1.2rem;
}

.pai-sandbox-title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--text-xs);
  color: color-mix(in srgb, currentColor 45%, transparent);
}

.pai-sandbox-actions {
  display: flex;
  align-items: center;
  gap: 0.1rem;
  margin-left: auto;
  flex-shrink: 0;
  padding-left: 0.6rem;
}

.pai-sandbox-action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 0.15rem;
  border: 0;
  background: none;
  color: color-mix(in srgb, currentColor 45%, transparent);
  cursor: pointer;
  transition: all 0.22s ease;
}

.pai-sandbox-action:hover {
  color: color-mix(in srgb, currentColor 90%, transparent);
}

.pai-sandbox-action-active {
  color: var(--color-primary, currentColor);
}

.pai-sandbox-action-icon {
  width: 0.85rem;
  height: 0.85rem;
}
</style>
