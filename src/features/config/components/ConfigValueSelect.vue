<template>
  <PaiSelect
    :model-value="props.modelValue"
    :options="selectOptions"
    :placeholder="props.placeholder"
    :empty-text="props.emptyText"
    :disabled="props.disabled"
    :size="selectSize"
    :variant="props.variant === 'toolbar' ? 'toolbar' : 'select'"
    :icon-only="iconMode"
    :title="props.variant === 'toolbar' ? selectedLabel : undefined"
    :aria-label="iconMode ? selectedLabel : undefined"
    @update:model-value="onSelect"
  />
</template>

<script setup lang="ts">
import { computed } from "vue";
import PaiSelect, { type PaiSelectOption } from "../../shared/components/PaiSelect.vue";
import type { AppIconName } from "../../shared/icons/icon-map";

const props = withDefaults(defineProps<{
  modelValue?: string;
  options: Array<{ value: string; label: string; icon?: AppIconName }>;
  /** 空值选项文案；为空时不显示空值项 */
  placeholder?: string;
  disabled?: boolean;
  size?: "sm" | "md";
  /**
   * 外观：`form` 是宽表单里的大块下拉（带边框与底色）；
   * `toolbar` 是工具条里的扁平下拉（透明底、无边框，图标齐全时只显示当前图标）。
   */
  variant?: "form" | "toolbar";
  emptyText?: string;
}>(), {
  modelValue: "",
  placeholder: "",
  disabled: false,
  size: "md",
  variant: "form",
  emptyText: "",
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
}>();

const selectedLabel = computed(() => {
  const found = props.options.find((option) => option.value === props.modelValue);
  if (found) return found.label;
  if (!props.modelValue) return props.placeholder;
  return props.modelValue;
});

const iconMode = computed(
  () => props.variant === "toolbar" && props.options.length > 0 && props.options.every((option) => !!option.icon),
);

const selectOptions = computed<PaiSelectOption[]>(() => {
  const list: PaiSelectOption[] = props.options.map((option) => ({
    value: option.value,
    label: option.label,
    icon: option.icon,
  }));
  if (props.placeholder) list.unshift({ value: "", label: props.placeholder });
  return list;
});

const selectSize = computed<"sm" | "md">(() => (props.variant === "toolbar" ? "sm" : props.size));

function onSelect(value: string | number) {
  emit("update:modelValue", String(value));
}
</script>
