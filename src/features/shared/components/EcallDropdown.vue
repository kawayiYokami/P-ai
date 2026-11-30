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
        class="z-30 overflow-hidden rounded-box border border-base-300 bg-base-100/70 shadow-xl backdrop-blur-md"
        :class="panelClass"
        :style="panelStyle"
        @mouseenter="handlePanelMouseEnter"
        @mouseleave="handlePanelMouseLeave"
      >
        <slot :close="close" :open="isOpen" />
      </div>
    </Transition>

    <!-- Teleport：fixed 脱离 overflow 裁剪，按视口定位；对话框已改为 :open 非 top layer，teleport 到 body 即可在最前；不使用 disabled 切换，避免关闭瞬间固定定位面板被移回原位导致瞬移到右边 -->
    <Teleport v-if="teleport && isOpen" :to="teleportTo">
      <Transition :name="transitionName" appear>
        <div
          v-if="isOpen"
          ref="teleportedPanelRef"
          class="z-[1300] overflow-hidden rounded-box border border-base-300 bg-base-100/70 shadow-xl backdrop-blur-md"
          :class="panelClass"
          :style="[floatingStyles, panelSizeStyle]"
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

const props = withDefaults(defineProps<{
  modelValue: boolean;
  disabled?: boolean;
  teleport?: boolean;
  teleportTo?: string;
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
}>(), {
  disabled: false,
  teleport: false,
  teleportTo: "body",
  matchTriggerWidth: true,
  panelClass: "",
  rootClass: "",
  maxHeight: undefined,
  placement: "auto",
  openOnHover: false,
  hoverOpenDelay: 50,
  hoverCloseDelay: 200,
  theme: undefined,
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
const transitionName = computed(() => direction.value === "up" ? "ecall-dropdown-up" : "ecall-dropdown");

/** documentElement 上的 data-theme 不是响应式的，靠 MutationObserver 同步成 ref */
const documentTheme = ref("");
let themeObserver: MutationObserver | null = null;

const teleportTheme = computed(() => {
  // 优先用调用方传进来的主题：它是响应式的，切主题能立刻跟着变；
  // 直接读 documentElement 拿不到响应式依赖，computed 只会算一次然后永远缓存。
  const fromProp = String(props.theme || "").trim();
  if (fromProp) return fromProp;
  return documentTheme.value || "light";
});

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
const { floatingStyles, placement: resolvedPlacement, update, isPositioned } = useFloating(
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
          style.setProperty("--ecall-dropdown-available-width", `${Math.round(availableWidth)}px`);
          style.setProperty("--ecall-dropdown-available-height", `${Math.round(availableHeight)}px`);
          style.setProperty("--ecall-dropdown-anchor-width", `${Math.round(rects.reference.width)}px`);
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
  const availableHeight = "var(--ecall-dropdown-available-height)";
  const style: Record<string, string> = {
    maxHeight: props.maxHeight ? `min(${props.maxHeight}px, ${availableHeight})` : availableHeight,
    maxWidth: "var(--ecall-dropdown-available-width)",
  };
  // 只有 teleport 面板锁触发宽度；inline 面板历来按 panel-class 自适应内容，保持原样
  if (props.teleport && props.matchTriggerWidth) style.width = "var(--ecall-dropdown-anchor-width)";
  return style;
});

/**
 * 面板最终样式：定位 + 尺寸。
 * 首帧坐标还没算出来时先隐藏，避免闪在左上角；这是可见性切换，不是过渡动画。
 */
const panelStyle = computed<Record<string, string>>(() => ({
  ...floatingStyles.value,
  ...panelSizeStyle.value,
  ...(isPositioned.value ? {} : { visibility: "hidden" }),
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
  documentTheme.value = document.documentElement.getAttribute("data-theme") || "";
  themeObserver = new MutationObserver(() => {
    documentTheme.value = document.documentElement.getAttribute("data-theme") || "";
  });
  themeObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme"],
  });
  document.addEventListener("pointerdown", handleDocumentPointerDown);
  document.addEventListener("keydown", handleKeydown);
});

onBeforeUnmount(() => {
  clearHoverTimers();
  themeObserver?.disconnect();
  themeObserver = null;
  document.removeEventListener("pointerdown", handleDocumentPointerDown);
  document.removeEventListener("keydown", handleKeydown);
});

defineExpose({ refreshPosition, direction, isOpen });
</script>
