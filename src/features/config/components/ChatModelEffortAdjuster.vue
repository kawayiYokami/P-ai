<template>
  <div
    class="relative flex h-6 w-full items-center rounded-full border border-base-300/70 bg-base-200/90 select-none"
    :class="options.length <= 1 ? 'opacity-60' : ''"
  >
    <span
      v-for="(option, index) in options"
      :key="option.value"
      class="pointer-events-none absolute top-1/2 size-1 -translate-x-1/2 -translate-y-1/2 rounded-full bg-base-content/25 transition-opacity"
      :class="index === activeIndex ? 'opacity-0' : ''"
      :style="{ left: positionOf(index) }"
    ></span>
    <span
      class="pointer-events-none absolute top-1/2 size-6 -translate-x-1/2 -translate-y-1/2 rounded-full border border-base-300/80 bg-base-100 shadow-sm transition-[left] duration-150 ease-out motion-reduce:transition-none"
      :style="{ left: positionOf(activeIndex) }"
    ></span>
    <input
      type="range"
      class="absolute inset-0 z-10 h-full w-full cursor-pointer opacity-0 disabled:cursor-not-allowed"
      :min="0"
      :max="maxIndex"
      :step="1"
      :value="activeIndex"
      :disabled="options.length <= 1"
      :aria-label="t('config.api.reasoningEffort')"
      :aria-valuetext="currentLabel"
      @input="handleRangeInput"
      @change="handleRangeInput"
    />
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { ApiConfigItem } from "../../../types/app";
import { normalizeReasoningEffortValue, reasoningEffortDisplayLabel, sortReasoningEffortValues } from "../utils/api-config-display";
import { buildModelGroupIndex, rememberModelEffort } from "../utils/model-effort-memory";

const props = withDefaults(defineProps<{
  options: ApiConfigItem[];
  /** 当前生效的模型配置 id */
  selectedId?: string;
}>(), {
  selectedId: "",
});

const emit = defineEmits<{
  (event: "select", value: string): void;
}>();

const { t } = useI18n();

function effortOf(item: ApiConfigItem | null | undefined): string {
  return normalizeReasoningEffortValue(item?.reasoningEffort) || "default";
}

// 分组索引只在选项列表变化时重建一次
const groupIndex = computed(() => buildModelGroupIndex(Array.isArray(props.options) ? props.options : []));

/** 当前模型同一分组下的全部档位，按强度从低到高排 */
const groupItems = computed(() => {
  const entry = groupIndex.value.get(String(props.selectedId || "").trim());
  if (!entry) return [];
  return [...entry.items].sort((left, right) => {
    const ordered = sortReasoningEffortValues([effortOf(left), effortOf(right)]);
    return ordered.indexOf(effortOf(left)) - ordered.indexOf(effortOf(right));
  });
});

const options = computed(() =>
  groupItems.value.map((item) => ({
    value: String(item.id),
    label: reasoningEffortDisplayLabel(effortOf(item), t) || effortOf(item),
    effort: effortOf(item),
  })),
);

const maxIndex = computed(() => Math.max(0, options.value.length - 1));

const activeIndex = computed(() => {
  const target = String(props.selectedId || "").trim();
  const index = options.value.findIndex((option) => option.value === target);
  return index >= 0 ? index : 0;
});

const currentLabel = computed(() => options.value[activeIndex.value]?.label ?? "");

/** 首尾各留半个滑块（0.75rem）距离，使 size-6 圆形滑块与胶囊轨道两端齐平 */
function positionOf(index: number): string {
  const count = options.value.length;
  if (count <= 1) return "50%";
  const clamped = Math.min(Math.max(index, 0), count - 1);
  return `calc(0.75rem + ${clamped / (count - 1)} * (100% - 1.5rem))`;
}

function applyIndex(index: number) {
  if (options.value.length <= 1) return;
  const clamped = Math.min(Math.max(index, 0), options.value.length - 1);
  const target = options.value[clamped];
  if (!target || target.value === String(props.selectedId || "").trim()) return;
  const entry = groupIndex.value.get(String(target.value).trim());
  if (entry) rememberModelEffort(entry.groupKey, target.effort);
  emit("select", target.value);
}

function handleRangeInput(event: Event) {
  const target = event.target as HTMLInputElement | null;
  if (!target) return;
  const nextIndex = Number(target.value);
  if (!Number.isFinite(nextIndex)) return;
  applyIndex(Math.round(nextIndex));
}
</script>
