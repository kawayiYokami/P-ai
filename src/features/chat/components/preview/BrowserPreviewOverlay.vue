<template>
  <div class="browser-preview-overlay pointer-events-none absolute" :style="overlayVarStyle">
    <template v-for="entry in entries" :key="entry.item.id">
      <!--
        文字：直接铺一块半透明底的文字。序号角标贴在它左上角——
        序号是图和清单之间唯一的映射键，缺了它模型只能猜这段字对应图上哪里。
        被并进某个形状当说明的文字没有独立序号，也就不画角标。
      -->
      <div
        v-if="entry.item.shape === 'text'"
        class="browser-preview-text absolute"
        :class="entry.item.id === props.activeId ? 'is-active' : ''"
        :style="textBoxStyle(entry)"
        :title="annotationTitle(entry)"
      >
        <span v-if="orderOf(entry) > 0" class="browser-preview-annotation-order browser-preview-text-order">{{ orderOf(entry) }}</span>
        <span>{{ entry.item.text }}</span>
      </div>
      <!-- 椭圆：只描边不填充。填充会盖住被圈住的内容，而那正是用户要看的东西。 -->
      <div
        v-else-if="entry.item.shape === 'ellipse'"
        class="browser-preview-annotation browser-preview-ellipse absolute"
        :class="entry.item.id === props.activeId ? 'is-active' : ''"
        :style="annotationBoxStyle(entry)"
        :title="annotationTitle(entry)"
      >
        <span v-if="orderOf(entry) > 0" class="browser-preview-annotation-order">{{ orderOf(entry) }}</span>
      </div>
      <!-- 元素框与手画矩形：同一个观感，区别只在来源。 -->
      <div
        v-else
        class="browser-preview-annotation absolute"
        :class="entry.item.id === props.activeId ? 'is-active' : ''"
        :style="annotationBoxStyle(entry)"
        :title="annotationTitle(entry)"
      >
        <span v-if="orderOf(entry) > 0" class="browser-preview-annotation-order">{{ orderOf(entry) }}</span>
      </div>
    </template>
    <svg
      v-if="cursorPoint"
      class="browser-preview-cursor pointer-events-none absolute text-primary"
      :style="cursorStyle"
      viewBox="0 0 24 24"
      width="18"
      height="18"
      aria-hidden="true"
    >
      <path
        d="M4.037 4.688a.495.495 0 0 1 .651-.651l16 6.5a.5.5 0 0 1-.063.947l-6.124 1.58a2 2 0 0 0-1.438 1.435l-1.579 6.126a.5.5 0 0 1-.947.063z"
        fill="currentColor"
        stroke="rgba(255,255,255,0.9)"
        stroke-width="1.2"
        stroke-linejoin="round"
      />
    </svg>
  </div>
</template>

<script setup lang="ts">
/**
 * 画面上的叠加层：光标、标注。纯展示，不读父组件状态、不算比例、不发命令。
 *
 * 唯一的几何输入是 `scale`（由 `BrowserPreviewStage` 算一次传下来），
 * 所有盒子都交给 `toStageBox` / `toStagePoint`——这里不许出现第二套换算。
 * 命中检测也不在这里做：整层 `pointer-events: none`，点击由 stage 的 `img` 统一接，
 * 否则「点框」与「点画面」会形成两套坐标口径。
 *
 * 自己的尺寸与位置由父组件通过 `:style` 传进来（正好等于图片元素的盒子），
 * 所以本组件的 `left: 0 / top: 0` 就是画面左上角。
 */
import { computed } from "vue";
import type { BrowserCursor } from "../../composables/use-browser-preview";
import type { BrowserAnnotation } from "../../composables/use-browser-annotations";
import {
  ANNOTATION_TEXT_FONT_PAGE_PX,
  annotationNumbering,
} from "../../composables/use-browser-annotations";
import { toStageBox, toStagePoint } from "../../utils/browser-preview-geometry";
import { BROWSER_ANNOTATION_COLOR } from "../../utils/browser-preview-capture";

const props = defineProps<{
  /** 页面坐标 → 面板像素的比例，由 stage 计算。 */
  scale: number;
  /** 从没点过时整个字段是 `null`，此时整块不渲染。 */
  cursor: BrowserCursor | null;
  annotations: BrowserAnnotation[];
  /** 最近一次选中的那条，画得更实一点。 */
  activeId: string;
}>();

type OverlayEntry = { item: BrowserAnnotation };

/** 与清单、合成图共用一套编号：文字被并进形状后就没有自己的号。 */
const numbering = computed<Record<string, number>>(() => annotationNumbering(props.annotations));

