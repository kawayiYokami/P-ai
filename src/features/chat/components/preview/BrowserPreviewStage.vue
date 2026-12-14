<template>
  <div ref="stageRef" class="browser-preview-stage relative h-full w-full overflow-hidden">
    <div class="absolute inset-0 flex items-center justify-center p-2">
      <img
        v-if="props.frame"
        ref="imageRef"
        class="browser-preview-image block max-h-full max-w-full select-none"
        :class="props.switching ? '' : interactionCursorClass"
        :src="props.frame.dataUrl"
        alt=""
        draggable="false"
        @load="measure"
        @click="handleImageClick"
        @pointerdown="handlePointerDown"
        @pointermove="handleHoverPointerMove"
        @pointerleave="handleHoverPointerLeave"
      />
    </div>

    <!--
      叠加层的位置和尺寸取的是 img 元素的盒子（measure 量出来的），不靠 CSS 百分比对齐。
      它盖住的那块矩形正好等于画面绘制区域，所以叠加层里的 (0,0) 就是画面左上角。
    -->
    <BrowserPreviewOverlay
      v-if="overlayVisible"
      :style="overlayStyle"
      :scale="scale"
      :cursor="cursorPoint"
      :annotations="props.annotations"
      :active-id="props.activeId"
    />

    <!--
      捕获模式悬停预览框：指针在哪、框就在哪，纯展示不抢事件（pointer-events: none）。
      只在 pick 模式活着，与草稿框（形状模式）、文字输入框（text 模式）天然互斥；
      z 层级压在标注层之上、文字输入框（z-20）之下。
    -->
    <div
      v-if="hoverBoxStyle && hoverPreview"
      class="browser-preview-hover pointer-events-none absolute z-10"
      :style="hoverBoxStyle"
    >
      <span
        v-if="hoverPreview?.label && hoverLabelStyle"
        class="browser-preview-hover-label absolute"
        :style="hoverLabelStyle"
      >{{ hoverPreview?.label }}</span>
    </div>

    <!--
      拖拽中的草稿框。只活在手势期间，不进标注数据——
      松手前它还只是一次未完成的操作，撤销栈不该看见它。
    -->
    <div
      v-if="draftStyle"
      class="browser-preview-draft pointer-events-none absolute"
      :class="props.mode === 'ellipse' ? 'is-ellipse' : ''"
      :style="draftStyle"
    />

    <!--
      文字输入框：落在点中的位置上，帧在它下面继续推。
      放在 stage 而不是叠加层里——叠加层整层 `pointer-events: none`，输入框要真实焦点。
    -->
    <BrowserPreviewTextInput
      v-if="textDraft"
      :left="textDraft.left"
      :top="textDraft.top"
      :draft-id="textDraft.draftId"
      :font-size="textInputFontSize"
      @confirm="handleTextConfirm"
      @cancel="handleTextCancel"
    />

    <div
      v-if="!props.frame"
      class="pointer-events-none absolute inset-0 flex items-center justify-center px-6 text-center text-xs text-base-content/55"
    >
      {{ props.waitingText }}
    </div>
    <div
      v-else-if="props.switching"
      class="pointer-events-none absolute inset-0 flex items-center justify-center bg-base-100/75 px-6 text-center text-xs text-base-content/70"
    >
      {{ props.switchingText }}
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * 画面区：一张 `img` + 一层叠加层。
 *
 * 比例只有一个来源：`img` 的盒子。所以 `img` 必须用 `max-width/max-height: 100%` +
 * `width/height: auto`（`block` + `max-*` 就够），绝不写 `width: 100%`——
 * 一旦盒子和绘制区域不相等，所有框都会按错误的比例铺开。
 *
 * 本组件唯一算坐标的地方是 `scale`（调 `previewScale`）、点击/拖拽回算（调 `toPagePoint`）
 * 与拖拽判定（`resolveDragAction`），都不在这里重新展开成乘法。
 *
 * 五种模式的取舍：`touch` / `pick` 只认点击，`rect` / `ellipse` / `text` 只认落点或拖拽。
 * 拖拽期间绝不 `emit("tap")`——不然一次拖框会顺手把刚圈住的东西点走。
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { BrowserFrame, BrowserInteractionMode } from "../../composables/use-browser-preview";
import type { BrowserAnnotation, BrowserDrawnShape } from "../../composables/use-browser-annotations";
import {
  ANNOTATION_TEXT_FONT_PAGE_PX,
  MIN_SHAPE_PAGE_PX,
} from "../../composables/use-browser-annotations";
import type { PagePoint, PageRect } from "../../utils/browser-preview-geometry";
import {
  clampPagePoint,
  previewScale,
  resolveDragAction,
  toPagePoint,
  toStageBox,
  toStagePoint,
} from "../../utils/browser-preview-geometry";
import type { BrowserTextDraft } from "../../utils/browser-preview-text-draft";
import { resolveTextDraftCommit } from "../../utils/browser-preview-text-draft";
import {
  BrowserHoverGate,
  HOVER_LABEL_HEIGHT,
  estimateHoverLabelWidth,
  resolveHoverLabelPosition,
  type BrowserHoverElementResult,
  type HoverRequest,
} from "../../utils/browser-preview-hover";
import { invokeTauri } from "../../../../services/tauri-api";
import BrowserPreviewOverlay from "./BrowserPreviewOverlay.vue";
import BrowserPreviewTextInput from "./BrowserPreviewTextInput.vue";

