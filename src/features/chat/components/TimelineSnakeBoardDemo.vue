<template>
  <div class="flex flex-col gap-3">
    <GalleryControls>
      <label class="flex items-center gap-1">
        演示宽度
        <PaiSelect :model-value="demoWidth" :options="WIDTH_OPTIONS" size="xs" @update:model-value="onDemoWidthChange" />
      </label>
      <label class="flex cursor-pointer items-center gap-1">
        <input v-model="withPreview" type="checkbox" class="checkbox checkbox-xs" />
        含预览点
      </label>
      <label class="flex cursor-pointer items-center gap-1">
        点数
        <PaiSelect :model-value="anchorCount" :options="ANCHOR_COUNT_OPTIONS" size="xs" @update:model-value="onAnchorCountChange" />
      </label>
      <span class="text-base-content/45">蛇形时间线浮条：与工作条同一条胶囊，只换内容</span>
    </GalleryControls>

    <!--
      模拟聊天中栏：上面是滚动消息区（data-chat-scroll-pane），下面是悬浮条。
      层级与 ChatView 一致——蛇板按 anchorEl 找 data-chat-center-pane，再往里找
      data-chat-scroll-pane 当边界，缺一层就会退回整条中栏、掉进输入区。
    -->
    <div
      class="relative flex h-[640px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-200"
      :style="{ width: `min(${demoWidth}px, 100%)` }"
    >
      <div data-chat-center-pane="true" class="relative flex min-h-0 flex-1 flex-col">
        <div data-chat-scroll-pane="true" class="min-h-0 flex-1 overflow-y-auto p-3">
          <div class="mb-2 h-9 w-2/3 rounded-xl bg-base-100/80"></div>
          <div class="mb-2 ml-auto h-14 w-4/5 rounded-xl bg-primary/15"></div>
          <div class="mb-2 h-9 w-1/2 rounded-xl bg-base-100/80"></div>
          <div class="mb-2 ml-auto h-12 w-3/5 rounded-xl bg-primary/15"></div>
          <div class="h-9 w-2/5 rounded-xl bg-base-100/80"></div>
        </div>

        <!-- 底部一行：工作条胶囊 + 时间线圆钮，两者并排，方便直接比高度与圆角 -->
        <div class="flex items-end gap-2 px-4 pb-4">
          <div
            data-demo-workbar
            class="flex min-w-0 flex-1 items-center gap-2 rounded-full border border-base-300 bg-base-100 px-4 py-2.5 text-xs"
          >
            <!-- 真实工作条里有一批 btn-md 圆钮，撑出 52px 的条高；这里放一颗等尺寸占位，别用纯文字把条压矮 -->
            <span class="btn btn-md btn-ghost btn-circle shrink-0 pointer-events-none" aria-hidden="true"></span>
            <span class="text-base-content/60">无限期</span>
            <span class="text-base-content/30">|</span>
            <span class="truncate">easy_call_ai</span>
          </div>
          <div class="relative flex h-10 shrink-0 items-center">
            <TimelineSnakeBoard
              :visible="true"
              :anchors="anchors"
              :active-index="2"
              :hovered-index="null"
              :anchor-el="timelineButtonRef"
              :preview-enabled="withPreview"
              preview-label="打开时间线预览"
              @hover="() => {}"
              @jump="() => {}"
              @preview="() => {}"
              @enter-zone="() => {}"
              @leave-zone="() => {}"
            />
            <!-- 蛇板的定位锚点：真实应用里它就是这颗圆钮，展开时自身隐藏、由蛇板顶上 -->
            <button
              ref="timelineButtonRef"
              type="button"
              class="btn btn-md btn-circle shrink-0 border border-base-300 bg-base-100 text-base-content shadow-none invisible"
              aria-hidden="true"
            ></button>
          </div>
        </div>
      </div>
    </div>

    <p class="text-xs leading-relaxed text-base-content/60">
      喂了 {{ anchorCount }} 个锚点（第 2 个是章节标记）。蛇板固定渲染在展开态，
      悬停、跳转、预览全部接到空函数；按钮位置用一个空白占位块撑住，
      真实应用里它就是工作条最右那颗圆钮。
    </p>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import GalleryControls from "../../dev-gallery/GalleryControls.vue";
import PaiSelect from "../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../shared/components/PaiSelect.vue";
import TimelineSnakeBoard from "./TimelineSnakeBoard.vue";

const WIDTH_OPTIONS: PaiSelectOption[] = [
  { value: 618, label: "618 · 聊天窗实际" },
  { value: 520, label: "520" },
  { value: 420, label: "420 · 压测" },
];
const ANCHOR_COUNT_OPTIONS: PaiSelectOption[] = [
  { value: 3, label: "3" },
  { value: 6, label: "6" },
  { value: 14, label: "14 · 换行" },
];

const demoWidth = ref(618);
const withPreview = ref(true);
const anchorCount = ref(6);
const timelineButtonRef = ref<HTMLElement | null>(null);

function onDemoWidthChange(value: string | number) {
  demoWidth.value = Number(value);
}

function onAnchorCountChange(value: string | number) {
  anchorCount.value = Number(value);
}

const anchors = computed(() =>
  Array.from({ length: anchorCount.value }, (_, index) => ({
    id: `demo-anchor-${index}`,
    userText: `第 ${index + 1} 轮提问：这条锚点用来量点阵尺寸与间距`,
    assistantTail: `第 ${index + 1} 轮回复`,
    userSpeaker: "红豆",
    assistantSpeaker: "大黑塔",
    index,
    kind: index === 1 ? "chapter" as const : "message" as const,
  })),
);
</script>