/** 整个数组按原顺序铺开；序号只给清单里出现的那几条。 */
const entries = computed<OverlayEntry[]>(
  () => props.annotations.map((item) => ({ item })),
);

function orderOf(entry: OverlayEntry): number {
  return numbering.value[entry.item.id] ?? 0;
}

/** 与合成图共用一个色值，界面看到的框和插进对话的图才是同一个东西。 */
const overlayVarStyle = Object.freeze({ "--bp-annotation-color": BROWSER_ANNOTATION_COLOR });

const cursorPoint = computed<BrowserCursor | null>(() => props.cursor ?? null);

const cursorStyle = computed(() => {
  const point = props.cursor;
  if (!point) return { left: "0px", top: "0px" };
  const stage = toStagePoint(point, props.scale);
  return { left: `${stage.x}px`, top: `${stage.y}px` };
});

/**
 * 悬停标题带上 uid：有 uid 才能在 browser_operate 脚本里用 `click "@uid"` 点回同一个元素，
 * 这条信息在界面上要看得见，不能只藏在插进对话的清单里。
 */
function annotationTitle(entry: OverlayEntry): string {
  const uid = String(entry.item.uid ?? "").trim();
  const label = entry.item.label || entry.item.outerHtml;
  return uid ? `${label} · uid=${uid}` : label;
}

function annotationBoxStyle(entry: OverlayEntry): Record<string, string> {
  const box = toStageBox(entry.item.rect, props.scale);
  return {
    left: `${box.left}px`,
    top: `${box.top}px`,
    width: `${box.width}px`,
    height: `${box.height}px`,
  };
}

/** 文字字号跟着 `scale` 走，所以面板缩放时字与图保持同一比例。 */
function textBoxStyle(entry: OverlayEntry): Record<string, string> {
  const stage = toStagePoint(entry.item.rect, props.scale);
  const fontSize = (Number(entry.item.fontSize) || ANNOTATION_TEXT_FONT_PAGE_PX) * props.scale;
  return {
    left: `${stage.x}px`,
    top: `${stage.y}px`,
    fontSize: `${Math.max(1, fontSize)}px`,
  };
}
</script>

<style scoped>
.browser-preview-annotation {
  border: 1px solid var(--bp-annotation-color, #f59e0b);
  border-radius: 2px;
  background: color-mix(in srgb, var(--bp-annotation-color, #f59e0b) 14%, transparent);
}

/* 椭圆：只描边不填充，被圈住的内容必须还能看清 */
.browser-preview-ellipse {
  border-radius: 50%;
  background: transparent;
}

/* 最近选中一条加粗描边：用户刚点的那个框要认得出来是「这个」 */
.browser-preview-annotation.is-active {
  border-width: 2px;
  box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.75);
}

/* 文字标注：半透明白底 + 描边，深浅页面上都读得出来 */
.browser-preview-text {
  max-width: 60%;
  padding: 1px 4px;
  border-radius: 2px;
  border: 1px solid transparent;
  background: rgba(255, 255, 255, 0.85);
  color: #1f2937;
  line-height: 1.35;
  white-space: pre-wrap;
  word-break: break-word;
  text-shadow: 0 1px 0 rgba(255, 255, 255, 0.8);
}

.browser-preview-text.is-active {
  border-color: var(--bp-annotation-color, #f59e0b);
}

/* 序号圆点压在自己框的左上角上，与合成图里的角标位置一致 */
.browser-preview-annotation-order {
  position: absolute;
  left: 0;
  top: 0;
  min-width: 15px;
  height: 15px;
  padding: 0 4px;
  border-radius: 9999px;
  background: var(--bp-annotation-color, #f59e0b);
  color: #1f2937;
  font-size: var(--app-text-micro-size, 0.625rem);
  font-weight: 600;
  line-height: 15px;
  text-align: center;
  transform: translate(-50%, -50%);
}

/*
  文字块的角标：整块挪到文字上方，底边贴着文字块顶边，不压第一个字。
  必须写在 `.browser-preview-annotation-order` 之后——两者都是单类名选择器、同优先级，
  写在前面的那条会被后面的 `transform` 盖掉，角标就落回文字块左上角上。
  与合成图里文字角标上移一个 radius 的位置是同一种摆法。
 */
.browser-preview-text-order {
  transform: translate(-50%, -100%);
}

/* 光标锚点在箭尖，不是箭头盒子的左上角，所以往左上挪两像素 */
.browser-preview-cursor {
  transform: translate(-2px, -2px);
  filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.45));
}
</style>
