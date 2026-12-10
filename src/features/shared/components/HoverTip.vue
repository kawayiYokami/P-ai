<template>
  <span
    ref="anchorRef"
    class="inline-flex"
    @mouseenter="scheduleShow"
    @mouseleave="hide"
    @focusin="scheduleShow"
    @focusout="hide"
  >
    <slot />
  </span>

  <!--
    悬停提示必须 Teleport 到 body 并用 fixed 定位：
    纯 CSS 伪元素（daisyUI tooltip / data-tip）是锚点的伪元素，
    祖先只要有 overflow: hidden 或滚动容器就会被整块裁剪掉。
    这里与 ConversationPeekCard、EcallDropdown 的 teleport 面板同一套逃逸做法。
  -->
  <Teleport to="body">
    <div
      v-if="visible && text"
      ref="floatingRef"
      class="pointer-events-none fixed z-[1300] max-w-[min(20rem,calc(100vw-16px))] whitespace-pre-line rounded-lg border border-base-300 bg-base-100 px-2.5 py-1.5 text-left text-xs leading-relaxed text-base-content shadow-lg"
      :style="floatingStyles"
      role="tooltip"
    >{{ text }}</div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { autoUpdate, flip, offset, shift, useFloating } from "@floating-ui/vue";
import type { Placement } from "@floating-ui/vue";

const props = withDefaults(
  defineProps<{
    text: string;
    delay?: number;
    placement?: "top" | "bottom";
  }>(),
  {
    delay: 180,
    placement: "top",
  },
);

const anchorRef = ref<HTMLElement | null>(null);
const floatingRef = ref<HTMLElement | null>(null);
const visible = ref(false);
let showTimer: ReturnType<typeof setTimeout> | null = null;

/** 定位交给 floating-ui：fixed 逃出祖先裁剪，flip 翻边，shift 贴视口 */
const { floatingStyles } = useFloating(anchorRef, floatingRef, {
  strategy: "fixed",
  placement: computed<Placement>(() => props.placement),
  whileElementsMounted: (...args) => autoUpdate(...args),
  middleware: [offset(6), flip({ padding: 8 }), shift({ padding: 8 })],
});

function clearShowTimer() {
  if (showTimer !== null) {
    clearTimeout(showTimer);
    showTimer = null;
  }
}

function scheduleShow() {
  if (!props.text) return;
  clearShowTimer();
  showTimer = setTimeout(() => {
    showTimer = null;
    visible.value = true;
  }, props.delay);
}

function hide() {
  clearShowTimer();
  visible.value = false;
}

onBeforeUnmount(clearShowTimer);
</script>
