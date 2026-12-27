<template>
  <div class="flex min-w-0 flex-wrap items-center justify-between gap-x-4 gap-y-2" :class="rowClass">
    <div class="min-w-0">
      <div class="text-sm">{{ label }}</div>
      <p v-if="hint" class="mt-1 text-xs text-base-content/60">{{ hint }}</p>
    </div>
    <div class="flex min-w-0 shrink-0 items-center gap-2">
      <slot />
    </div>
  </div>
</template>

<script setup lang="ts">
defineProps<{
  label: string;
  hint?: string;
  rowClass?: string;
}>();
</script>
