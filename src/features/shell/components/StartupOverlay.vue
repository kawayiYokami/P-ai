<template>
  <div class="fixed inset-0 z-9998 flex items-center justify-center bg-base-300/90 p-6 backdrop-blur">
    <div class="flex min-w-72 max-w-sm items-center gap-3 rounded-box border border-base-content/10 bg-base-100 px-5 py-4 shadow-2xl">
      <span class="loading loading-spinner loading-md text-primary"></span>
      <div class="min-w-0">
        <div class="font-medium">{{ t("common.startingApp") }}</div>
        <div class="mt-1 text-xs opacity-60">{{ t("common.pleaseWait") }}</div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";

const { t } = useI18n();
</script>