const props = defineProps<{
  frame: BrowserFrame | null;
  annotations: BrowserAnnotation[];
  activeId: string;
  /** 换档中：旧帧留着，叠加层整层隐藏（旧坐标对应旧 viewport，继续画一定是错的）。 */
  switching: boolean;
  switchingText: string;
  waitingText: string;
  /**
   * 手势语义：`touch` 真的点页面，`pick` 选元素，`rect` / `ellipse` 拖出包围盒，`text` 落点打字。
   * 五种模式共用同一套坐标换算，区别只在「手势结束后回什么事件」。
   */
  mode?: BrowserInteractionMode;
  /** 当前会话 id：悬停查元素按会话取实例，由面板现成的 prop 传进来。 */
  conversationId?: string;
}>();

const emit = defineEmits<{
  (e: "pick", point: { x: number; y: number }): void;
  (e: "tap", point: { x: number; y: number }): void;
  (e: "shape", payload: { shape: BrowserDrawnShape; rect: PageRect }): void;
  (e: "text", payload: { point: PagePoint; text: string }): void;
}>();

/** 形状类模式：只认落点或拖拽，点一下不转发页面。 */
function isShapeMode(mode: BrowserInteractionMode): boolean {
  return mode === "rect" || mode === "ellipse" || mode === "text";
}

/** 捕获与形状模式都用十字准星，触摸模式用普通指针——光标本身就是模式提示。 */
const interactionCursorClass = computed(() =>
  (props.mode ?? "touch") === "touch" ? "cursor-pointer" : "cursor-crosshair",
);

const stageRef = ref<HTMLElement | null>(null);
const imageRef = ref<HTMLImageElement | null>(null);
/** img 盒子相对 stage 的位置与尺寸；叠加层按它定位。 */
const imageBox = ref({ left: 0, top: 0, width: 0, height: 0 });

const scale = computed(() => {
  if (!props.frame) return 0;
  return previewScale(
    { width: imageBox.value.width, height: imageBox.value.height },
    { width: props.frame.width, height: props.frame.height },
  );
});

const overlayVisible = computed(() => !!props.frame && !props.switching && scale.value > 0);
const cursorPoint = computed(() => props.frame?.cursor ?? null);

const overlayStyle = computed(() => ({
  left: `${imageBox.value.left}px`,
  top: `${imageBox.value.top}px`,
  width: `${imageBox.value.width}px`,
  height: `${imageBox.value.height}px`,
}));

