<template>
  <KeyboardShortcutHelpDialog :open="helpOpen" @close="helpOpen = false" />
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import KeyboardShortcutHelpDialog from "./KeyboardShortcutHelpDialog.vue";
import { installShortcutKeydownListener, registerShortcutHandlers } from "./shortcut-store";

/**
 * 挂在每个窗口根部的快捷键宿主：
 * 安装全局键盘监听，并注册「显示键盘快捷键」动作打开速查表。
 */
const helpOpen = ref(false);

let cleanupListener: (() => void) | null = null;
let cleanupHandler: (() => void) | null = null;

onMounted(() => {
  cleanupListener = installShortcutKeydownListener();
  cleanupHandler = registerShortcutHandlers({
    "show-shortcuts": {
      run: () => {
        helpOpen.value = true;
      },
    },
  });
});

onBeforeUnmount(() => {
  cleanupHandler?.();
  cleanupHandler = null;
  cleanupListener?.();
  cleanupListener = null;
});
</script>
