<template>
  <PaiSelect
    :model-value="props.modelValue || 'auto'"
    :options="fontOptions"
    :disabled="props.disabled"
    size="sm"
    class="w-52 max-w-full shrink-0"
    :class="isAuto ? 'text-base-content/50' : ''"
    @update:model-value="emit('update:modelValue', String($event))"
  />
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import PaiSelect, { type PaiSelectOption } from "../../shared/components/PaiSelect.vue";

const { t } = useI18n();

const props = withDefaults(defineProps<{
  modelValue?: string;
  options?: string[];
  autoLabel?: string;
  disabled?: boolean;
}>(), {
  modelValue: "auto",
  options: () => [],
  autoLabel: undefined,
  disabled: false,
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
}>();

const isAuto = computed(() => !props.modelValue || props.modelValue === "auto");

const fontOptions = computed<PaiSelectOption[]>(() => [
  { value: "auto", label: props.autoLabel ?? t("appearance.fontAuto") },
  ...props.options.map((font) => ({ value: font, label: font })),
]);
</script>
