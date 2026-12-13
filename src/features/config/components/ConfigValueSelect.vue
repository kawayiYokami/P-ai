<template>
  <EcallDropdown
    v-model="open"
    teleport
    :match-trigger-width="false"
    placement="auto"
    root-class="w-auto min-w-0 max-w-[90vw]"
    panel-class="w-max min-w-52 max-w-[90vw]"
  >
    <template #trigger="{ toggle }">
      <!--
        禁用态视觉：原生 button 的 disabled 只挡点击、不降对比，而 DaisyUI 的 .select
        也没有 :disabled 的降级样式。不给这一层，禁用中的下拉会保持「浅底 + 纯黑字」，
        在一排淡灰图标按钮里显得最亮、像还能点。opacity-50 是队里给的口径。
        注：两侧的图标按钮走 DaisyUI 的 .btn:disabled，图标色是 currentColor 的 20% alpha；
        下拉要显示具体值、不能压到那个亮度，所以停在 50%（墨色约 #8b8b8b）。
      -->
      <button
        type="button"
        class="select select-bordered bg-none flex w-full min-w-0 items-center justify-between gap-2 pr-3 text-left disabled:cursor-not-allowed disabled:opacity-50"
        :class="size === 'sm' ? 'select-sm' : ''"
        :disabled="disabled"
        :title="selectedLabel"
        @click="toggle"
      >
        <span class="min-w-0 flex-1 truncate">{{ selectedLabel }}</span>
        <AppIcon name="chevron-down" class="size-4 shrink-0 opacity-50" />
      </button>
    </template>

    <OverlayScrollArea scroller-class="max-h-64 overscroll-contain">
      <ul class="menu menu-sm w-full p-1">
        <li v-if="placeholder">
          <button
            type="button"
            class="text-sm"
            :class="!modelValue ? 'active' : ''"
            @click="select('')"
          >
            <span class="min-w-0 flex-1 truncate">{{ placeholder }}</span>
            <span v-if="!modelValue" class="badge badge-xs badge-primary shrink-0">✓</span>
          </button>
        </li>
        <li v-for="option in options" :key="option.value">
          <button
            type="button"
            class="text-sm"
            :class="option.value === modelValue ? 'active' : ''"
            @click="select(option.value)"
          >
            <span class="min-w-0 flex-1 truncate">{{ option.label }}</span>
            <span v-if="option.value === modelValue" class="badge badge-xs badge-primary shrink-0">✓</span>
          </button>
        </li>
        <li v-if="options.length === 0 && !placeholder">
          <span class="text-sm text-base-content/50">{{ emptyText }}</span>
        </li>
      </ul>
    </OverlayScrollArea>
  </EcallDropdown>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import AppIcon from "../../shared/components/AppIcon.vue";
import EcallDropdown from "../../shared/components/EcallDropdown.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";

const props = withDefaults(defineProps<{
  modelValue?: string;
  options: Array<{ value: string; label: string }>;
  /** 空值选项文案；为空时不显示空值项 */
  placeholder?: string;
  disabled?: boolean;
  size?: "sm" | "md";
  emptyText?: string;
}>(), {
  modelValue: "",
  placeholder: "",
  disabled: false,
  size: "md",
  emptyText: "",
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
}>();

const open = ref(false);

const selectedLabel = computed(() => {
  const found = props.options.find((option) => option.value === props.modelValue);
  if (found) return found.label;
  if (!props.modelValue) return props.placeholder;
  return props.modelValue;
});

function select(value: string) {
  open.value = false;
  if (value === props.modelValue) return;
  emit("update:modelValue", value);
}
</script>
