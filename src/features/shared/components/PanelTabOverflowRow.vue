<template>
  <!-- 溢出菜单里的一行：头像 + 名字。只做切换与关闭，不再预览消息正文。 -->
  <div
    class="group/preview relative flex min-w-0 cursor-pointer select-none items-center gap-2 rounded-box px-2 py-1 transition-colors"
    :class="[
      active ? 'bg-base-200 ring-1 ring-base-content/15' : 'hover:bg-base-300/45',
      tab.disabled ? 'pointer-events-none opacity-45' : '',
    ]"
    :title="tab.title || tab.label"
    @click="emit('select', tab.key)"
    @contextmenu="emit('contextmenu', tab, $event)"
  >
    <span class="relative flex size-6 shrink-0 items-center justify-center">
      <img
        v-if="tab.iconSrc"
        :src="tab.iconSrc"
        alt=""
        class="size-6 rounded-full object-cover"
      />
      <AppIcon
        v-else-if="tab.icon"
        :name="tab.icon"
        class="size-5 text-base-content/60"
        aria-hidden="true"
      />
      <AppIcon
        v-else-if="fileVariant"
        name="file-text"
        class="size-5 text-base-content/60"
        aria-hidden="true"
      />
      <span
        v-if="tab.statusDotClass"
        :class="tab.statusDotClass"
        :title="tab.statusTitle"
        class="absolute -right-0.5 -bottom-0.5 size-2 rounded-full ring-1 ring-base-200"
      />
    </span>

    <span
      class="min-w-0 flex-1 truncate text-sm font-semibold leading-snug"
      :class="active ? 'text-base-content' : 'text-base-content/85'"
      :title="displayName"
    >{{ displayName }}</span>

    <AppLoading v-if="tab.busy" size="xs" class="shrink-0 text-base-content/60" />
    <button
      v-if="tab.closeable && !tab.disabled"
      type="button"
      class="btn btn-ghost btn-xs btn-circle size-6 min-h-6 shrink-0 p-0 opacity-60 hover:opacity-100"
      :title="closeTitle"
      @click.stop="emit('close', tab.key)"
    >
      <AppIcon name="close" class="size-3.5" />
    </button>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import AppIcon from "./AppIcon.vue";
import AppLoading from "./AppLoading.vue";
import type { PanelTabStripItem } from "./panel-tab-strip.types";

const props = withDefaults(defineProps<{
  tab: PanelTabStripItem;
  active: boolean;
  closeTitle: string;
  /** 文件标签（variant=file）：图标缺省时退回通用文件图标 */
  fileVariant?: boolean;
}>(), {
  fileVariant: false,
});

const emit = defineEmits<{
  (e: "select", key: string): void;
  (e: "close", key: string): void;
  (e: "contextmenu", tab: PanelTabStripItem, event: MouseEvent): void;
}>();

const displayName = computed(() => props.tab.cardTitle || props.tab.label);
</script>
