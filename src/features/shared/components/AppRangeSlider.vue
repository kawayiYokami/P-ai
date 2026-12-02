<template>
  <div class="relative flex w-full items-center select-none" :class="disabled ? 'opacity-60' : ''">
    <input
      type="range"
      class="range range-primary relative z-10 w-full cursor-pointer disabled:cursor-not-allowed"
      :class="sizeClass"
      :min="0"
      :max="maxIndex"
      :step="1"
      :value="clampedIndex"
      :disabled="disabled"
      :aria-label="ariaLabel"
      :aria-valuetext="ariaValuetext"
      @input="handleInput"
      @change="handleInput"
    />
    <span
      v-for="index in tickIndices"
      :key="index"
      class="pointer-events-none absolute top-1/2 z-20 size-1 -translate-x-1/2 -translate-y-1/2 rounded-full transition-opacity"
      :class="tickDotClass(index)"
      :style="{ left: tickPosition(index) }"
      aria-hidden="true"
    ></span>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";

const props = withDefaults(defineProps<{
  /** 当前步进索引（0 起） */
  modelValue: number;
  /** 离散档位总数；<= 1 时仅展示单点并禁用 */
  count: number;
  size?: "xs" | "sm" | "md";
  disabled?: boolean;
  ariaLabel?: string;
  ariaValuetext?: string;
}>(), {
  size: "sm",
  disabled: false,
  ariaLabel: "",
  ariaValuetext: "",
});

const emit = defineEmits<{
  (event: "update:modelValue", value: number): void;
}>();

const maxIndex = computed(() => Math.max(0, props.count - 1));

const clampedIndex = computed(() =>
  Math.min(Math.max(Math.round(Number(props.modelValue || 0)), 0), maxIndex.value),
);

const tickIndices = computed(() => {
  if (props.count <= 1) return [];
  return Array.from({ length: props.count }, (_, index) => index);
});

const sizeClass = computed(() => {
  if (props.size === "xs") return "range-xs";
  if (props.size === "md") return "range-md";
  return "range-sm";
});

/** DaisyUI 5 range 滑块直径：xs=1rem, sm=1.25rem, md=1.5rem；刻度缩进半个滑块宽以对齐中心 */
const thumbSizeRem = computed(() => {
  if (props.size === "xs") return 1;
  if (props.size === "md") return 1.5;
  return 1.25;
});

function tickPosition(index: number): string {
  if (maxIndex.value <= 0) return "50%";
  const half = thumbSizeRem.value / 2;
  return `calc(${half}rem + ${index / maxIndex.value} * (100% - ${thumbSizeRem.value}rem))`;
}

function tickDotClass(index: number): string {
  if (index === clampedIndex.value) return "opacity-0";
  return index < clampedIndex.value ? "bg-primary-content/75" : "bg-base-content/35";
}

function handleInput(event: Event) {
  const target = event.target as HTMLInputElement | null;
  if (!target) return;
  const next = Number(target.value);
  if (!Number.isFinite(next)) return;
  const clamped = Math.min(Math.max(Math.round(next), 0), maxIndex.value);
  if (clamped !== clampedIndex.value) {
    emit("update:modelValue", clamped);
  }
}
</script>
