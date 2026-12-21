<template>
  <div ref="panelRoot" class="browser-preview-panel flex h-full min-h-0 w-full flex-col bg-base-100">
    <!--
      顶部只有这一条：导航三键 + URL + 档位 + 明暗 + 捕获 + 工具抽屉。
      334 档也不许换行，所以这里不开 flex-wrap；面板窄到放不下时由窄档收起导航三键
      （见脚本里的 NARROW_NAV_MAX_WIDTH），余下宽度都给 URL 输入。
    -->
    <div class="flex shrink-0 items-center gap-1 border-b border-base-300/60 px-4 py-1.5">
      <BrowserPreviewAddressBar
        :url="pageUrl"
        :busy="navigating"
        :ready="ready"
        :narrow-nav="narrowNav"
        :error-text="navActionError"
        @back="handleBack"
        @forward="handleForward"
        @reload="handleReload"
      />
      <!--
        当前会话正在运行的后台服务：只有一个地址时一键直达；多个地址时先列出再选。
        地址全部来自前端已有的 backgroundShells，这里不另做发现。
      -->
      <PaiDropdown
        v-if="serverLinks.length"
        v-model="serverMenuOpen"
        teleport
        :match-trigger-width="false"
        placement="auto"
        root-class="shrink-0"
        panel-class="w-64 max-w-[90vw]"
      >
        <template #trigger="{ toggle }">
          <button
            type="button"
            class="btn btn-square h-8 w-8 min-h-8 shrink-0"
            :class="serverMenuOpen ? 'btn-active' : 'btn-ghost'"
            :title="serverButtonTitle"
            :aria-label="t('chat.browserPreview.openServer')"
            :disabled="navigating"
            @click="handleServerButton(toggle)"
          >
            <AppIcon name="server" class="size-4" />
          </button>
        </template>
        <ul class="menu menu-sm w-full p-1">
          <li v-for="link in serverLinks" :key="link.url">
            <button type="button" class="text-sm" :title="link.url" @click="handleOpenServer(link.url)">
              <AppIcon name="server" class="size-4 shrink-0" />
              <span class="min-w-0 flex-1 truncate">{{ link.label || link.url }}</span>
            </button>
          </li>
        </ul>
      </PaiDropdown>
      <!--
        档位：项目统一的 ConfigValueSelect（PaiDropdown + 自绘 trigger），
        顶栏是工具条气质而不是表单，所以走 `toolbar` 变体：有底色无边框，
        三档各配一个语义图标（手机/平板/显示器），脸上不摆汉字——设备名在 title 与
        aria-label 里，屏幕阅读器与鼠标悬停都读得到。

        `ml-1` 让这块与地址栏之间隔 8px（容器 gap-1 的 4px 再加 4px）：两处同是 base-200
        底色，只隔 4px 时窄档会读成「地址栏 + 一个小尾巴」两块连在一起。只加在这一侧，
        记号之后那排按钮的 4px 间距不动，免得挤掉窄档的可用宽度。
      -->
      <div class="ml-1 shrink-0" role="group" :aria-label="t('chat.browserPreview.deviceLabel')">
        <ConfigValueSelect
          variant="toolbar"
          :model-value="selectedDevice"
          :options="deviceSelectOptions"
          :disabled="!ready || switching"
          @update:model-value="handleSelectDevice($event as BrowserDevice)"
        />
      </div>
      <!--
        明暗：一个 icon 点一下翻面。当前是 `noPreference` 时没有「中立」可表现，
        按实际呈现方向切到对立面——亮着就切暗、暗着就切亮。
      -->
      <button
        type="button"
        class="btn btn-ghost btn-square h-8 w-8 min-h-8 shrink-0"
        :title="t(effectiveDark ? 'chat.browserPreview.colorSchemeToLight' : 'chat.browserPreview.colorSchemeToDark')"
        :aria-label="t(effectiveDark ? 'chat.browserPreview.colorSchemeToLight' : 'chat.browserPreview.colorSchemeToDark')"
        :disabled="!ready || switching"
        @click="handleToggleColorScheme"
      >
        <AppIcon :name="effectiveDark ? 'sun' : 'moon'" class="size-4" />
      </button>
      <!--
        捕获按钮：点进去高亮，再点退出。激活态同时给两个信号——底色换成 btn-active，
        图标取主题色 text-primary；只有底色时隔着页面画面看不出是不是捕获模式。
      -->
      <button
        type="button"
        class="btn btn-square h-8 w-8 min-h-8 shrink-0"
        :class="captureActive ? 'btn-active' : 'btn-ghost'"
        :title="t(captureActive ? 'chat.browserPreview.captureExit' : 'chat.browserPreview.captureEnter')"
        :aria-label="t(captureActive ? 'chat.browserPreview.captureExit' : 'chat.browserPreview.captureEnter')"
        :aria-pressed="captureActive ? 'true' : 'false'"
        :disabled="!ready"
        @click="handleToggleCapture"
      >
        <AppIcon name="cursor" class="size-4" :class="captureActive ? 'text-primary' : ''" />
      </button>
      <button
        type="button"
        class="btn btn-square h-8 w-8 min-h-8 shrink-0"
        :class="toolOpen ? 'btn-active' : 'btn-ghost'"
        :title="t('chat.browserPreview.toolToggle')"
        :aria-label="t('chat.browserPreview.toolToggle')"
        :aria-expanded="toolOpen ? 'true' : 'false'"
        :disabled="!ready"
        @click="handleToggleTools"
      >
        <AppIcon name="wrench" class="size-4" />
      </button>
    </div>

    <div
      v-if="fatalText || noticeText"
      class="shrink-0 border-b border-base-300/60 bg-base-200/60 px-4 py-1 text-caption leading-relaxed"
      :class="fatalText ? 'text-error' : 'text-base-content/65'"
    >
      {{ fatalText || noticeText }}
    </div>

    <div class="relative min-h-0 flex-1">
      <!--
        有实例（running）才画 stage：stopped / starting / failed 时面板没有任何画面可画，
        画一张空 stage 只会让人以为「加载慢」。空态在这里替掉整个画面区。
      -->
      <BrowserPreviewStage
        v-if="lifecycle === 'running'"
        :frame="frame"
        :annotations="annotations"
        :active-id="activeId"
        :switching="switching"
        :switching-text="switchingLabel"
        :waiting-text="t('chat.browserPreview.waitingFrame')"
        :mode="interactionMode"
        :conversation-id="props.conversationId"
        @pick="handlePick"
        @tap="handleTap"
        @shape="handleShape"
        @text="handleText"
      />
      <BrowserPreviewEmptyState v-else :state="lifecycle" :reason="failedReason" />
      <!-- 没有画面就没有可标注的对象，底栏跟着一起收起。 -->
      <BrowserPreviewFloatingBar
        v-if="lifecycle === 'running'"
        :annotation-count="annotationCount"
        :can-insert="canInsert"
        :inserting="inserting"
        :ready="ready"
        :capture-active="captureActive"
        :mode="interactionMode"
        @undo="handleUndo"
        @clear="handleClear"
        @insert="handleInsert"
        @toggle-capture="handleToggleCapture"
        @mode="handleModeChange"
      />
    </div>

    <BrowserPreviewToolDrawer
      v-if="toolOpen"
      :recording="recordingActive"
      :recording-label="recordingLabel"
      :record-busy="recordingBusy"
      :ready="ready"
      :conversation-id="props.conversationId"
      @toggle-record="handleToggleRecord"
      @close="handleToggleTools"
    />

    <div
      class="shrink-0 border-t border-base-300/60 px-3 py-1 text-caption text-base-content/50"
    >
      <!-- 降级提示只在回退路径出现；screencast 正常时不占任何空间。 -->
      <div v-if="streamMode === 'fallback'" class="text-warning/80">
        {{ t("chat.browserPreview.streamFallback") }}
      </div>
      <div class="flex items-center gap-2">
        <span role="status" class="inline-flex shrink-0 items-center gap-1 text-base-content/75">
          <span class="status status-xs" :class="{ 'status-success': connection === 'connected', 'status-warning': connection === 'connecting' }" />
          {{ t(`chat.browserPreview.connection.${connection}`) }}
        </span>
        <span v-if="lifecycle === 'running'" class="truncate" :title="interactionHint">{{ interactionHint }}</span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * 内置浏览器面板：档位、明暗、地址栏、标注操作、工具抽屉都收敛在这一层。
 *
 * 本组件不碰任何像素：比例与点击回算都在 `BrowserPreviewStage`，
 * 它只负责把帧、标注、档位状态往下传，以及把「合成一张带标注的图」这件事做完后交给上层。
 *
 * 标注入对话走仓库已有的附件通道（`insertToChat` 事件一路往上递到持有 clipboardsImages 的
 * 那一层，由那边的 `queueImageAttachment` 入队），不新开 IPC。GIF 录制产物同样走这条：
 * 先按路径读出字节包成 `File`，读不出来才退回发一个指向文件的 `.md`。
 */
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import { textAttachmentFile } from "../../../../services/attachment-transfer";
import type { BrowserDevice, BrowserInteractionMode } from "../../composables/use-browser-preview";
import { useBrowserPreview } from "../../composables/use-browser-preview";
import type { BrowserAnnotation, BrowserDrawnShape } from "../../composables/use-browser-annotations";
import {
  annotationIdsRemovedByMissingSourceKeys,
  describePickedElement,
  findSamePickedAnnotation,
  useBrowserAnnotations,
} from "../../composables/use-browser-annotations";
import type { PageRect } from "../../utils/browser-preview-geometry";
import { useBrowserNavigation } from "../../composables/use-browser-navigation";
import {
  formatRecordingDuration,
  recordingFileFromPath,
  useBrowserRecording,
  type BrowserRecordingResult,
} from "../../composables/use-browser-recording";
import {
  buildAnnotationAttachments,
  cropElementImage,
  elementCropFileName,
} from "../../utils/browser-preview-capture";
import { buildElementInfoMarkdown } from "../../utils/browser-element-info";
import BrowserPreviewAddressBar from "./BrowserPreviewAddressBar.vue";
import BrowserPreviewEmptyState from "./BrowserPreviewEmptyState.vue";
import ConfigValueSelect from "../../../config/components/ConfigValueSelect.vue";
import PaiDropdown from "../../../shared/components/PaiDropdown.vue";
import BrowserPreviewFloatingBar from "./BrowserPreviewFloatingBar.vue";
import BrowserPreviewStage from "./BrowserPreviewStage.vue";
import BrowserPreviewToolDrawer from "./BrowserPreviewToolDrawer.vue";

