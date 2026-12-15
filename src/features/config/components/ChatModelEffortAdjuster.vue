<template>
  <AppRangeSlider
    :model-value="activeIndex"
    :count="options.length"
    size="sm"
    :disabled="options.length <= 1"
    :aria-label="t('config.api.reasoningEffort')"
    :aria-valuetext="currentLabel"
    @update:model-value="applyIndex"
  />
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { ApiConfigItem } from "../../../types/app";
import AppRangeSlider from "../../shared/components/AppRangeSlider.vue";
import { normalizeRawReasoningEffortValue, normalizeReasoningEffortValue, rawReasoningEffortDisplayLabel, reasoningEffortDisplayLabel, sortRawReasoningEffortValues, sortReasoningEffortValues } from "../utils/api-config-display";
import { buildModelGroupIndex, rememberModelEffort } from "../utils/model-effort-memory";

const props = withDefaults(defineProps<{
  options: ApiConfigItem[];
  /** 当前生效的模型配置 id */
  selectedId?: string;
  /** 档位保留原值（含 `default` 哨兵），不做 `default → medium` 归一；供外部智能体档位使用 */
  preserveRawEffort?: boolean;
}>(), {
  selectedId: "",
  preserveRawEffort: false,
});

const emit = defineEmits<{
  (event: "select", value: string): void;
}>();

const { t } = useI18n();

function effortOf(item: ApiConfigItem | null | undefined): string {
  if (props.preserveRawEffort) return normalizeRawReasoningEffortValue(item?.reasoningEffort);
  return normalizeReasoningEffortValue(item?.reasoningEffort) || "medium";
}

function effortLabel(value: string): string {
  return props.preserveRawEffort
    ? rawReasoningEffortDisplayLabel(value, t)
    : (reasoningEffortDisplayLabel(value, t) || value);
}

// 分组索引只在选项列表变化时重建一次
const groupIndex = computed(() => buildModelGroupIndex(Array.isArray(props.options) ? props.options : []));

/** 当前模型同一分组下的全部档位，按强度从低到高排 */
const groupItems = computed(() => {
  const entry = groupIndex.value.get(String(props.selectedId || "").trim());
  if (!entry) return [];
  return [...entry.items].sort((left, right) => {
    const ordered = props.preserveRawEffort
      ? sortRawReasoningEffortValues([effortOf(left), effortOf(right)])
      : sortReasoningEffortValues([effortOf(left), effortOf(right)]);
    return ordered.indexOf(effortOf(left)) - ordered.indexOf(effortOf(right));
  });
});

const options = computed(() =>
  groupItems.value.map((item) => ({
    value: String(item.id),
    label: effortLabel(effortOf(item)),
    effort: effortOf(item),
  })),
);

const activeIndex = computed(() => {
  const target = String(props.selectedId || "").trim();
  const index = options.value.findIndex((option) => option.value === target);
  return index >= 0 ? index : 0;
});

const currentLabel = computed(() => options.value[activeIndex.value]?.label ?? "");

function applyIndex(index: number) {
  if (options.value.length <= 1) return;
  const clamped = Math.min(Math.max(index, 0), options.value.length - 1);
  const target = options.value[clamped];
  if (!target || target.value === String(props.selectedId || "").trim()) return;
  const entry = groupIndex.value.get(String(target.value).trim());
  if (entry) rememberModelEffort(entry.groupKey, target.effort, { preserveRawEffort: props.preserveRawEffort });
  emit("select", target.value);
}
</script>
