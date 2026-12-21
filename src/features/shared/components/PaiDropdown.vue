<template>
  <div
    ref="rootRef"
    class="relative"
    :class="rootClass"
    @mouseenter="handleRootMouseEnter"
    @mouseleave="handleRootMouseLeave"
  >
    <slot name="trigger" :open="isOpen" :toggle="toggle" :close="close" :openDropdown="openDropdown" />
    <!-- 非 Teleport：absolute 跟随 trigger，完全在文档流内 -->
    <Transition :name="transitionName">
      <div
        v-if="isOpen && !teleport"
        ref="inlinePanelRef"
        v-touch-tap
        data-pai-dropdown-panel
        class="z-30 overflow-hidden rounded-box border border-base-300 bg-base-100 shadow-xl"
        :class="panelClass"
        :style="resolvedPanelStyle"
        @mouseenter="handlePanelMouseEnter"
        @mouseleave="handlePanelMouseLeave"
      >
        <slot :close="close" :open="isOpen" />
      </div>
    </Transition>

    <!-- Teleport：fixed 脱离 overflow 裁剪，按视口定位；对话框已改为 :open 非 top layer，teleport 到 body 即可在最前；不使用 disabled 切换，避免关闭瞬间固定定位面板被移回原位导致瞬移到右边 -->
    <Teleport v-if="teleport" :to="teleportTo">
      <Transition name="pai-drawer-mask" :css="sheet" :appear="sheet">
        <div
          v-if="sheet && isOpen"
          class="fixed inset-0 z-[1190] pointer-events-auto bg-black/40"
          :data-theme="teleportTheme"
          @click="close"
        ></div>
      </Transition>
      <Transition :name="sheet ? 'pai-drawer' : transitionName" :css="sheet" :appear="sheet">
        <div
          v-if="isOpen"
          ref="teleportedPanelRef"
          v-touch-tap
          data-pai-dropdown-panel
          :class="[
            sheet
              ? 'pointer-events-auto fixed inset-x-0 bottom-0 z-[1200] flex max-h-[65vh] w-full flex-col overflow-hidden rounded-t-[20px] border border-base-300/80 bg-base-100/95 pb-[max(0.25rem,env(safe-area-inset-bottom))] text-base-content shadow-2xl backdrop-blur-md'
              : 'pointer-events-auto z-[1300] overflow-hidden rounded-box border border-base-300 bg-base-100 shadow-xl',
            panelClass,
          ]"
          :style="sheet ? undefined : resolvedPanelStyle"
          :data-theme="teleportTheme"
          @mouseenter="handlePanelMouseEnter"
          @mouseleave="handlePanelMouseLeave"
          @click.stop
        >
          <slot :close="close" :open="isOpen" />
        </div>
      </Transition>
    </Teleport>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { autoUpdate, flip, offset, shift, size, useFloating } from "@floating-ui/vue";
import type { Placement } from "@floating-ui/vue";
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
  /** 追加到面板上的内联样式（定位与尺寸变量仍由 PaiDropdown 提供，这里只用于覆盖） */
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

const rootRef = ref<HTMLElement | null>(null);
const inlinePanelRef = ref<HTMLElement | null>(null);
const teleportedPanelRef = ref<HTMLElement | null>(null);

const isOpen = computed(() => Boolean(props.modelValue));
const transitionName = computed(() => direction.value === "up" ? "pai-dropdown-up" : "pai-dropdown");

/** Teleport 面板的主题属性：皮肤激活时不挂预设 data-theme，直接继承根节点皮肤变量 */
const teleportTheme = useTeleportTheme(() => props.theme);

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

const VIEWPORT_MARGIN = 12;
const GAP = 8;

/**
 * 定位与尺寸全部交给 floating-ui，不再手算 left/top 与 max-height：
 * - `flip` 按真实溢出翻边，`shift` 贴边平移，`autoUpdate` 在滚动/尺寸/布局位移时重算
 * - `size` 把「与视口求交后的可用空间」写成 CSS 变量，面板只按变量约束，
 *   可用空间不足时由面板内部滚动承接，绝不撑到视口外
 * 手算那一版把「上限」写成了下限（最小 96px、最小宽 320px），空间不足时必然溢出。
 */
const { floatingStyles, placement: resolvedPlacement, update } = useFloating(
  rootRef,
  computed(() => (props.teleport ? teleportedPanelRef.value : inlinePanelRef.value)),
  {
    // teleport 面板脱离文档流，用 fixed 按视口定位；inline 面板仍挂在 root 内，
    // 用 absolute 让 floating-ui 以 offsetParent 为基准换算，祖先有 transform 也不会偏
    strategy: computed<"fixed" | "absolute">(() => (props.teleport ? "fixed" : "absolute")),
    placement: computed<Placement>(() => (props.placement === "top" ? "top-start" : "bottom-start")),
    whileElementsMounted: (...args) => autoUpdate(...args),
    middleware: computed(() => [
      offset(GAP),
      flip({ padding: VIEWPORT_MARGIN }),
      shift({ padding: VIEWPORT_MARGIN }),
      size({
        padding: VIEWPORT_MARGIN,
        apply({ elements, rects, availableWidth, availableHeight }) {
          const style = elements.floating.style;
          style.setProperty("--pai-dropdown-available-width", `${Math.round(availableWidth)}px`);
          style.setProperty("--pai-dropdown-available-height", `${Math.round(availableHeight)}px`);
          style.setProperty("--pai-dropdown-anchor-width", `${Math.round(rects.reference.width)}px`);
        },
      }),
    ]),
  },
);