/** 拖拽起点与当前点，都是页面坐标。松手即清，不留给下一帧。 */
const dragStart = ref<PagePoint | null>(null);
const dragCurrent = ref<PagePoint | null>(null);
/** 正在拖的那个指针 id，用于 pointer capture。 */
let dragPointerId: number | null = null;

/** 文字输入框：落点（页面坐标）+ 浮动位置（stage 像素）+ 草稿版本号。 */
const textDraft = ref<BrowserTextDraft | null>(null);
let textDraftSeed = 0;

/** 输入框宽度，用来把靠右边缘的落点挪回画布内。与组件里的宽度保持一致。 */
const TEXT_INPUT_WIDTH = 200;

const textInputFontSize = computed(() =>
  Math.max(11, ANNOTATION_TEXT_FONT_PAGE_PX * (scale.value || 1)),
);

/** 草稿框：跟随手势实时长出来，松手后才变成一条标注。 */
const draftStyle = computed<Record<string, string> | null>(() => {
  const start = dragStart.value;
  const current = dragCurrent.value;
  const currentScale = scale.value;
  if (!start || !current || currentScale <= 0) return null;
  const a = toStagePoint(start, currentScale);
  const b = toStagePoint(current, currentScale);
  const left = imageBox.value.left + Math.min(a.x, b.x);
  const top = imageBox.value.top + Math.min(a.y, b.y);
  const width = Math.abs(b.x - a.x);
  const height = Math.abs(b.y - a.y);
  if (width <= 0 && height <= 0) return null;
  return {
    left: `${left}px`,
    top: `${top}px`,
    width: `${width}px`,
    height: `${height}px`,
  };
});

let observer: ResizeObserver | null = null;

function measure(): void {
  const image = imageRef.value;
  const stage = stageRef.value;
  if (!image || !stage) {
    imageBox.value = { left: 0, top: 0, width: 0, height: 0 };
    return;
  }
  const imageRect = image.getBoundingClientRect();
  const stageRect = stage.getBoundingClientRect();
  const next = {
    left: imageRect.left - stageRect.left,
    top: imageRect.top - stageRect.top,
    width: imageRect.width,
    height: imageRect.height,
  };
  const current = imageBox.value;
  // 亚像素级抖动不重渲染叠加层，避免每秒一帧时整层跟着闪。
  if (
    Math.abs(current.left - next.left) < 0.5
    && Math.abs(current.top - next.top) < 0.5
    && Math.abs(current.width - next.width) < 0.5
    && Math.abs(current.height - next.height) < 0.5
  ) {
    return;
  }
  imageBox.value = next;
}

/** 指针事件 → 页面坐标。比例还没量出来时返回 null（首帧未到）。 */
function pointFromEvent(event: PointerEvent | MouseEvent): PagePoint | null {
  const image = imageRef.value;
  const currentScale = scale.value;
  if (!image || currentScale <= 0) return null;
  const rect = image.getBoundingClientRect();
  return toPagePoint(
    { x: event.clientX - rect.left, y: event.clientY - rect.top },
    currentScale,
  );
}

/**
 * 拖拽路径上的点：先换算再钳进帧范围。
 *
 * 指针可以拖到图片外面（监听在 window 上），不钳位会画出越过右/下边缘的框：
 * 合成 PNG 静默裁掉，清单却写着超出画面尺寸的坐标。
 */
function dragPointFromEvent(event: PointerEvent): PagePoint | null {
  const point = pointFromEvent(event);
  if (!point || !props.frame) return point;
  return clampPagePoint(point, { width: props.frame.width, height: props.frame.height });
}

function detachDragListeners(): void {
  window.removeEventListener("pointermove", handlePointerMove);
  window.removeEventListener("pointerup", handlePointerUp);
  window.removeEventListener("pointercancel", handlePointerCancel);
  if (dragPointerId !== null) {
    if (imageRef.value?.hasPointerCapture?.(dragPointerId)) {
      imageRef.value.releasePointerCapture(dragPointerId);
    }
    dragPointerId = null;
  }
}

