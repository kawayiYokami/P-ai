<template>
  <div class="flex justify-center">
    <div class="w-full max-w-3xl">
      <GalleryControls>
        <span class="text-xs text-base-content/60">当前模式：</span>
        <button
          v-for="item in MODES"
          :key="item.value"
          type="button"
          class="btn btn-xs"
          :class="mode === item.value ? 'btn-primary' : 'btn-ghost'"
          @click="mode = item.value"
        >
          {{ item.label }}
        </button>
      </GalleryControls>
      <!--
        三种形状的静态样例：叠在一张 320×200 的假画面上，比例取 1，
        这样每个框的像素位置与标注数据里的数字直接对得上，截图能当尺子用。
      -->
      <div
        id="floating-bar-demo-stage"
        class="relative flex h-[240px] flex-col items-center justify-center rounded-box border border-base-300 bg-base-200/40 text-xs text-base-content/40"
      >
        <div class="relative h-[200px] w-[320px] rounded-box bg-base-100 shadow-sm">
          <!-- 与真实 stage 一样，叠加层自己带明确的左/上/宽/高：文字标注的 max-width 按它的宽算 -->
          <BrowserPreviewOverlay
            :style="OVERLAY_STYLE"
            :scale="1"
            :cursor="null"
            :annotations="SAMPLE_ANNOTATIONS"
            active-id=""
          />
        </div>
        <BrowserPreviewFloatingBar
          :annotation-count="SAMPLE_ANNOTATIONS.length"
          :can-insert="true"
          :inserting="false"
          :ready="true"
          :capture-active="mode === 'pick'"
          :mode="mode"
          @undo="() => {}"
          @clear="() => {}"
          @insert="() => {}"
          @toggle-capture="toggleCapture"
          @mode="(next) => (mode = next)"
        />
      </div>
      <p class="mt-2 text-xs text-base-content/50">
        喂的是真实 `BrowserPreviewFloatingBar` 与 `BrowserPreviewOverlay`，回调原地丢弃。
        样例含元素框、矩形、椭圆、文字四条，序号按数组顺序 1..4。
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import GalleryControls from "../../../dev-gallery/GalleryControls.vue";
import type { BrowserAnnotation } from "../../composables/use-browser-annotations";
import type { BrowserInteractionMode } from "../../composables/use-browser-preview";
import BrowserPreviewFloatingBar from "./BrowserPreviewFloatingBar.vue";
import BrowserPreviewOverlay from "./BrowserPreviewOverlay.vue";

const MODES: { value: BrowserInteractionMode; label: string }[] = [
  { value: "touch", label: "触摸" },
  { value: "pick", label: "捕获" },
  { value: "rect", label: "矩形" },
  { value: "ellipse", label: "圆圈" },
  { value: "text", label: "文字" },
];

const mode = ref<BrowserInteractionMode>("touch");

/** 叠加层的盒子，等于那张 320×200 的假画面：真实 stage 也这样把盒子传下去。 */
const OVERLAY_STYLE = Object.freeze({
  left: "0px",
  top: "0px",
  width: "320px",
  height: "200px",
});

function toggleCapture(): void {
  mode.value = mode.value === "pick" ? "touch" : "pick";
}

/** 静态样例：页面坐标与这里写的像素一一对应（scale = 1）。 */
const SAMPLE_ANNOTATIONS: BrowserAnnotation[] = [
  {
    id: "sample-element",
    shape: "element",
    rect: { x: 24, y: 20, width: 180, height: 40 },
    label: '<button class="btn">',
    outerHtml: '<button class="btn">提交</button>',
    uid: "1:3",
  },
  {
    id: "sample-rect",
    shape: "rect",
    rect: { x: 40, y: 80, width: 120, height: 60 },
    label: "",
    outerHtml: "",
    uid: "",
  },
  {
    id: "sample-ellipse",
    shape: "ellipse",
    rect: { x: 180, y: 70, width: 110, height: 80 },
    label: "",
    outerHtml: "",
    uid: "",
  },
  {
    id: "sample-text",
    shape: "text",
    rect: { x: 36, y: 152, width: 0, height: 0 },
    text: "这里点了没反应",
    fontSize: 16,
    label: "",
    outerHtml: "",
    uid: "",
  },
];
</script>