/** 向上还是向下：跟随 flip 的实际结果，用于开合动画方向 */
const direction = computed<"up" | "down">(() =>
  (resolvedPlacement.value || "").startsWith("top") ? "up" : "down");

/** 尺寸只按可用空间取，允许配置更小的上限，不允许超过视口 */
const panelSizeStyle = computed<Record<string, string>>(() => {
  const availableHeight = "var(--pai-dropdown-available-height)";
  const style: Record<string, string> = {
    maxHeight: props.maxHeight ? `min(${props.maxHeight}px, ${availableHeight})` : availableHeight,
    maxWidth: "var(--pai-dropdown-available-width)",
  };
  // 只有 teleport 面板锁触发宽度；inline 面板历来按 panel-class 自适应内容，保持原样
  if (props.teleport && props.matchTriggerWidth) style.width = "var(--pai-dropdown-anchor-width)";
  return style;
});

/**
 * 面板最终样式：定位 + 尺寸 + 调用方追加样式。
 * 不用「等 isPositioned 再显示」那套：一旦定位没算成，面板会永远 hidden，
 * 表现就是点了完全没反应，比首帧闪一下糟糕得多。
 */
const resolvedPanelStyle = computed<Record<string, string>>(() => ({
  ...floatingStyles.value,
  ...panelSizeStyle.value,
  ...(props.panelStyle || {}),
}));

async function refreshPosition() {
  if (!isOpen.value) return;
  await nextTick();
  await update();
}

function handleDocumentPointerDown(event: PointerEvent) {
  if (!isOpen.value) return;
  const target = event.target as Node | null;
  if (!target) return;
  if (rootRef.value?.contains(target)) return;
  if (props.teleport && teleportedPanelRef.value?.contains(target)) return;
  if (!props.teleport && inlinePanelRef.value?.contains(target)) return;
  // 面板里再挂出的浮层（嵌套下拉、目录选择器、弹窗）同样渲染在 body：
  // 点它们不算点在外面，否则外层面板会在内层指针按下的瞬间卸载掉。
  if ((target as Element).closest?.("[data-pai-dropdown-panel], [data-pai-floating-layer], dialog[open]")) return;
  // 点击到 Teleport 面板内部已在上面 return，不会关闭；此处统一关闭
  close();
}

function handleKeydown(event: KeyboardEvent) {
  if (event.key === "Escape" && isOpen.value) {
    close();
  }
}

watch(() => isOpen.value, async (open) => {
  if (open) {
    await nextTick();
    await refreshPosition();
  }
});

watch(() => [props.teleport, props.teleportTo, props.maxHeight, props.placement] as const, () => {
  if (isOpen.value) void refreshPosition();
});

onMounted(() => {
  document.addEventListener("pointerdown", handleDocumentPointerDown);
  document.addEventListener("keydown", handleKeydown);
});

onBeforeUnmount(() => {
  clearHoverTimers();
  document.removeEventListener("pointerdown", handleDocumentPointerDown);
  document.removeEventListener("keydown", handleKeydown);
});

defineExpose({
  refreshPosition,
  direction,
  isOpen,
  /** 当前面板元素（teleport 时是挂在 body 的那个），供调用方测量高度做展开动画 */
  panelElement: () => (props.teleport ? teleportedPanelRef.value : inlinePanelRef.value),
});
</script>

<style scoped>
/* 底部抽屉：打开上滑、收起下滑；遮罩淡入淡出。桌面浮层使用全局 pai-dropdown 淡入淡出 */
.pai-drawer-enter-active {
  animation: pai-drawer-up 0.22s ease-out;
}
.pai-drawer-leave-active {
  animation: pai-drawer-down 0.18s ease-in forwards;
}
@keyframes pai-drawer-up {
  from {
    transform: translateY(100%);
  }
  to {
    transform: translateY(0);
  }
}
@keyframes pai-drawer-down {
  from {
    transform: translateY(0);
  }
  to {
    transform: translateY(100%);
  }
}
.pai-drawer-mask-enter-active,
.pai-drawer-mask-leave-active {
  transition: opacity 0.2s ease;
}
.pai-drawer-mask-enter-from,
.pai-drawer-mask-leave-to {
  opacity: 0;
}
@media (prefers-reduced-motion: reduce) {
  .pai-drawer-enter-active,
  .pai-drawer-leave-active {
    animation: none;
  }
  .pai-drawer-mask-enter-active,
  .pai-drawer-mask-leave-active {
    transition: none;
  }
}
</style>
