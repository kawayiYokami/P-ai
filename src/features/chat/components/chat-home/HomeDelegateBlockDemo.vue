<template>
  <div
    class="relative flex h-[560px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-100"
    :style="tileWallVars"
  >
    <div class="flex shrink-0 flex-wrap items-center gap-3 border-b border-base-300 px-3 py-2 text-xs">
      <label class="flex items-center gap-1">
        数据
        <PaiSelect :model-value="sampleKey" :options="sampleOptions" size="xs" @update:model-value="onSampleKeyChange" />
      </label>
      <span class="text-base-content/50">运行中的排最前，已结束跟随；行数超出后在卡内滚动</span>
    </div>
    <div class="min-h-0 flex-1 overflow-auto p-4">
      <HomeTileFlow class="max-w-[560px]">
        <HomeDelegateBlock :delegates="current.delegates" :col-span="2" :row-span="current.rowSpan" @open="noop" />
      </HomeTileFlow>
    </div>
    <div class="shrink-0 border-t border-base-300 px-3 py-2 text-xs text-base-content/45">
      mock：直接喂委托摘要，点击整块或任意一行被丢弃、不切右面板。
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * 首页委托聚合卡的 demo：喂几档 mock 委托摘要，不碰后端状态。
 */
import { computed, ref } from "vue";
import type { ConversationDelegateStatusSummary } from "../../../../types/app";
import HomeDelegateBlock from "./HomeDelegateBlock.vue";
import HomeTileFlow from "./HomeTileFlow.vue";
import PaiSelect from "../../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../../shared/components/PaiSelect.vue";

function delegate(
  id: string,
  title: string,
  status: ConversationDelegateStatusSummary["status"],
  active: boolean,
  elapsedMs: number,
  updatedAt: string,
): ConversationDelegateStatusSummary {
  return {
    delegateId: id,
    title,
    status,
    active,
    elapsedMs,
    requestCount: Math.max(1, Math.round(elapsedMs / 15_000)),
    toolCallCount: Math.max(1, Math.round(elapsedMs / 25_000)),
    tokenCount: Math.max(1, elapsedMs) * 4,
    lastToolName: active ? "exec" : "finish",
    updatedAt,
  } as ConversationDelegateStatusSummary;
}

const samples = [
  {
    key: "mixed",
    label: "运行中 + 已结束",
    rowSpan: 2,
    delegates: [
      delegate("d1", "排查后台任务页加载失败", "running", true, 62_000, "2026-12-19T10:01:02Z"),
      delegate("d2", "补齐单元测试", "delivered", true, 125_000, "2026-12-19T10:01:00Z"),
      delegate("d3", "整理发布说明", "completed", false, 30_000, "2026-12-19T09:58:00Z"),
      delegate("d4", "审查看板写入出口的改动", "failed", false, 48_000, "2026-12-19T09:57:00Z"),
      delegate("d5", "把快捷键设置页接进设置导航", "completed", false, 211_000, "2026-12-19T09:55:00Z"),
    ],
  },
  {
    key: "single",
    label: "只有一条运行中",
    rowSpan: 1,
    delegates: [
      delegate("d1", "排查后台任务页加载失败", "running", true, 62_000, "2026-12-19T10:01:02Z"),
    ],
  },
  {
    key: "empty",
    label: "无委托",
    rowSpan: 1,
    delegates: [],
  },
];

const sampleKey = ref("mixed");
const sampleOptions: PaiSelectOption[] = samples.map((item) => ({ value: item.key, label: item.label }));
const current = computed(() => samples.find((item) => item.key === sampleKey.value) ?? samples[0]);

function onSampleKeyChange(value: string | number) {
  sampleKey.value = String(value);
}

function noop() {
  // 交互在 demo 里丢掉：点击不切右面板，也不写库
}

/**
 * 磁贴墙「磁贴态」那套卡面变量，来自 ChatHomePanel 的 `[data-tile-style='tile']`。
 * 这里显式补一份，否则卡面没有底色与描边，截出来是假图。
 */
const tileWallVars = {
  "--pai-home-wall-pad": "1rem",
  "--pai-home-gap-size": "1rem",
  "--pai-home-card-bg": "var(--color-base-100)",
  "--pai-home-card-bg-hover": "color-mix(in oklab, var(--color-base-200) 70%, transparent)",
  "--pai-home-card-radius": "var(--radius-box)",
  "--pai-home-card-shadow":
    "inset 0 0 0 1px color-mix(in oklab, var(--color-base-content) 10%, transparent)",
};
</script>