const props = defineProps<{
  conversationId: string;
  /**
   * 当前附件区里带浏览器来源键的键清单（ChatView 从附件条目里抽出来下传的纯键数组）。
   * 面板自己记着的键从这里消失 = 用户在附件区删了这条附件，对应标注要一并移除。
   */
  attachedSourceKeys?: string[];
  /** 当前会话运行中的后台服务地址；只用于面板顶栏的快捷打开按钮。 */
  serverUrls?: { url: string; label: string }[];
}>();

const emit = defineEmits<{
  /** 手动「插入对话」的合成图不带键；选中元素自动附加的裁片带标注 id 作来源键。 */
  (e: "insertToChat", file: File, browserSourceKey?: string): void;
  /** 画布侧删掉一条元素标注（反选/撤销/清空）时，通知附件区同步删掉对应那条。 */
  (e: "removeAttachment", sourceKey: string): void;
}>();

const { t } = useI18n();

/** 三档只做枚举，尺寸不在这里定义——命令返回的 viewport 才是唯一来源。 */
const DEVICE_OPTIONS = Object.freeze([
  { value: "phone", labelKey: "chat.browserPreview.devicePhone", icon: "device-phone" },
  { value: "tablet", labelKey: "chat.browserPreview.deviceTablet", icon: "device-tablet" },
  { value: "desktop", labelKey: "chat.browserPreview.deviceDesktop", icon: "device-desktop" },
] as const);

