<template>
  <PopoverRoot :open="isOpen" @update:open="handleRootOpenChange">
    <PopoverAnchor as-child>
      <div
        v-bind="$attrs"
        class="relative"
        :class="rootClass"
        @mouseenter="handleRootMouseEnter"
        @mouseleave="handleRootMouseLeave"
      >
        <slot name="trigger" :open="isOpen" :toggle="toggle" :close="close" :openDropdown="openDropdown" />
      </div>
    </PopoverAnchor>

    <PopoverPortal :to="teleportTo" :disabled="!teleport && !sheet">
      <Transition name="pai-drawer-mask" :css="sheet" :appear="sheet">
        <div
          v-if="sheet && isOpen"
          class="fixed inset-0 z-[1190] pointer-events-auto bg-black/40"
          :data-theme="teleportTheme"
          @click="close"
        ></div>
      </Transition>
      <PopoverContent
        ref="panelRef"
        v-touch-tap
        data-pai-dropdown-panel
        :side="panelSide"
        align="start"
        :side-offset="GAP"
        :collision-padding="VIEWPORT_MARGIN"
        :avoid-collisions="true"
        :position-strategy="panelPositionStrategy"
        :class="panelClasses"
        :style="resolvedPanelStyle"
        :data-theme="teleport || sheet ? teleportTheme : undefined"
        @pointer-down-outside="handlePointerDownOutside"
        @open-auto-focus.prevent
        @close-auto-focus.prevent
        @mouseenter="handlePanelMouseEnter"
        @mouseleave="handlePanelMouseLeave"
      >
        <slot :close="close" :open="isOpen" />
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { PopoverAnchor, PopoverContent, PopoverPortal, PopoverRoot } from "reka-ui";

defineOptions({ inheritAttrs: false });
import { useTeleportTheme } from "../../../themes/use-teleport-theme";
import { vTouchTap } from "../touch/touch-tap";

const props = withDefaults(defineProps<{
  modelValue: boolean;
  disabled?: boolean;
  teleport?: boolean;
  teleportTo?: string | HTMLElement;
  matchTriggerWidth?: boolean;
  panelClass?: string;
  rootClass?: string;
  maxHeight?: number;
  placement?: "auto" | "top" | "bottom";
  /** 是否在悬停时自动展开 */
  openOnHover?: boolean;
  /** 悬停展开延迟毫秒数，默认 50ms */
  hoverOpenDelay?: number;
  /** 鼠标移出后关闭延迟毫秒数，默认 200ms */
  hoverCloseDelay?: number;
  /** 弹层主题，Teleport 到 body 后需要显式带上 */
  theme?: string;
  /** 手机窄屏形态：Teleport 面板改为底部上拉抽屉并带遮罩 */
  sheet?: boolean;
  /** 追加到面板上的内联样式（定位与尺寸变量仍由 Reka Popper 提供，这里只用于覆盖） */
  panelStyle?: Record<string, string>;
}>(), {
  disabled: false,
  teleport: false,
  teleportTo: "body",
  matchTriggerWidth: true,
  panelClass: "",
  panelStyle: undefined,
  rootClass: "",
  maxHeight: undefined,
  placement: "auto",
  openOnHover: false,
  hoverOpenDelay: 50,
  hoverCloseDelay: 200,
  theme: undefined,
  sheet: false,
});

const emit = defineEmits<{
  (e: "update:modelValue", value: boolean): void;
  (e: "open"): void;
  (e: "close"): void;
}>();

const panelRef = ref<InstanceType<typeof PopoverContent> | null>(null);

const isOpen = computed(() => Boolean(props.modelValue));
const teleportTheme = useTeleportTheme(() => props.theme);

const VIEWPORT_MARGIN = 12;
const GAP = 8;

const panelSide = computed<"top" | "bottom">(() => (props.placement === "top" ? "top" : "bottom"));
const panelPositionStrategy = computed<"fixed" | "absolute">(() => (props.teleport || props.sheet ? "fixed" : "absolute"));

/** 向上还是向下：按声明方向标记；实际溢出翻边由 Reka Popper 自动处理 */
const direction = computed<"up" | "down">(() => (props.placement === "top" ? "up" : "down"));

let hoverOpenTimer: ReturnType<typeof setTimeout> | null = null;
let hoverCloseTimer: ReturnType<typeof setTimeout> | null = null;

function clearHoverTimers() {
  if (hoverOpenTimer) {
    clearTimeout(hoverOpenTimer);
    hoverOpenTimer = null;
  }
  if (hoverCloseTimer) {
    clearTimeout(hoverCloseTimer);
    hoverCloseTimer = null;
  }
}

function handleRootMouseEnter() {
  if (!props.openOnHover || props.disabled) return;
  if (hoverCloseTimer) {
    clearTimeout(hoverCloseTimer);
    hoverCloseTimer = null;
  }
  if (isOpen.value) return;
  if (props.hoverOpenDelay <= 0) {
    openDropdown();
  } else {
    hoverOpenTimer = setTimeout(() => {
      openDropdown();
      hoverOpenTimer = null;
    }, props.hoverOpenDelay);
  }
}

function handleRootMouseLeave() {
  if (!props.openOnHover || props.disabled) return;
  if (hoverOpenTimer) {
    clearTimeout(hoverOpenTimer);
    hoverOpenTimer = null;
  }
  if (!isOpen.value) return;
  hoverCloseTimer = setTimeout(() => {
    close();
    hoverCloseTimer = null;
  }, props.hoverCloseDelay);
}

