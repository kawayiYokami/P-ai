<template>
  <div class="flex justify-center">
    <div class="w-full max-w-3xl">
      <GalleryControls>
        <span class="text-xs text-base-content/60">面板宽度：</span>
        <button
          v-for="option in WIDTH_OPTIONS"
          :key="option"
          type="button"
          class="btn btn-xs"
          :class="demoWidth === option ? 'btn-primary' : 'btn-ghost'"
          @click="demoWidth = option"
        >
          {{ option }}
        </button>
        <span class="text-xs text-base-content/40">
          334 = 390 宽窗口下的右面板浮层宽度，390 = 右侧面板满宽
        </span>
      </GalleryControls>
      <div
        id="browser-preview-demo-frame"
        class="relative flex h-[720px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-100"
        :style="{ width: `min(${demoWidth}px, 100%)` }"
      >
        <BrowserPreviewPanel conversation-id="demo-browser-conversation" />
      </div>
      <p class="mt-2 text-xs text-base-content/50">
        喂的是真实 `BrowserPreviewPanel`，没有任何 mock 组件。运行在 demo 页里没有 Tauri 运行时，
        查不到浏览器状态，所以面板停在「模型还没开始用浏览器」这个空态：画面区是空态组件、
        顶栏与底栏的工具按钮全部 disabled。三块容器的结构与宽度与真机一致，几何以这个前提解读。
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import GalleryControls from "../../../dev-gallery/GalleryControls.vue";
import BrowserPreviewPanel from "./BrowserPreviewPanel.vue";

/** 334 是 390 宽窗口下右面板浮层的实际宽度；390 是面板满宽。 */
const WIDTH_OPTIONS = Object.freeze([334, 390, 560]);

const demoWidth = ref<number>(334);
</script>