function clearDrag(): void {
  dragStart.value = null;
  dragCurrent.value = null;
}

function handlePointerMove(event: PointerEvent): void {
  if (dragPointerId !== null && event.pointerId !== dragPointerId) return;
  const point = dragPointFromEvent(event);
  if (!point) return;
  dragCurrent.value = point;
}

/**
 * `pointercancel` 不是松手：触摸被滚动接管、系统手势插进来时都会发它。
 * 这种手势已经作废，只清状态，绝不能落库一个画到一半的框。
 */
function handlePointerCancel(event: PointerEvent): void {
  if (dragPointerId !== null && event.pointerId !== dragPointerId) return;
  detachDragListeners();
  clearDrag();
}

function handlePointerUp(event: PointerEvent): void {
  if (dragPointerId !== null && event.pointerId !== dragPointerId) return;
  detachDragListeners();
  const start = dragStart.value;
  const current = dragCurrent.value;
  clearDrag();
  if (!start || !current) return;
  // 只在形状类模式里可能走到这里；判定交给纯函数，阈值口径与 addShape 同一套。
  const action = resolveDragAction(start, current, MIN_SHAPE_PAGE_PX);
  if (action.kind !== "drag") return;
  const mode = props.mode ?? "touch";
  if (mode !== "rect" && mode !== "ellipse") return;
  emit("shape", { shape: mode, rect: action.rect });
}

function handlePointerDown(event: PointerEvent): void {
  if (props.switching) return;
  if (event.button !== 0) return;
  const mode = props.mode ?? "touch";
  if (!isShapeMode(mode)) return;
  const point = pointFromEvent(event);
  if (!point) return;
  // 文字不是拖出来的：落点就是位置，内容在输入框里敲。
  if (mode === "text") {
    openTextInput(point);
    return;
  }
  dragStart.value = clampPagePoint(point, {
    width: props.frame?.width ?? 0,
    height: props.frame?.height ?? 0,
  });
  dragCurrent.value = dragStart.value;
  dragPointerId = event.pointerId;
  // 指针捕获：在窗口外松开鼠标时 `pointerup` 仍会回到这个元素上，
  // 否则监听收不到松手，草稿框会跟着鼠标漂到下一次按下才自愈。
  try {
    imageRef.value?.setPointerCapture?.(event.pointerId);
  } catch {
    // 捕获拿不到不影响主流程：window 上的监听仍在兜底。
  }
  // 拖拽期间帧还在下面每 66ms 换一次 src，指针事件挂 window 上，
  // 否则 img 重挂 src 时拖拽就断了。
  window.addEventListener("pointermove", handlePointerMove);
  window.addEventListener("pointerup", handlePointerUp);
  window.addEventListener("pointercancel", handlePointerCancel);
  event.preventDefault();
}

function openTextInput(point: PagePoint): void {
  const currentScale = scale.value;
  if (currentScale <= 0) return;
  const stagePoint = toStagePoint(point, currentScale);
  const stageWidth = stageRef.value?.getBoundingClientRect().width ?? 0;
  const preferredLeft = imageBox.value.left + stagePoint.x;
  // 靠右边缘时把输入框挪回画布内，不然它会被 stage 的 overflow:hidden 裁掉一半。
  const maxLeft = Math.max(0, stageWidth - TEXT_INPUT_WIDTH - 4);
  textDraftSeed += 1;
  textDraft.value = {
    draftId: `browser-text-draft-${textDraftSeed}`,
    point,
    left: Math.min(preferredLeft, maxLeft),
    top: imageBox.value.top + stagePoint.y,
  };
}

/**
 * 输入框结算。只结算「发起它的那份草稿」——输入框被复用时，
 * 旧输入框的失焦 confirm 会晚于新草稿创建，按版本号挡掉才不会把文字落到新落点上。
 */
