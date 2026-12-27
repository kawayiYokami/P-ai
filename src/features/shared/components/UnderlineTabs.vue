<template>
  <div
    role="tablist"
    class="flex min-w-0 flex-wrap items-center gap-1"
  >
    <button
      v-for="tab in tabs"
      :key="tab.key"
      type="button"
      role="tab"
      class="inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-field font-medium transition-colors duration-150"
      :class="[
        size === 'sm' ? 'h-7 px-2 text-xs' : 'h-8 px-3 text-sm',
        tab.key === activeKey
          ? ['bg-base-100 font-semibold text-base-content shadow-xs', tab.accentClass || '']
          : 'text-base-content/60 hover:bg-base-100/60 hover:text-base-content',
        tab.disabled ? 'pointer-events-none opacity-45' : '',
      ]"
      :aria-selected="tab.key === activeKey"
      :disabled="tab.disabled"
      @click="selectTab(tab)"
    >
      <span class="truncate">{{ tab.label }}</span>
      <span
        v-if="tab.badge !== undefined && tab.badge !== null && tab.badge !== ''"
        class="badge badge-xs shrink-0 font-mono"
        :class="tab.key === activeKey ? 'badge-neutral' : 'badge-ghost opacity-70'"
      >
        {{ tab.badge }}
      </span>
    </button>
  </div>
</template>

<script setup lang="ts">
import type { UnderlineTabItem } from "./underline-tabs-types";

const props = withDefaults(defineProps<{
  tabs: UnderlineTabItem[];
  activeKey: string;
  /** 尺寸：md=32px 常规字号，sm=28px 小字号 */
  size?: "md" | "sm";
  /** 兼容旧调用方保留，当前胶囊标签不再画底部基线 */
  bordered?: boolean;
}>(), {
  activeKey: "",
  size: "md",
  bordered: false,
});

const emit = defineEmits<{
  (e: "update:activeKey", key: string): void;
}>();

function selectTab(tab: UnderlineTabItem) {
  if (tab.disabled || tab.key === props.activeKey) return;
  emit("update:activeKey", tab.key);
}
</script>