function handlePanelMouseEnter() {
  if (!props.openOnHover || props.disabled) return;
  if (hoverCloseTimer) {
    clearTimeout(hoverCloseTimer);
    hoverCloseTimer = null;
  }
}

function handlePanelMouseLeave() {
  if (!props.openOnHover || props.disabled) return;
  if (!isOpen.value) return;
  hoverCloseTimer = setTimeout(() => {
    close();
    hoverCloseTimer = null;
  }, props.hoverCloseDelay);
}

function openDropdown() {
  if (props.disabled) return;
  if (isOpen.value) return;
  emit("update:modelValue", true);
  emit("open");
}

function close() {
  clearHoverTimers();
  if (!isOpen.value) return;
  emit("update:modelValue", false);
  emit("close");
}

function toggle() {
  if (props.disabled) return;
  if (isOpen.value) close();
  else openDropdown();
}

function handleRootOpenChange(open: boolean) {
  if (open === isOpen.value) return;
  if (open) openDropdown();
  else close();
}

/**
 * 嵌套浮层（如面板内再打开的 PaiDropdown / 目录选择器 / 弹窗）的指针事件
 * 对 Reka 来说属于 outside；其中被标记的浮层不应把外层一起关掉。
 */
function handlePointerDownOutside(event: Event) {
  const customEvent = event as { detail?: { originalEvent?: Event }; preventDefault?: () => void };
  const originalTarget = customEvent.detail?.originalEvent?.target;
  if (originalTarget instanceof Element && originalTarget.closest("[data-pai-dropdown-panel], [data-pai-floating-layer], dialog[open]")) {
    customEvent.preventDefault?.();
  }
}

const panelClasses = computed(() => {
  if (props.sheet) {
    return [
      "pai-dropdown-sheet pointer-events-auto fixed inset-x-0 bottom-0 z-[1200] flex max-h-[65vh] w-full flex-col overflow-hidden rounded-t-[20px] border border-base-300/80 bg-base-100/95 pb-[max(0.25rem,env(safe-area-inset-bottom))] text-base-content shadow-2xl backdrop-blur-md",
      props.panelClass,
    ];
  }
  return [
    "pai-dropdown-panel pointer-events-auto z-[1300] overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl",
    props.panelClass,
  ];
});

/**
 * 尺寸与定位交给 Reka Popover（内部基于 Floating UI）：
 * 可用宽高由 Popper 写入 CSS 变量，面板只按变量约束，空间不足时内部滚动承接。
 */
const resolvedPanelStyle = computed<Record<string, string> | undefined>(() => {
  if (props.sheet) return undefined;
  const style: Record<string, string> = {
    maxHeight: props.maxHeight
      ? `min(${props.maxHeight}px, var(--reka-popover-content-available-height))`
      : "var(--reka-popover-content-available-height)",
    maxWidth: "var(--reka-popover-content-available-width)",
  };
  // 只有 teleport 面板锁触发宽度；inline 面板仍按 panel-class 自适应内容
  if (props.teleport && props.matchTriggerWidth) style.width = "var(--reka-popover-trigger-width)";
  return { ...style, ...(props.panelStyle || {}) };
});

/** 暴露给调用方的刷新入口；Reka Popper 自带 autoUpdate，保留签名兼容旧调用 */
function refreshPosition() {
  return Promise.resolve();
}

onBeforeUnmount(clearHoverTimers);

defineExpose({
  refreshPosition,
  direction,
  isOpen,
  /** 当前面板元素，供调用方测量高度等 */
  panelElement: () => panelRef.value?.$el ?? null,
});
</script>

<style scoped>
/* 底部抽屉：打开上滑、遮罩淡入淡出。桌面浮层由 Reka Presence 挂载，淡入用 data-state 动画。 */
.pai-dropdown-panel[data-state="open"] {
  animation: pai-dropdown-fade 0.18s ease;
}
.pai-dropdown-sheet[data-state="open"] {
  animation: pai-drawer-up 0.22s ease-out;
}
.pai-drawer-enter-active,
.pai-drawer-leave-active,
.pai-drawer-mask-enter-active,
.pai-drawer-mask-leave-active {
  transition: opacity 0.2s ease;
}
.pai-drawer-enter-from,
.pai-drawer-leave-to,
.pai-drawer-mask-enter-from,
.pai-drawer-mask-leave-to {
  opacity: 0;
}
@keyframes pai-dropdown-fade {
  from {
    opacity: 0;
  }
  to {
    opacity: 1;
  }
}
@keyframes pai-drawer-up {
  from {
    transform: translateY(100%);
  }
  to {
    transform: translateY(0);
  }
}
@media (prefers-reduced-motion: reduce) {
  .pai-dropdown-panel[data-state="open"],
  .pai-dropdown-sheet[data-state="open"],
  .pai-drawer-enter-active,
  .pai-drawer-leave-active,
  .pai-drawer-mask-enter-active,
  .pai-drawer-mask-leave-active {
    animation: none;
    transition: none;
  }
}
</style>

<style>
/* 手机底部上拉抽屉：外层是 Reka Popper 的定位容器，整层改成贴底全宽 */
[data-reka-popper-content-wrapper]:has(> .pai-dropdown-sheet) {
  position: fixed !important;
  left: 0 !important;
  right: 0 !important;
  top: auto !important;
  bottom: 0 !important;
  width: 100vw !important;
  min-width: 0 !important;
  transform: none !important;
}
</style>