function handleTextConfirm(payload: { draftId: string; text: string }): void {
  const draft = textDraft.value;
  const settled = resolveTextDraftCommit(draft, payload);
  if (!settled) {
    // 版本对不上：这是上一份草稿的迟到结算，不能动当前这份。
    if (draft && payload?.draftId === draft.draftId) textDraft.value = null;
    return;
  }
  textDraft.value = null;
  emit("text", { point: settled.draft.point, text: settled.text });
}

function handleTextCancel(payload: { draftId: string }): void {
  const draft = textDraft.value;
  if (!draft || payload?.draftId !== draft.draftId) return;
  textDraft.value = null;
}

/**
 * 捕获模式悬停预览：指针移动只喂给节流闸口（browser-preview-hover），闸口决定发不发
 * `browser_hover_element`。失败静默清框——点在空白处取不到元素是常态，不是错误。
 * 离开画布、换模式、换档时整套作废（clearHoverPreview），在途结果凭序号认不出来。
 */
const hoverPreview = ref<{ rect: PageRect; label: string } | null>(null);
const hoverGate = new BrowserHoverGate();
let hoverFlushTimer: ReturnType<typeof setTimeout> | null = null;

const hoverBoxStyle = computed<Record<string, string> | null>(() => {
  const preview = hoverPreview.value;
  if (!preview || scale.value <= 0) return null;
  const box = toStageBox(preview.rect, scale.value);
  return {
    left: `${imageBox.value.left + box.left}px`,
    top: `${imageBox.value.top + box.top}px`,
    width: `${box.width}px`,
    height: `${box.height}px`,
  };
});

const hoverLabelStyle = computed<Record<string, string> | null>(() => {
  const preview = hoverPreview.value;
  if (!preview || !preview.label || scale.value <= 0) return null;
  const box = toStageBox(preview.rect, scale.value);
  const position = resolveHoverLabelPosition(
    box,
    { width: estimateHoverLabelWidth(preview.label), height: HOVER_LABEL_HEIGHT },
    { width: imageBox.value.width, height: imageBox.value.height },
  );
  return {
    left: `${position.left - box.left}px`,
    top: `${position.top - box.top}px`,
    maxWidth: `${imageBox.value.width}px`,
  };
});

function clearHoverFlushTimer(): void {
  if (hoverFlushTimer !== null) {
    clearTimeout(hoverFlushTimer);
    hoverFlushTimer = null;
  }
}

function clearHoverPreview(): void {
  hoverGate.reset();
  clearHoverFlushTimer();
  hoverPreview.value = null;
}

function scheduleHoverFlush(): void {
  clearHoverFlushTimer();
  const delay = hoverGate.delayUntilFlush(performance.now());
  if (delay === null) return;
  hoverFlushTimer = setTimeout(() => {
    hoverFlushTimer = null;
    const next = hoverGate.flush(performance.now());
    if (next) void sendHoverRequest(next);
  }, delay);
}

/** 当前会话 id（修剪后）；空串表示没有会话，悬停查询不发请求。 */
function resolveConversationId(): string {
  return String(props.conversationId ?? "").trim();
}

async function sendHoverRequest(request: HoverRequest): Promise<void> {
  const conversationId = resolveConversationId();
  let result: BrowserHoverElementResult | null = null;
  let failed = false;
  if (!conversationId) {
    // 没有会话就不发请求；仍要走完 gate 的 complete，否则在途序号占着门不放，后续移动全部卡住。
    failed = true;
  } else {
    try {
      result = await invokeTauri<BrowserHoverElementResult | null>("browser_hover_element", {
        x: request.point.x,
        y: request.point.y,
        conversationId,
      });
    } catch {
      failed = true;
    }
  }
  const completion = hoverGate.complete(request.seq, performance.now());
  // 等待期间切了会话：旧会话的结果不落地（序号作废之外的第二道闸）。
  if (completion.accepted && resolveConversationId() === conversationId) {
    const rect = !failed && result?.rect && result.rect.width > 0 && result.rect.height > 0 ? result.rect : null;
    hoverPreview.value = rect ? { rect, label: String(result?.label ?? "") } : null;
  }
  if (completion.next) {
    void sendHoverRequest(completion.next);
    return;
  }
  scheduleHoverFlush();
}