/**
 * 窄档：面板自身宽度 < 480px 时，顶栏把返回/前进/刷新三颗当一组一起收掉，地址输入留着。
 * 334 档三颗中号按钮（3 × 40px）会把 URL 压到 0px——输入框还在但等于不存在。
 * 480 而不是更小的值：三颗回来要占 120px，面板 420 时 URL 只剩 24px，比藏掉三颗的
 * 418 档（154px）还窄，宽档反而更不可用；480 档三颗在时 URL 82px，是还能用的下限。
 * 断点量的是面板根节点自身宽度，不用视口断点：面板是聊天右栏，窗口宽不等于面板宽。
 */
const NARROW_NAV_MAX_WIDTH = 480;
const panelRoot = ref<HTMLElement | null>(null);
/** 首帧还没量到宽度时按「不窄」处理，保持按钮常显，避免闪一下再消失。 */
const panelWidth = ref(0);
const narrowNav = computed(() => panelWidth.value > 0 && panelWidth.value < NARROW_NAV_MAX_WIDTH);
let panelResizeObserver: ResizeObserver | null = null;

function syncPanelWidth(): void {
  const el = panelRoot.value;
  if (!el) return;
  panelWidth.value = el.getBoundingClientRect().width;
}

// 根节点随挂载/卸载换实例，所以跟着 ref 重建观察者，并在卸载时断开。
watch(
  panelRoot,
  () => {
    panelResizeObserver?.disconnect();
    panelResizeObserver = null;
    const el = panelRoot.value;
    if (!el || typeof ResizeObserver !== "function") return;
    syncPanelWidth();
    panelResizeObserver = new ResizeObserver(() => syncPanelWidth());
    panelResizeObserver.observe(el);
  },
  { immediate: true, flush: "post" },
);

