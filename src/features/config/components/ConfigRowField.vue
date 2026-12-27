<template>
  <div
    class="min-w-0"
    :class="[stacked ? 'grid gap-2' : 'flex items-center justify-between gap-x-4 gap-y-2', rowClass]"
  >
    <div class="min-w-0" :class="stacked ? '' : 'flex-1'">
      <div class="text-sm font-medium">{{ label }}</div>
      <p v-if="hint" class="mt-0.5 text-xs leading-relaxed text-base-content/60">{{ hint }}</p>
    </div>
    <div :class="stacked ? 'grid min-w-0 gap-2' : 'flex min-w-0 shrink-0 items-center gap-2'">
      <slot />
    </div>
  </div>
</template>

<script setup lang="ts">
defineProps<{
  label: string;
  hint?: string;
  rowClass?: string;
  stacked?: boolean;
}>();
</script>
