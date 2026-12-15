<template>
  <div
    ref="rootRef"
    class="relative inline-flex items-stretch rounded-field p-0.5"
    :class="[
      surfaceClass,
      fullWidth ? 'flex w-full min-w-0' : '',
      disabled ? 'pointer-events-none opacity-60' : '',
    ]"
  >
    <span
      v-if="sliderReady && !disabled"
      class="pointer-events-none absolute bottom-0.5 left-0 top-0.5 z-0 rounded-[calc(var(--radius-field)-2px)] transition-[transform,width] duration-200 ease-out"
      :class="sliderClass"
      :style="sliderStyle"
      aria-hidden="true"
    />
    <ToggleGroupRoot
      type="single"
      :model-value="selectedKey"
      :disabled="disabled"
      :aria-label="ariaLabel || undefined"
      class="flex w-full items-stretch"
      @update:model-value="handleValueChange"
    >
      <ToggleGroupItem
        v-for="(option, index) in options"
        :key="String(option.value)"
        :value="String(index)"
        :disabled="disabled || !!option.disabled"
        :data-pai-segment-item="index"
        class="relative z-10 flex items-center justify-center whitespace-nowrap rounded-[calc(var(--radius-field)-2px)] transition-colors"
        :class="[
          fullWidth ? 'min-w-0 flex-1' : '',
          sizeClass,
          isSelected(option.value)
            ? 'font-medium text-base-content'
            : 'text-base-content/60 hover:text-base-content',
        ]"
      >
        <slot name="option" :option="option" :selected="isSelected(option.value)" :index="index">
          <span class="truncate">{{ option.label }}</span>
          <span
            v-if="option.badge !== undefined && option.badge !== null && option.badge !== ''"
            class="badge badge-xs ml-1.5 shrink-0 font-mono transition-colors"
            :class="isSelected(option.value) ? 'badge-neutral' : 'badge-ghost opacity-70'"
          >
            {{ option.badge }}
          </span>
        </slot>
      </ToggleGroupItem>
    </ToggleGroupRoot>
  </div>
</template>

<script setup lang="ts" generic="T extends string | number | boolean">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ToggleGroupItem, ToggleGroupRoot } from "reka-ui";

export type PaiSegmentedControlOption<T extends string | number | boolean> = {
  value: T;
  label: string;
  badge?: string | number;
  disabled?: boolean;
};

const props = withDefaults(defineProps<{
  modelValue: T;
  options: Array<PaiSegmentedControlOption<T>>;
  disabled?: boolean;
  fullWidth?: boolean;
  size?: "xs" | "sm" | "md";
  surfaceClass?: string;
  /** 选中块的颜色；默认与原来一致，改这一项不影响其他使用处 */
  sliderClass?: string;
  /** 切换组的无障碍名称（透传给 role="group" 的 ToggleGroupRoot） */
  ariaLabel?: string;
}>(), {
  disabled: false,
  fullWidth: true,
  size: "md",
  surfaceClass: "bg-base-200",
  sliderClass: "bg-base-100 shadow-sm",
  ariaLabel: "",
});

const emit = defineEmits<{
  (e: "update:modelValue", value: T): void;
  (e: "change", value: T): void;
}>();

// DaisyUI 5 的 tab 尺寸类（tab-sm 等）已不存在，尺寸全部用 utility 自控
const sizeClass = computed(() => {
  if (props.size === "xs") return "h-6 px-2 text-xs leading-none gap-1";
  if (props.size === "sm") return "h-7 px-2.5 text-xs leading-none gap-1.5";
  return "h-8 px-3.5 text-xs font-medium leading-none gap-1.5";
});

const rootRef = ref<HTMLElement | null>(null);
const sliderReady = ref(false);
const sliderStyle = ref<Record<string, string>>({ width: "0px", transform: "translateX(0px)" });
let resizeObserver: ResizeObserver | null = null;

const activeIndex = computed(() =>
  props.options.findIndex((option) => option.value === props.modelValue),
);

/** ToggleGroup 的值统一走索引字符串，避免 boolean / string 同名值在 reka 内部比较时混淆 */
const selectedKey = computed(() => (activeIndex.value >= 0 ? String(activeIndex.value) : ""));

function segmentElements(): HTMLElement[] {
  const root = rootRef.value;
  if (!root) return [];
  return Array.from(root.querySelectorAll<HTMLElement>("[data-pai-segment-item]"));
}

// 测量选中按钮的位置与宽度，驱动滑动指示块；等宽与不等宽两种模式都适用
function updateSlider() {
  const index = activeIndex.value;
  const el = index >= 0 ? segmentElements()[index] : null;
  if (!el || el.offsetWidth === 0) {
    if (!el) sliderReady.value = false;
    return;
  }
  sliderStyle.value = {
    width: `${el.offsetWidth}px`,
    transform: `translateX(${el.offsetLeft}px)`,
  };
  sliderReady.value = true;
}

onMounted(() => {
  updateSlider();
  if (rootRef.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => updateSlider());
    resizeObserver.observe(rootRef.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  resizeObserver = null;
});

watch(
  () => [props.options, props.modelValue],
  () => updateSlider(),
  { deep: true, flush: "post" },
);

function isSelected(value: T): boolean {
  return props.modelValue === value;
}

function handleValueChange(next: unknown) {
  const raw = Array.isArray(next) ? next[0] : next;
  const index = Number(raw);
  if (!Number.isInteger(index) || index < 0 || index >= props.options.length) return;
  const option = props.options[index];
  if (!option || props.disabled || option.disabled) return;
  if (props.modelValue === option.value) return;
  emit("update:modelValue", option.value);
  emit("change", option.value);
}
</script>