onBeforeUnmount(() => {
  panelResizeObserver?.disconnect();
  panelResizeObserver = null;
});

/**
 * 手势语义五档：默认触摸（操作页面），捕获圈元素，矩形/圆圈拖框，文字落点打字。
 * 这里存的是语义本身，界面上的按钮高亮全部从它派生，不另存一份。
 */
const interactionMode = ref<BrowserInteractionMode>("touch");

const {
  frame,
  lifecycle,
  failedReason,
  switching,
  switchTimedOut,
  selectedDevice,
  pendingDevice,
  colorScheme,
  schemeError,
  errorDetail,
  pageUrl,
  streamMode,
  connection,
  setPageUrl,
  start,
  syncConversation: syncPreviewConversation,
  setDevice,
  setColorScheme,
  pickElement,
  clickPoint,
  noteActivity,
} = useBrowserPreview(() => props.conversationId);

const {
  annotations,
  annotationCount,
  canInsert,
  possiblyStale,
  setConversation,
  addPickedElement,
  addShape,
  updateAnnotationTarget,
  removeAnnotation,
  clearAnnotations,
  markPossiblyStale,
} = useBrowserAnnotations();

const {
  url: navUrl,
  title: navTitle,
  loading: navigating,
  errorText: navError,
  hintText: navHint,
  goBack,
  goForward,
  reload,
  openUrl,
  reset: resetNavigation,
} = useBrowserNavigation(() => props.conversationId);

/**
 * 地址栏只有一个写入点 `pageUrl`：手动导航成功后把结果并进来，
 * 推流帧之后再用后端读到的真实地址覆盖。两者不各存一份再互相盖。
 */
watch(navUrl, (next) => {
  if (next) setPageUrl(next);
});

const {
  recording: recordingActive,
  starting: recordingStarting,
  stopping: recordingStopping,
  elapsedMs: recordingElapsedMs,
  maxDurationMs: recordingMaxDurationMs,
  errorText: recordingError,
  lastResult: recordingResult,
  lastResultAutoStopped: recordingAutoStopped,
  start: startRecording,
  stop: stopRecording,
} = useBrowserRecording(() => props.conversationId);

const serverMenuOpen = ref(false);
const serverLinks = computed(() => {
  const seen = new Set<string>();
  const items: { url: string; label: string }[] = [];
  for (const item of props.serverUrls || []) {
    const url = String(item?.url || "").trim();
    if (!url || seen.has(url)) continue;
    seen.add(url);
    items.push({ url, label: String(item?.label || "").trim() });
  }
  return items;
});
const serverButtonTitle = computed(() => {
  if (serverLinks.value.length === 1) return `${t("chat.browserPreview.openServer")}：${serverLinks.value[0].url}`;
  return t("chat.browserPreview.openServer");
});

