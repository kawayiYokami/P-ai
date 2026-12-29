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
    这里与 ConversationPeekCard、PaiDropdown 的 teleport 面板同一套逃逸做法。

    纯文本走 text（带内边距与 pre-line），结构化卡片走 #content 插槽：
    外框、定位与最大宽度仍归这里，卡片自己只排内部内容。
  -->
  <Teleport to="body">
    <div
      v-if="visible && hasContent"
      ref="floatingRef"
      class="pointer-events-none fixed z-[1300] rounded-lg border border-base-300 bg-base-100 text-left text-xs leading-relaxed text-base-content shadow-lg"
      :class="hasRichContent
        ? 'w-[min(20rem,calc(100vw-16px))]'
        : 'max-w-[min(20rem,calc(100vw-16px))] whitespace-pre-line px-2.5 py-1.5'"
      :style="floatingStyles"
      role="tooltip"
    >
      <slot v-if="hasRichContent" name="content" />
      <template v-else>{{ text }}</template>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, useSlots } from "vue";
import { autoUpdate, flip, offset, shift, useFloating } from "@floating-ui/vue";
import type { Placement } from "@floating-ui/vue";

const props = withDefaults(
  defineProps<{
    text?: string;
    delay?: number;
    placement?: "top" | "bottom";
  }>(),
  {
    text: "",
    delay: 180,
    placement: "top",
  },
);

const slots = useSlots();
const hasRichContent = computed(() => Boolean(slots.content));
const hasContent = computed(() => hasRichContent.value || Boolean(props.text));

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
  if (!hasContent.value) return;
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
