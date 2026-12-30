<script setup lang="ts">
/**
 * 工具结果里的本地图片：`read_media` 的回执正文只有一句「image: 文件名」，
 * 图片本身在模型侧；卡片上要看到图就得按参数里的路径读回来。
 *
 * 只在结果区展开时挂载，读不到就什么都不画（回执文字照旧）。
 */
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
      const result = await readTransportChatImage({ path: normalizedPath, mime: requestedMime, original: true });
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

function preview(): void {
  if (!dataUrl.value) return;
  emit("previewImage", { mime: resolvedMime.value, dataUrl: dataUrl.value, localPath: props.path });
}
</script>

<template>
  <img
    v-if="dataUrl"
    :src="dataUrl"
    class="pai-tool-result-image"
    draggable="false"
    @click="preview"
  />
</template>
