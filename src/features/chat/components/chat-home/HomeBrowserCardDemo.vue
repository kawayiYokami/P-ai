<template>
  <div
    class="relative flex h-[520px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-100"
    :style="tileWallVars"
  >
    <div class="flex shrink-0 flex-wrap items-center gap-3 border-b border-base-300 px-3 py-2 text-xs">
      <label class="flex items-center gap-1">
        页面
        <PaiSelect :model-value="sampleKey" :options="sampleOptions" size="xs" @update:model-value="onSampleKeyChange" />
      </label>
      <span class="text-base-content/50">真实判据：status=running 且地址非空才出现</span>
    </div>
    <div class="min-h-0 flex-1 overflow-auto p-4">
      <HomeTileFlow class="max-w-[560px]">
        <HomeBrowserCard :url="current.url" :title="current.title" :thumbnail="current.thumbnail" @open="noop" />
        <HomeBrowserCard :url="longSample.url" :title="longSample.title" @open="noop" />
      </HomeTileFlow>
    </div>
    <div class="shrink-0 border-t border-base-300 px-3 py-2 text-xs text-base-content/45">
      mock：url 与 title 直接喂进磁贴，点击被丢弃、不切右面板。左边跟随下拉切换，右边固定是长地址样例。
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * 浏览器磁贴的 demo：只喂 url 与 title，不碰后端状态。
 * 显隐判据在 composable 里，这里造不出「没地址就出现」的非法态。
 */
import { computed, ref } from "vue";
import HomeBrowserCard from "./HomeBrowserCard.vue";
import HomeTileFlow from "./HomeTileFlow.vue";
import PaiSelect from "../../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../../shared/components/PaiSelect.vue";

type BrowserSample = {
  key: string;
  label: string;
  url: string;
  title: string;
  /** 后端缩略图 data URL；不给就是纯文字形态 */
  thumbnail?: string;
};

/**
 * 带缩略图的样例：后端那份缩略图是 data URL，这里用一块高饱和纯色 SVG 代替。
 * 用纯色而不是风景图，是为了能一眼看出页面区边缘有没有把卡片那 1px 内描边盖掉。
 */
const SAMPLE_THUMBNAIL = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 400"><rect width="400" height="400" fill="#f59e0b"/><text x="200" y="215" font-family="sans-serif" font-size="44" text-anchor="middle" fill="#7c2d12">缩略图</text></svg>',
)}`;

const samples: BrowserSample[] = [
  { key: "short", label: "短地址", url: "https://example.com/", title: "Example Domain" },
  { key: "thumb", label: "带缩略图", url: "https://example.com/", title: "Example Domain", thumbnail: SAMPLE_THUMBNAIL },
  { key: "deep", label: "深路径", url: "https://github.com/easycall/p-ai/issues/3153", title: "PR #3153 审查意见" },
  { key: "long", label: "长标题", url: "https://www.hugeicons.com/icons", title: "Hugeicons Free Icons — 4,000+ open source icons for your next product" },
  { key: "noTitle", label: "无标题", url: "https://127.0.0.1:43456/sidebar", title: "" },
];

const longSample = {
  url: "https://docs.paimon.app/build/release/one-stop?step=sign&target=windows",
  title: "一站发布：签名预检与产物核对",
};

const sampleKey = ref("thumb");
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
 * 那是 scoped 样式，demo 里套不上，但这几个变量才决定卡面底色、圆角与描边，
 * 漏掉就会截出一张没有卡面的假图，所以在这里显式补一份。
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
