<script setup lang="ts">
// 工具卡展开时只读缩略图，点击时再取原图。附件缺失不影响回执正文。
import { ref, watch } from "vue";
import { readTransportChatImage } from "../../../services/tauri-api";

const props = defineProps<{
  path: string;
  mime?: string;
}>();

const emit = defineEmits<{
  (e: "previewImage", payload: { mime: string; dataUrl: string; localPath: string }): void;
}>();

const dataUrl = ref("");
const resolvedMime = ref(String(props.mime || "image/png"));

watch(
  () => [props.path, props.mime] as const,
  async ([path, mime]) => {
    dataUrl.value = "";
    const normalizedPath = String(path || "").trim();
    if (!normalizedPath) return;
    const requestedMime = String(mime || "").trim() || "image/png";
    try {
      const result = await readTransportChatImage({ path: normalizedPath, mime: requestedMime, maxEdge: 512 });
      const next = String(result?.dataUrl || "").trim();
      if (!next) return;
      if (props.path !== path) return;
      resolvedMime.value = String(result?.mime || requestedMime);
      dataUrl.value = next;
    } catch {
      // 文件被挪走或宿主读不了：结果区保留回执文字，不弹错
    }
  },
  { immediate: true },
);

async function preview() {
  if (!dataUrl.value) return;
  const path = props.path;
  const original = await readTransportChatImage({ path, original: true }).catch(() => null);
  if (path !== props.path || !dataUrl.value) return;
  emit("previewImage", {
    mime: original?.mime || resolvedMime.value,
    dataUrl: original?.dataUrl || dataUrl.value,
    localPath: path,
  });
}
</script>

<template>
  <img
    v-if="dataUrl"
    :src="dataUrl"
    class="pai-tool-result-image"
    draggable="false"
    @click.stop="preview"
  />
</template>
