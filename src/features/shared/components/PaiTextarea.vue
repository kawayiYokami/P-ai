<script lang="ts">
type PaiTextareaSize = "xs" | "sm" | "md";
type PaiTextareaResize = "none" | "vertical" | "both";

const TEXTAREA_SIZE_CLASS: Record<PaiTextareaSize, string> = {
  xs: "textarea-xs",
  sm: "textarea-sm",
  md: "",
};

const TEXTAREA_RESIZE_CLASS: Record<PaiTextareaResize, string> = {
  none: "resize-none",
  vertical: "resize-y",
  both: "resize",
};
</script>

<template>
  <textarea
    ref="textareaRef"
    :value="modelValue"
    :placeholder="placeholder"
    :disabled="disabled"
    :readonly="readonly"
    :rows="rows"
    :maxlength="maxlength"
    class="textarea textarea-bordered w-full leading-relaxed"
    :class="[sizeClass, resizeClass]"
    @input="handleInput"
  ></textarea>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";

const props = withDefaults(
  defineProps<{
    modelValue: string;
    placeholder?: string;
    disabled?: boolean;
    readonly?: boolean;
    rows?: number;
    maxlength?: number;
    resize?: PaiTextareaResize;
    size?: PaiTextareaSize;
  }>(),
  {
    placeholder: "",
    disabled: false,
    readonly: false,
    rows: 4,
    resize: "vertical",
    size: "md",
  },
);

const emit = defineEmits<{
  "update:modelValue": [value: string];
}>();

const textareaRef = ref<HTMLTextAreaElement | null>(null);
const sizeClass = computed(() => TEXTAREA_SIZE_CLASS[props.size]);
const resizeClass = computed(() => TEXTAREA_RESIZE_CLASS[props.resize]);

function handleInput(event: Event) {
  emit("update:modelValue", (event.target as HTMLTextAreaElement).value);
}

defineExpose({
  el: textareaRef,
  focus: () => textareaRef.value?.focus(),
});
</script>
