<template>
  <div class="flex flex-col gap-4">
    <GalleryControls>
      <label>状态</label>
      <div class="join">
        <button
          v-for="option in presetOptions"
          :key="option.value"
          class="btn btn-xs join-item"
          :class="{ 'btn-primary': preset === option.value }"
          type="button"
          @click="applyPreset(option.value)"
        >
          {{ option.label }}
        </button>
      </div>
      <template #hint>
        只列出未安装的可选依赖，已就绪项不再展示；缺失项用中性提示色，不写成故障。
      </template>
    </GalleryControls>

    <EnvNoticeBar
      :items="items"
      :installing-key="installingKey"
      :scanning="scanning"
      :last-checked-text="lastCheckedText"
      @rescan="rescan"
      @install="installItem"
    />

    <section class="rounded-box border border-base-300 bg-base-100 p-3">
      <div class="text-xs text-base-content/55">
        提示条固定写法：先说明「不影响基础功能」，缺失项只给具体动作；不用红色错误徽章，也不写「检测到未安装可用终端」这类诊断式措辞。
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import EnvNoticeBar, { type EnvNoticeBarItem } from "./EnvNoticeBar.vue";
import GalleryControls from "../../dev-gallery/GalleryControls.vue";

type Preset = "partial" | "all-ready" | "all-missing";

const presetOptions: Array<{ value: Preset; label: string }> = [
  { value: "partial", label: "部分缺失" },
  { value: "all-ready", label: "全部就绪" },
  { value: "all-missing", label: "全部缺失" },
];

const baseItems: Array<Omit<EnvNoticeBarItem, "installed">> = [
  { key: "git", label: "Git Bash", hint: "终端命令", action: "安装 Git" },
  { key: "node", label: "Node.js", hint: "MCP 工具", action: "安装" },
  { key: "rg", label: "ripgrep", hint: "搜索加速", action: "安装" },
  { key: "python", label: "Python", hint: "代码执行", action: "选择路径" },
];

function itemsForPreset(preset: Preset): EnvNoticeBarItem[] {
  const installedKeys: Record<Preset, string[]> = {
    partial: ["git", "python"],
    "all-ready": ["git", "node", "rg", "python"],
    "all-missing": [],
  };
  return baseItems.map((item) => ({
    ...item,
    installed: installedKeys[preset].includes(item.key),
  }));
}

const preset = ref<Preset>("partial");
const items = ref<EnvNoticeBarItem[]>(itemsForPreset("partial"));
const scanning = ref(false);
const installingKey = ref<string | null>(null);
const lastCheckedText = ref("刚刚检查");

function applyPreset(next: Preset) {
  preset.value = next;
  items.value = itemsForPreset(next);
  installingKey.value = null;
  lastCheckedText.value = "刚刚检查";
}

function rescan() {
  if (scanning.value) return;
  scanning.value = true;
  window.setTimeout(() => {
    scanning.value = false;
    lastCheckedText.value = "刚刚检查";
  }, 600);
}

function installItem(key: string) {
  if (installingKey.value !== null) return;
  installingKey.value = key;
  window.setTimeout(() => {
    items.value = items.value.map((item) =>
      item.key === key ? { ...item, installed: true } : item,
    );
    installingKey.value = null;
    lastCheckedText.value = "刚刚更新";
  }, 700);
}
</script>
