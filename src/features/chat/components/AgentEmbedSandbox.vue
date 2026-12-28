<template>
  <InteractiveHtmlSandbox
    v-if="loadedCode"
    :code="loadedCode"
    :title-text="displayName"
    :title-hint="rawSrc"
  />
  <div v-else-if="loadError" class="pai-agent-embed-fallback">
    <div class="pai-agent-embed-fallback-text">
      无法加载嵌入文件：{{ loadError }}
    </div>
    <pre class="pai-agent-embed-fallback-src"><code>{{ rawSrc }}</code></pre>
  </div>
  <div v-else class="pai-agent-embed-loading">
    <span class="pai-sandbox-loading-dot" />
    正在加载嵌入文件…
  </div>
</template>

<script lang="ts">
/**
 * ```html-widget 围栏里只写了一行 html 文件绝对路径时的渲染体。
 *
 * 围栏里的完整 HTML 随消息一起进上下文，适合一次性讲清一个概念的小组件；
 * 这里挂的是磁盘上的文件，页面可以很大、可以多轮重写而不动消息正文——
 * 文件改了重新打开消息就是新版，不必让模型把整份 HTML 再吐一遍。
 */
import { invokeTauri } from "../../../services/tauri-api";
import { createAgentEmbedCache } from "../utils/agent-embed-cache";
import type { FileReaderFileBlockPayload, FileReaderFilePayload, FileReaderFileStatPayload } from "../../file-reader/types";

const EMBED_MAX_CHARS = 512 * 1024;
// 与后端 FILE_READER_BLOCK_LINE_COUNT 对齐
const FILE_BLOCK_LINES = 120;

function countChars(parts: string[]): number {
  let total = 0;
  for (const part of parts) total += part.length;
  return total;
}

async function readAgentEmbedFile(path: string) {
  const meta = await invokeTauri<FileReaderFilePayload>("fileReader.readFile", { path });
  let content = String(meta?.content ?? "");
  if (meta?.virtualized) {
    // code 类文件（含 .html）走虚拟化：content 为空，按块拼接全文
    const totalLines = Math.max(0, Number(meta.totalLines) || 0);
    const parts: string[] = [];
    for (let start = 1; start <= totalLines; start += FILE_BLOCK_LINES) {
      const block = await invokeTauri<FileReaderFileBlockPayload>("fileReader.readFileBlock", {
        path,
        startLine: start,
        lineCount: FILE_BLOCK_LINES,
      });
      parts.push(String(block?.content ?? ""));
      if (countChars(parts) > EMBED_MAX_CHARS) break;
    }
    content = parts.join("");
  }
  if (content.length > EMBED_MAX_CHARS) content = content.slice(0, EMBED_MAX_CHARS);
  return {
    content,
    modifiedMs: Number(meta?.modifiedMs) || 0,
    len: Number(meta?.len) || 0,
  };
}

async function statAgentEmbedFile(path: string) {
  const stat = await invokeTauri<FileReaderFileStatPayload>("fileReader.statFile", { path });
  return stat
    ? { exists: stat.exists !== false, modifiedMs: Number(stat.modifiedMs) || 0, len: Number(stat.len) || 0 }
    : null;
}

const agentEmbedCache = createAgentEmbedCache({
  readFile: readAgentEmbedFile,
  statFile: statAgentEmbedFile,
  onError: (error, path) => console.warn("[聊天] 嵌入 HTML 读取失败", { path, error }),
});
</script>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import InteractiveHtmlSandbox from "./InteractiveHtmlSandbox.vue";
import { isAbsoluteLocalPath, normalizeLocalLinkHref } from "../utils/local-link";

const props = defineProps<{
  src: string;
  messageId?: string;
}>();

const loadedCode = ref("");
const loadError = ref("");
let loadSeq = 0;

const rawSrc = computed(() => String(props.src || "").trim());

const displayName = computed(() => {
  const normalized = rawSrc.value.replace(/\\/g, "/");
  const name = normalized.split("/").filter(Boolean).pop() || "嵌入文件";
  return name.replace(/\.(html?|svg)$/i, "") || name;
});

async function load() {
  const seq = ++loadSeq;
  const src = rawSrc.value;
  // 先顶上旧内容，避免虚拟列表重挂载时闪一下空白。
  loadedCode.value = src ? agentEmbedCache.peek(src) : "";
  loadError.value = "";
  if (!src) {
    loadError.value = "缺少文件路径";
    return;
  }
  if (!/\.(html?|svg)$/i.test(src)) {
    loadError.value = "仅支持嵌入 .html / .svg 文件";
    return;
  }
  const path = normalizeLocalLinkHref(src);
  if (!path) {
    loadError.value = "路径无法解析";
    return;
  }
  if (!isAbsoluteLocalPath(path)) {
    loadError.value = "文件路径必须是绝对路径";
    return;
  }
  const outcome = await agentEmbedCache.resolve(src, path, props.messageId);
  if (seq !== loadSeq) return;
  if (outcome.code) {
    loadedCode.value = outcome.code;
    loadError.value = "";
    return;
  }
  loadedCode.value = "";
  loadError.value = outcome.error || "文件为空或不存在";
}

watch(
  [() => props.src, () => props.messageId],
  () => void load(),
  { immediate: true },
);
</script>

<style scoped>
.pai-agent-embed-loading {
  display: flex;
  align-items: center;
  gap: 0.45rem;
  margin: 0.25rem 0;
  padding: 0.75rem 0.1rem;
  font-size: var(--text-xs);
  color: color-mix(in srgb, currentColor 55%, transparent);
}

.pai-sandbox-loading-dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 999px;
  background: var(--color-primary, currentColor);
  opacity: 0.7;
  animation: pai-agent-embed-pulse 1.1s ease-in-out infinite;
}

@keyframes pai-agent-embed-pulse {
  0%, 100% { transform: scale(0.7); opacity: 0.4; }
  50% { transform: scale(1); opacity: 0.9; }
}

.pai-agent-embed-fallback {
  margin: 0.25rem 0;
  padding: 0.55rem 0.7rem;
  border: 1px dashed color-mix(in srgb, currentColor 20%, transparent);
  border-radius: 0.5rem;
}

.pai-agent-embed-fallback-text {
  font-size: var(--text-xs);
  color: color-mix(in srgb, currentColor 65%, transparent);
}

.pai-agent-embed-fallback-src {
  margin: 0.35rem 0 0;
  font-family: var(--app-code-font-family, monospace);
  font-size: 0.72rem;
  color: color-mix(in srgb, currentColor 55%, transparent);
  white-space: pre-wrap;
  word-break: break-all;
}
</style>
