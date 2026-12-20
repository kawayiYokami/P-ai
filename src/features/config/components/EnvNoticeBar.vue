<template>
  <section v-if="missingItems.length > 0" class="rounded-box border border-base-300 bg-base-200">
    <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5 px-3 py-2">
      <div class="flex items-center gap-1.5">
        <AppIcon name="sliders-horizontal" class="size-4 text-base-content/55" />
        <span class="text-sm font-semibold">{{ t("config.envNotice.title") }}</span>
      </div>
      <span class="min-w-0 text-xs text-base-content/60">{{ summaryText }}</span>
      <div class="ml-auto flex items-center gap-1">
        <span v-if="lastCheckedText" class="text-xs text-base-content/45">{{ lastCheckedText }}</span>
        <button class="btn btn-ghost btn-xs gap-1" type="button" :disabled="scanning" @click="emit('rescan')">
          <AppIcon name="refresh-cw" class="size-3.5" :class="{ 'animate-spin': scanning }" />
          <span>{{ t("config.envNotice.rescan") }}</span>
        </button>
      </div>
    </div>

    <div class="flex flex-wrap items-center gap-1.5 border-t border-base-300 px-3 py-2">
      <template v-for="item in missingItems" :key="item.key">
        <div
          class="inline-flex items-center gap-1.5 rounded-full border border-base-300 px-2.5 py-1 text-xs transition-colors"
          :class="item.installed ? 'bg-base-100 text-base-content/65' : 'bg-base-100 text-base-content'"
          :title="item.hint"
        >
          <AppIcon name="circle-dashed" class="size-3.5 shrink-0 text-warning" />
          <span class="font-medium">{{ item.label }}</span>
          <span class="hidden text-base-content/45 sm:inline">{{ item.hint }}</span>
          <span class="text-base-content/55">{{ t("config.envNotice.notInstalled") }}</span>
          <button
            class="btn btn-ghost btn-xs -my-1 h-5 min-h-0 gap-0.5 px-1 text-base-content/70 hover:text-base-content"
            type="button"
            :disabled="installingKey !== null"
            @click="emit('install', item.key)"
          >
            <AppIcon
              :name="installingKey === item.key ? 'refresh-cw' : 'download'"
              class="size-3"
              :class="{ 'animate-spin': installingKey === item.key }"
            />
            <span>{{ item.action }}</span>
          </button>
        </div>
      </template>
    </div>
  </section>
</template>

<script lang="ts">
export type EnvNoticeBarItem = {
  key: string;
  label: string;
  hint: string;
  action: string;
  installed: boolean;
};
</script>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";

const { t } = useI18n();

const props = withDefaults(
  defineProps<{
    items: EnvNoticeBarItem[];
    installingKey?: string | null;
    scanning?: boolean;
    lastCheckedText?: string;
  }>(),
  {
    installingKey: null,
    scanning: false,
    lastCheckedText: "",
  },
);

const emit = defineEmits<{
  (e: "rescan"): void;
  (e: "install", key: string): void;
}>();

const missingItems = computed(() => props.items.filter((item) => !item.installed));
const summaryText = computed(() =>
  t("config.envNotice.summary", { count: missingItems.value.length }),
);
</script>
