<script lang="ts">
type PaiInputSize = "xs" | "sm" | "md";
type PaiInputType = "text" | "search" | "email" | "url" | "tel" | "password" | "number";

const INPUT_SIZE_CLASS: Record<PaiInputSize, string> = {
  xs: "input-xs",
  sm: "input-sm",
  md: "",
};
</script>

<template>
  <input
    ref="inputRef"
    :type="type"
    :value="modelValue"
    :placeholder="placeholder"
    :disabled="disabled"
    :readonly="readonly"
    :autocomplete="autocomplete"
    class="input input-bordered w-full"
    :class="sizeClass"
    @input="handleInput"
  />
</template>

<script setup lang="ts">
import { computed, ref } from "vue";

const props = withDefaults(
  defineProps<{
    modelValue: string;
    type?: PaiInputType;
    placeholder?: string;
    disabled?: boolean;
    readonly?: boolean;
    autocomplete?: string;
    size?: PaiInputSize;
  }>(),
  {
    type: "text",
    placeholder: "",
    disabled: false,
    readonly: false,
    autocomplete: "off",
    size: "sm",
  },
);

const emit = defineEmits<{
  "update:modelValue": [value: string];
}>();

const inputRef = ref<HTMLInputElement | null>(null);
const sizeClass = computed(() => INPUT_SIZE_CLASS[props.size]);

function handleInput(event: Event) {
  emit("update:modelValue", (event.target as HTMLInputElement).value);
}

defineExpose({
  el: inputRef,
  focus: () => inputRef.value?.focus(),
  select: () => inputRef.value?.select(),
});
</script>