function handleHoverPointerMove(event: PointerEvent): void {
  if ((props.mode ?? "touch") !== "pick" || props.switching || !props.frame) return;
  if (!resolveConversationId()) return;
  const point = pointFromEvent(event);
  if (!point) return;
  const request = hoverGate.move(point, performance.now(), true);
  if (request) {
    void sendHoverRequest(request);
    return;
  }
  scheduleHoverFlush();
}

function handleHoverPointerLeave(): void {
  clearHoverPreview();
}

function handleImageClick(event: MouseEvent): void {
  if (props.switching) return;
  const mode = props.mode ?? "touch";
  // 形状类模式的点击不转发页面：一次拖框顺手点走页面上的东西是最坏的体验。
  if (isShapeMode(mode)) return;
  const point = pointFromEvent(event);
  if (!point) return;
  // 两种模式点同一套坐标，区别只在「点了之后做什么」：操作页面，还是圈元素。
  if (mode === "pick") {
    emit("pick", point);
    return;
  }
  emit("tap", point);
}

onMounted(() => {
  measure();
  if (typeof ResizeObserver !== "undefined") {
    observer = new ResizeObserver(() => measure());
    if (imageRef.value) observer.observe(imageRef.value);
  }
  window.addEventListener("resize", measure);
});

// 首帧到达前 img 还不存在（v-if），所以观察目标得跟着 ref 走，不能只在 onMounted 挂一次。
watch(imageRef, (next, previous) => {
  if (previous) observer?.unobserve(previous);
  if (next) {
    observer?.observe(next);
    measure();
  }
});

onBeforeUnmount(() => {
  observer?.disconnect();
  observer = null;
  detachDragListeners();
  clearHoverPreview();
  window.removeEventListener("resize", measure);
});

// 换帧后先等 DOM 更新再量：新图的固有尺寸可能和旧图不同（换档），盒子会跟着变。
watch(
  () => props.frame ? `${props.frame.seq}` : "",
  () => {
    void nextTick(measure);
  },
);

// 换工具或换档时，画到一半的手势与输入框都作废：它们锚在旧模式下。
watch(
  () => props.mode,
  () => {
    dragStart.value = null;
    dragCurrent.value = null;
    textDraft.value = null;
    clearHoverPreview();
  },
);

watch(
  () => props.switching,
  (switching) => {
    if (!switching) return;
    dragStart.value = null;
    dragCurrent.value = null;
    textDraft.value = null;
    clearHoverPreview();
  },
);

// 切会话：悬停框锚在旧会话的页面上，整套作废；在途结果由序号闸门 + 会话 id 双重挡掉。
watch(
  () => props.conversationId,
  () => {
    clearHoverPreview();
  },
);

defineExpose({ measure });
</script>

<style scoped>
.browser-preview-image {
  /* 图片只缩不放：盒子即绘制区域，比例的唯一定义来自这里 */
  -webkit-user-drag: none;
  object-fit: contain;
}

/* 拖拽草稿：与最终标注同色同描边，只是还没有序号 */
.browser-preview-draft {
  border: 1px dashed #f59e0b;
  border-radius: 2px;
  background: rgba(245, 158, 11, 0.12);
}

.browser-preview-draft.is-ellipse {
  border-radius: 50%;
  border-style: solid;
  background: transparent;
}

/* 悬停预览：原生元素高亮走主色蓝，与用户落库标注的琥珀色分开——一眼能看出这是「正在指」还没成为标注 */
.browser-preview-hover {
  border: 1px solid var(--color-primary);
  border-radius: 2px;
  background: color-mix(in srgb, var(--color-primary) 16%, transparent);
}

.browser-preview-hover-label {
  padding: 1px 6px;
  border-radius: 2px;
  background: var(--color-primary);
  color: var(--color-primary-content);
  font-size: var(--app-text-caption-size);
  line-height: 16px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
</style>
