<template>
  <div
    class="flex h-full min-h-0 w-full flex-col"
    :class="bare ? 'overflow-hidden' : 'overflow-auto px-4 py-4'"
  >
    <!-- 复用聊天里的同一份沙箱：CSP、iframe sandbox、透明底座都由 buildSandboxSrcdoc 负责 -->
    <InteractiveHtmlSandbox
      :code="code"
      :loading-text="loadingText"
      class="min-w-0"
    />
  </div>
</template>

<script setup lang="ts">
import InteractiveHtmlSandbox from "../../chat/components/InteractiveHtmlSandbox.vue";

/**
 * 文件阅读器里的 HTML 按沙箱渲染。
 *
 * 不要在这里另写 iframe 或自己拼 CSP：一律走 InteractiveHtmlSandbox，
 * 与聊天里的 html-widget 用同一套注入逻辑，沙箱属性也只有那一处可改。
 */
withDefaults(defineProps<{
  code: string;
  loadingText?: string;
  /** 铺满模式：右栏预览用，去掉内边距，让内容占满整个面板 */
  bare?: boolean;
}>(), {
  loadingText: "",
  bare: false,
});
</script>