const activeId = ref("");
const inserting = ref(false);
const insertError = ref("");
const toolOpen = ref(false);
/** 录制相关的一次性提示（超限降帧、落成文件链接），换档或重新录制时清掉。 */
const recordingNotice = ref("");

const ready = computed(() => !!frame.value);
/** 捕获状态：按钮高亮、画布十字准星、悬浮条自动展开都由它派生。 */
const captureActive = computed(() => interactionMode.value === "pick");

/**
 * 底部提示行：以下一句当前工具在做什么。五种模式各一句，
 * 不给「形状类」合并成一句——矩形和文字的手势完全不同，说清楚比说短重要。
 */
const interactionHint = computed(() => {
  switch (interactionMode.value) {
    case "pick": return t("chat.browserPreview.pickHint");
    case "rect": return t("chat.browserPreview.rectHint");
    case "ellipse": return t("chat.browserPreview.ellipseHint");
    case "text": return t("chat.browserPreview.textHint");
    default: return t("chat.browserPreview.touchHint");
  }
});

/**
 * 当前实际呈现是不是暗色。`noPreference` 表示不模拟、跟随系统，
 * 所以它的实际方向只能问系统偏好，不能凭 `colorScheme` 的字面值猜。
 */
const effectiveDark = computed(() => {
  if (colorScheme.value === "dark") return true;
  if (colorScheme.value === "light") return false;
  return systemPrefersDark();
});
const switchingDeviceLabel = computed(() =>
  pendingDevice.value ? t(deviceLabelKey(pendingDevice.value)) : "",
);
/** 档位下拉的选项：value 原样，label 走 t() 映射，图标走 icon-map 的语义键。 */
const deviceSelectOptions = computed(() =>
  DEVICE_OPTIONS.map((option) => ({ value: option.value, label: t(option.labelKey), icon: option.icon })),
);
const switchingLabel = computed(() =>
  t("chat.browserPreview.switching", { device: switchingDeviceLabel.value }),
);
const recordingLabel = computed(() => formatRecordingDuration(recordingElapsedMs.value));
const recordingBusy = computed(() => recordingStarting.value || recordingStopping.value);
/** 地址栏只关心导航失败，跟录制的错误分开显示。 */
const navActionError = computed(() => navError.value);

/**
 * 异常文字：出错了 > 换档超时。正常态不占任何位置——
 * 「已连接 834×1210」「正在切换到…」这类信息要么在下拉里、要么在地址栏旁边，不必重复。
 * 这条与提示行共用一格，只在有内容时才出现，且不会把顶部那条挤成两行。
 */
const fatalText = computed(() => {
  if (errorDetail.value) return t("chat.browserPreview.errorText", { detail: errorDetail.value });
  if (switchTimedOut.value) return t("chat.browserPreview.switchTimeout");
  return "";
});

/** 提示行：哪一条先说话按「用户刚做了什么」排序，不按严重程度。 */
const noticeText = computed(() => {
  if (recordingNotice.value) return recordingNotice.value;
  if (recordingError.value) return t("chat.browserPreview.recordingFailed", { detail: recordingError.value });
  if (schemeError.value) return t("chat.browserPreview.colorSchemeFailed", { detail: schemeError.value });
  if (navError.value) return t("chat.browserPreview.navigateFailed", { detail: navError.value });
  if (navHint.value === "back") return t("chat.browserPreview.noBackHistory");
  if (navHint.value === "forward") return t("chat.browserPreview.noForwardHistory");
  if (insertError.value) return insertError.value;
  if (possiblyStale.value) return t("chat.browserPreview.stale");
  return "";
});

function deviceLabelKey(device: BrowserDevice): string {
  const option = DEVICE_OPTIONS.find((item) => item.value === device);
  return option ? option.labelKey : "chat.browserPreview.devicePhone";
}

function handleSelectDevice(device: BrowserDevice): void {
  void setDevice(device);
}

