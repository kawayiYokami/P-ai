<template>
  <!--
    外部智能体卡片的版本与一键更新：三种状态各一张卡，数据由模块级发现缓存注入，
    走的是面板真实的读取路径（`peekModelEntry`），不是另造一份 props。
  -->
  <div
    class="relative flex h-[720px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-100"
    :style="{ width: `min(${demoWidth}px, 100%)` }"
  >
    <div class="flex flex-wrap items-center gap-3 border-b border-base-300 px-3 py-2 text-xs">
      <label class="flex items-center gap-1">
        宽度
        <PaiSelect :model-value="demoWidth" :options="WIDTH_OPTIONS" size="xs" @update:model-value="onDemoWidthChange" />
      </label>
      <label class="flex items-center gap-1">
        状态
        <PaiSelect :model-value="demoState" :options="STATE_OPTIONS" size="xs" @update:model-value="onDemoStateChange" />
      </label>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto p-4">
      <div class="config-grid-auto-sm items-start">
        <ExternalAgentCard
          v-for="entry in visibleCards"
          :key="entry.item.program"
          :item="entry.item"
          :model-key="entry.key"
        />
      </div>
    </div>

    <p class="border-t border-base-300 px-3 py-2 text-xs text-base-content/50">
      数据说明：版本六项来自「检查」返回，未检查的行显示「未检查」并给一个检查入口，不当错误。
      可升级的行显示当前版本、最新版本与「更新」按钮；不支持升级的行不出按钮，原因只是行小字，不弹窗。
      交互被 mock：发现结果直接写进模块级缓存，不发请求；点「更新」会去打真实命令，demo 页没有后端，因此只会显示一条失败提示。
    </p>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { ExternalAgentScanItem } from "../../../../types/app";
import ExternalAgentCard from "./ExternalAgentCard.vue";
import PaiSelect from "../../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../../shared/components/PaiSelect.vue";
import { externalAgentCacheKey } from "./external-agent-key";
import { loadModelEntry } from "./external-agent-model-cache";

const WIDTH_OPTIONS: PaiSelectOption[] = [
  { value: 420, label: "420" },
  { value: 620, label: "620" },
  { value: 860, label: "860" },
];
const STATE_OPTIONS: PaiSelectOption[] = [
  { value: "mixed", label: "三种状态并排" },
  { value: "update", label: "可升级" },
  { value: "unsupported", label: "不支持升级" },
  { value: "unchecked", label: "未检查" },
];

const demoWidth = ref(620);
const demoState = ref<"mixed" | "update" | "unsupported" | "unchecked">("mixed");

function onDemoWidthChange(value: string | number) {
  demoWidth.value = Number(value);
}

function onDemoStateChange(value: string | number) {
  demoState.value = value as "mixed" | "update" | "unsupported" | "unchecked";
}

function scanItem(program: string, enabledAgentId: string): ExternalAgentScanItem {
  return {
    backend: "acp",
    program,
    displayName: program === "claude" ? "Claude Code" : program === "codex" ? "Codex" : "Antigravity",
    path: `/usr/local/bin/${program}`,
    version: "1.4.2",
    detected: true,
    available: true,
    enabledAgentId,
  };
}

type DemoCard = { item: ExternalAgentScanItem; key: string };

const updateCard: DemoCard = {
  item: scanItem("claude", "agent-claude"),
  key: externalAgentCacheKey(scanItem("claude", "agent-claude")),
};
const unsupportedCard: DemoCard = {
  item: scanItem("codex", "agent-codex"),
  key: externalAgentCacheKey(scanItem("codex", "agent-codex")),
};
const uncheckedCard: DemoCard = {
  item: scanItem("agy", "agent-agy"),
  key: externalAgentCacheKey(scanItem("agy", "agent-agy")),
};

const visibleCards = computed<DemoCard[]>(() => {
  if (demoState.value === "update") return [updateCard];
  if (demoState.value === "unsupported") return [unsupportedCard];
  if (demoState.value === "unchecked") return [uncheckedCard];
  return [updateCard, unsupportedCard, uncheckedCard];
});

/** 假发现结果：直接写进缓存，卡片按真实路径读出来。 */
function seed(card: DemoCard, discovery: { installedVersion?: string; latestVersion?: string; canUpdate?: boolean; unsupportedReason?: string; updateCommand?: string } | null) {
  if (!discovery) return;
  void loadModelEntry(
    card.key,
    { backend: card.item.backend, program: card.item.program },
    async () => ({
      supported: true,
      models: [],
      installedVersion: discovery.installedVersion || "",
      latestVersion: discovery.latestVersion || "",
      updateCommand: discovery.updateCommand || "",
      canUpdate: discovery.canUpdate === true,
      unsupportedReason: discovery.unsupportedReason || "",
      admin: false,
    }),
  );
}

function seedAll(): void {
  seed(updateCard, {
    installedVersion: "1.4.2",
    latestVersion: "2.0.1",
    canUpdate: true,
    updateCommand: "npm i -g @anthropic-ai/claude-code@latest",
  });
  seed(unsupportedCard, {
    installedVersion: "0.9.7",
    canUpdate: false,
    unsupportedReason: "这个安装方式没有已确认的发布源",
  });
  // 未检查的那张故意不 seed：`checked` 为假时才走「未检查 + 检查升级」这条路
}

seedAll();
watch(demoState, seedAll);
</script>