/** 系统是不是暗色。只在 `noPreference` 时用来判断「实际呈现方向」。 */
function systemPrefersDark(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return false;
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

/** 明暗一个 icon 点一下翻面：亮着就切暗，暗着就切亮。 */
function handleToggleColorScheme(): void {
  void setColorScheme(effectiveDark.value ? "light" : "dark");
}

/** 捕获按钮：点进去高亮，再点退出。退出即回到触摸点击。 */
function handleToggleCapture(): void {
  interactionMode.value = captureActive.value ? "touch" : "pick";
}

/** 底栏工具按钮：选中即切换，取消由 bar 侧决定传什么值（选中项再点一次 → touch）。 */
function handleModeChange(mode: BrowserInteractionMode): void {
  interactionMode.value = mode;
}

function handleToggleTools(): void {
  toolOpen.value = !toolOpen.value;
}

function handleBack(): void {
  void goBack();
}

function handleForward(): void {
  void goForward();
}

function handleReload(): void {
  void reload();
}

function handleServerButton(toggle: () => void): void {
  if (serverLinks.value.length === 1) {
    void openUrl(serverLinks.value[0].url);
    return;
  }
  toggle();
}

function handleOpenServer(url: string): void {
  serverMenuOpen.value = false;
  void openUrl(url);
}

async function handlePick(point: { x: number; y: number }): Promise<void> {
  insertError.value = "";
  const picked = await pickElement(point.x, point.y);
  if (!picked) {
    activeId.value = "";
    return;
  }
  // 再次点到同一个元素 = 反选：删掉已有的那条框并同步删附件，不再新增第二条。
  const existed = findSamePickedAnnotation(annotations.value, picked);
  if (existed) {
    removeAnnotationAndAttachment(existed.id);
    return;
  }
  const item = addPickedElement(picked);
  activeId.value = item ? item.id : "";
  if (item) void autoAttachPickedElement(item);
}

/**
 * 选中即自动附加：从当前帧裁出这个元素那一块，带标注 id 作来源键直接进附件区，
 * 不等用户按「插入对话」。裁片生成在异步窗口里，期间用户可能已经反选——发出前再核一次标注还在。
 * 元素整块不在画面内时返回空，跳过并记日志，不入一张空图。
 *
 * 裁片图入队后紧跟着一份元素信息 md（标签/路径/关键样式/HTML/兄弟元素），
 * 与裁片图共用同一个标注 id 作来源键、共用同一文件名打头（只换扩展名），
 * 这样反选/删附件时图与 md 一起删、附件区里也能认出是一对。
 * 只做自动附加这条路径；手动「插入对话」那份 sidecar 清单格式不变。
 */
async function autoAttachPickedElement(item: BrowserAnnotation): Promise<void> {
  const currentFrame = frame.value;
  if (!currentFrame) return;
  try {
    const cropName = elementCropFileName(item);
    const file = await cropElementImage(currentFrame, item.rect, cropName);
    if (!file) {
      console.warn("[内置浏览器] 选中元素不在当前画面内，跳过自动附加", { id: item.id });
      return;
    }
    if (!annotations.value.some((entry) => entry.id === item.id)) return;
    emit("insertToChat", file, item.id);
    if (!annotations.value.some((entry) => entry.id === item.id)) return;
    const infoName = cropName.replace(/\.webp$/i, ".md");
    emit(
      "insertToChat",
      textAttachmentFile(infoName, buildElementInfoMarkdown(item), "text/markdown"),
      item.id,
    );
  } catch (error) {
    insertError.value = t("chat.browserPreview.insertFailed");
    console.warn("[内置浏览器] 选中元素自动附加失败", { error });
  }
}

/** 删一条标注并同步删附件区对应那条；附件区没有这个键时上层是空操作。 */
function removeAnnotationAndAttachment(id: string): void {
  removeAnnotation(id);
  emit("removeAttachment", id);
  if (activeId.value === id) activeId.value = "";
}

/** 整桶清空（手动清空/换档）时把每条对应的附件一并删掉，不只删画布。 */
function clearAnnotationsAndAttachments(): void {
  const ids = annotations.value.map((item) => item.id);
  clearAnnotations();
  activeId.value = "";
  ids.forEach((id) => emit("removeAttachment", id));
}

/** 拖出来的矩形/椭圆。低于尺寸阈值的那次手势 stage 已经挡掉了，这里不再判尺寸。 */
function handleShape(payload: { shape: BrowserDrawnShape; rect: PageRect }): void {
  insertError.value = "";
  noteActivity();
  const item = addShape(payload.shape, payload.rect);
  activeId.value = item ? item.id : "";
  // 先落库再补身份：pick 往返有一次后端调用，等它回来才让框出现会让手感变涩。
  if (item) void enrichShapeTarget(item);
}

/**
 * 用包围盒中心点问一次页面「这里是什么元素」，把 uid / 标签补进刚才那条标注。
 *
 * 中心点未必是用户想指的那个元素，所以清单里写的是「中心命中」，不是「就是这个」。
 * 失败静默：这条只是锦上添花，用户画完的框不能因为取元素失败而消失或报错。
 */
async function enrichShapeTarget(item: BrowserAnnotation): Promise<void> {
  const center = {
    x: item.rect.x + item.rect.width / 2,
    y: item.rect.y + item.rect.height / 2,
  };
  const picked = await pickElement(center.x, center.y, { silent: true });
  if (!picked) return;
  updateAnnotationTarget(item.id, {
    uid: picked.uid,
    outerHtml: picked.outerHtml,
    label: describePickedElement(picked.outerHtml),
    details: picked.details,
  });
}

/** 文字输入框确认：空串在 composable 里就被挡掉，不会留一条看不见的标注。 */
function handleText(payload: { point: { x: number; y: number }; text: string }): void {
  insertError.value = "";
  noteActivity();
  const item = addShape("text", { x: payload.point.x, y: payload.point.y, width: 0, height: 0 }, payload.text);
  activeId.value = item ? item.id : "";
}

/** 触摸点击：把这一下真的点到页面上。失败信息由 composable 落到状态行，这里不重复提示。 */
function handleTap(point: { x: number; y: number }): void {
  void clickPoint(point.x, point.y);
}

function handleUndo(): void {
  const list = annotations.value;
  if (list.length === 0) return;
  const last = list[list.length - 1];
  removeAnnotationAndAttachment(last.id);
}

function handleClear(): void {
  clearAnnotationsAndAttachments();
}

/**
 * 插入对话 = 两张附件：画了框的合成图（WEBP 85）+ 一份带 uid 的标注清单。
 * 两张都走同一条 `insertToChat`（底层是 `queueImageAttachment` → `ingestAttachment`），
 * 那份清单只是 mime 是 markdown，通道本身按 mime 分流，不需要另开入口。
 */
async function handleInsert(): Promise<void> {
  const currentFrame = frame.value;
  if (!currentFrame || !canInsert.value || inserting.value) return;
  inserting.value = true;
  insertError.value = "";
  try {
    const files = await buildAnnotationAttachments(
      currentFrame,
      annotations.value,
      { url: navUrl.value, title: navTitle.value },
      new Date(),
    );
    files.forEach((file) => emit("insertToChat", file));
  } catch (error) {
    insertError.value = t("chat.browserPreview.insertFailed");
    console.warn("[内置浏览器] 合成标注图失败", { error });
  } finally {
    inserting.value = false;
  }
}

function fileNameOf(path: string): string {
  const parts = String(path || "").split(/[\\/]/);
  return parts[parts.length - 1] || "browser-recording.gif";
}

/**
 * 录制按钮只管 start / stop：产物插入对话交给下面观察 `recordingResult` 的唯一入口。
 * 按钮自己再调一次 insertRecording 会让手动停止的那次插两遍。
 */
async function handleToggleRecord(): Promise<void> {
  if (!recordingActive.value) {
    recordingNotice.value = "";
    await startRecording();
    return;
  }
  await stopRecording();
}

/**
 * 录制产物的唯一插入入口。
 *
 * 手动停止与到点自动结束都会让 `lastResult` 出现一个新对象，插入只在这里发生；
 * 去重按结果对象引用——每次 stop 都新造一个对象，同一件产物不会被两次 stop 各返回一遍，
 * 时间戳近似在跨秒或同秒连录时都分不开。
 * 后端把到点自动结束的产物放在「最近一次完成」槽位、只交一次，所以这里不需要额外轮询。
 */
let insertedRecording: BrowserRecordingResult | null = null;
watch(recordingResult, (next) => {
  if (!next || next === insertedRecording) return;
  insertedRecording = next;
  if (next.truncated) {
    // 降帧是质量问题，比「为什么停了」更该先说。
    recordingNotice.value = t("chat.browserPreview.recordingTruncated");
  } else if (recordingAutoStopped.value) {
    const limitMs = recordingMaxDurationMs.value || next.durationMs;
    recordingNotice.value = t("chat.browserPreview.recordingAutoStopped", {
      seconds: Math.max(1, Math.round(limitMs / 1000)),
    });
  }
  void insertRecording(next.path);
});

/**
 * 录制产物 → 对话。优先按路径读字节走附件通道；
 * 读不出来就退成一条指向文件的 `.md`（同一通道），并在提示行说清楚，不静默。
 *
 * 读字节是异步的（GIF 可能几 MB），读的过程中用户可能切走会话：
 * 发出前再核一次归属，避免把这一会话的录制插进另一会话的附件区。
 */
async function insertRecording(path: string): Promise<void> {
  const value = String(path || "").trim();
  if (!value) {
    recordingNotice.value = t("chat.browserPreview.recordingPathMissing");
    return;
  }
  const ownerConversationId = props.conversationId;
  const stillOwner = () => props.conversationId === ownerConversationId;
  const name = fileNameOf(value);
  try {
    const file = await recordingFileFromPath(value, name);
    if (!stillOwner()) {
      console.warn("[内置浏览器] 录制读字节期间已切会话，放弃插入", { conversationId: ownerConversationId });
      return;
    }
    emit("insertToChat", file);
    return;
  } catch (error) {
    console.warn("[内置浏览器] 录制文件读取失败，退回文件链接", { error });
  }
  if (!stillOwner()) return;
  const link = `[${name}](${value})`;
  emit("insertToChat", textAttachmentFile(`${name}.md`, `${link}\n`, "text/markdown"));
  recordingNotice.value = t("chat.browserPreview.recordingLinkFallback");
}

// 切会话换桶：旧会话的标注留在内存里，切回来还在。
// 浏览器状态同帧跟切：退订旧会话、重置状态，并把导航地址栏复位，不带上一会话的残留。
watch(
  () => props.conversationId,
  (id) => {
    setConversation(id);
    syncPreviewConversation();
    resetNavigation();
  },
  { immediate: true },
);

// 附件 → 画布：附件区删掉一条、或清空全部附件时，键从清单里消失，画布上对应选中框一并移除。
// 切会话同帧会换桶又换键清单，那一次跳过——删的是新会话的桶，旧桶标注不能被误伤（草稿恢复后还要在）。
let lastAttachedConversationId = props.conversationId;
watch(
  () => props.attachedSourceKeys,
  (next, previous) => {
    const conversationChanged = props.conversationId !== lastAttachedConversationId;
    lastAttachedConversationId = props.conversationId;
    if (conversationChanged || !previous) return;
    const removedIds = annotationIdsRemovedByMissingSourceKeys(annotations.value, previous, next);
    for (const id of removedIds) {
      removeAnnotation(id);
      if (activeId.value === id) activeId.value = "";
    }
  },
);

// 换档清空：页面坐标整套换了，旧框全部失效，留着只会误导；对应附件同样失效，一并删。
// 只跟后端返回的档位走，前端不记第二份设备档。
watch(selectedDevice, (next, previous) => {
  if (!previous || !next || next === previous) return;
  clearAnnotationsAndAttachments();
});

// 画面内容变了（不只是光标动了）→ 只标「可能已失效」，不替用户清掉。
watch(frame, (next, previous) => {
  if (!next || !previous) return;
  if (next.dataUrl === previous.dataUrl) return;
  markPossiblyStale();
});

// 换档之后，上一条一次性提示就过期了。录制提示不挂在这里：
// 刚停止录制时 `recording` 会从真变假，这个 watch 会把它自己刚设的提示当场清掉。
watch(selectedDevice, () => {
  recordingNotice.value = "";
});

void start();
</script>
