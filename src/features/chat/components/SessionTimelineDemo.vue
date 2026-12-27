<template>
  <div class="flex flex-col gap-3">
    <GalleryControls>
      <label class="flex items-center gap-1">
        宽度
        <PaiSelect :model-value="demoWidth" :options="WIDTH_OPTIONS" size="xs" @update:model-value="onDemoWidthChange" />
      </label>
      <button type="button" class="btn btn-xs" @click="resetDemo">重置</button>
    </GalleryControls>

    <div
      class="relative flex h-[640px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-200 transition-[width] duration-200"
      :style="{ width: `min(${demoWidth}px, 100%)` }"
    >
      <div class="flex min-h-0 flex-1 flex-col gap-2 overflow-hidden p-3">
        <div class="h-9 w-2/3 self-start rounded-xl bg-base-100/80"></div>
        <div class="h-14 w-4/5 self-end rounded-xl bg-primary/15"></div>
        <div class="h-9 w-1/2 self-start rounded-xl bg-base-100/80"></div>
        <div class="h-12 w-3/5 self-end rounded-xl bg-primary/15"></div>
      </div>

      <button
        v-if="!panelOpen"
        type="button"
        class="absolute right-2 top-2 z-30 flex items-center rounded-full p-2"
        :class="FROST_SURFACE"
        aria-label="展开会话时间线"
        @click="panelOpen = true"
      >
        <AppIcon name="route" class="h-4 w-4 shrink-0" />
      </button>

      <Transition
        enter-active-class="transition duration-150 ease-out"
        enter-from-class="opacity-0"
        leave-active-class="transition duration-100 ease-in"
        leave-to-class="opacity-0"
      >
        <div
          v-if="panelOpen"
          class="absolute inset-0 z-20 flex items-center justify-center"
        >
          <div
            class="absolute inset-0 bg-black/45 backdrop-blur-md"
            @click="panelOpen = false"
          ></div>
          <div
            class="relative flex max-h-[80%] w-[92%] max-w-md flex-col overflow-hidden rounded-box border border-base-300 bg-base-100 shadow-xl"
            @click.stop
          >
            <OverlayScrollArea
              :key="`${stage}-${selectedChapterId || 'all'}`"
              class="min-h-0 flex-1"
              scroller-class="h-full"
            >
              <Transition name="stage" mode="out-in">
                <!-- 一阶段：章节概览，只留标题 -->
                <div v-if="stage === 'chapters'" key="chapters" class="flex flex-col p-2">
                  <button
                    v-for="chapter in chapters"
                    :key="chapter.id"
                    type="button"
                    class="flex w-full items-center gap-2 rounded-field px-3 py-2.5 text-left text-sm transition-colors hover:bg-base-200/70"
                    :class="chapter.current ? 'font-medium text-base-content' : 'text-base-content/75'"
                    @click="enterChapter(chapter.id)"
                  >
                    <span
                      class="h-1.5 w-1.5 shrink-0 rounded-full"
                      :class="chapter.current ? 'bg-primary' : 'bg-transparent'"
                      aria-hidden="true"
                    ></span>
                    <span class="min-w-0 truncate">{{ chapter.title }}</span>
                  </button>
                </div>

                <!-- 二阶段：会话概览，只留返回箭头 + 发言人 + 截断正文 -->
                <div v-else key="conversation" class="flex flex-col p-2">
                  <button
                    type="button"
                    class="mb-1 flex h-8 w-8 items-center justify-center self-start rounded-full text-base-content/55 transition-colors hover:bg-base-200/70 hover:text-base-content"
                    aria-label="返回章节"
                    @click="backToChapters"
                  >
                    <AppIcon name="arrow-left" class="h-4 w-4" aria-hidden="true" />
                  </button>
                  <button
                    v-for="message in selectedChapter?.messages || []"
                    :key="message.id"
                    type="button"
                    class="rounded-field px-3 py-2 text-left transition-colors"
                    :class="selectedMessageId === message.id
                      ? 'bg-primary/10 text-base-content'
                      : 'hover:bg-base-200/70'"
                    @click="selectedMessageId = message.id"
                  >
                    <div class="text-xs leading-none text-base-content/45">{{ message.speaker }}</div>
                    <div class="mt-1 line-clamp-2 text-sm leading-snug text-base-content/85">{{ message.text }}</div>
                  </button>
                </div>
              </Transition>
            </OverlayScrollArea>
          </div>
        </div>
      </Transition>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import AppIcon from "../../shared/components/AppIcon.vue";
import GalleryControls from "../../dev-gallery/GalleryControls.vue";
import PaiSelect from "../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../shared/components/PaiSelect.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import { FROST_SURFACE } from "./session-float-styles";

type TimelineStage = "chapters" | "conversation";
type DemoMessage = { id: string; role: "user" | "assistant"; speaker: string; text: string };
type DemoChapter = { id: string; title: string; current?: boolean; messages: DemoMessage[] };

const WIDTH_OPTIONS: PaiSelectOption[] = [
  { value: 618, label: "618" },
  { value: 480, label: "480" },
  { value: 400, label: "400" },
];

const demoWidth = ref(618);

function onDemoWidthChange(value: string | number) {
  demoWidth.value = Number(value);
}
const panelOpen = ref(true);
const stage = ref<TimelineStage>("chapters");
const selectedChapterId = ref<string | null>(null);
const selectedMessageId = ref<string | null>(null);

const chapters: DemoChapter[] = [
  {
    id: "ch-openmcp",
    title: "openmcp 端点合并",
    messages: [
      { id: "m-101", role: "user", speaker: "红豆", text: "为什么是新增独立的呀？直接扩展现有的不就好了。" },
      { id: "m-102", role: "assistant", speaker: "小黑塔前端型", text: "已改成扩展 pai_tool_server 的 axum Router 与监听器，现有路径行为不变。" },
      { id: "m-103", role: "user", speaker: "红豆", text: "对外的 token 跟 harness 不一样，不一样就做不一样的处理。" },
      { id: "m-104", role: "assistant", speaker: "小黑塔前端型", text: "同一个端点按 token 分流：现有 token 走 ACP，openmcp key 走对外无会话逻辑。" },
    ],
  },
  {
    id: "ch-network",
    title: "网络访问页重构",
    messages: [
      { id: "m-201", role: "user", speaker: "红豆", text: "不要缝缝补补，直接按原型整页重写，给完整 MCP JSON，IPv6 也加上。" },
      { id: "m-202", role: "assistant", speaker: "纳西妲", text: "已重写 NetworkAccessTab，四块结构，删掉当前连接、链接状态和分散的保存钮。" },
      { id: "m-203", role: "user", speaker: "红豆", text: "本机地址只留 127.0.0.1，不要把 [::1] 列出来。" },
      { id: "m-204", role: "assistant", speaker: "小黑塔前端型", text: "本机只显示 127.0.0.1，IPv6 只出现在局域网地址里。" },
    ],
  },
  {
    id: "ch-recall",
    title: "队列撤回附件回填",
    messages: [
      { id: "m-301", role: "user", speaker: "红豆", text: "队列里的附件撤回时没有回到输入面板，文字回来了图片和文件丢了。" },
      { id: "m-302", role: "assistant", speaker: "小黑塔前端型", text: "后端带回 images 与 attachments，前端撤回时追加回两个附件数组。" },
      { id: "m-303", role: "user", speaker: "红豆", text: "原有附件不要丢，顺序也别乱。" },
      { id: "m-304", role: "assistant", speaker: "小黑塔前端型", text: "顺序追加并补预览，同一条事件去重，前后端测试通过。" },
    ],
  },
  {
    id: "ch-toolbar",
    title: "工具栏收紧为 sm",
    messages: [
      { id: "m-401", role: "user", speaker: "红豆", text: "我们这个 bar 的尺寸变得好大，改成 sm 的，比例你优化下。" },
      { id: "m-402", role: "assistant", speaker: "小黑塔前端型", text: "外框内边距收到 px-2 py-1，胶囊与圆钮改用 btn-sm，图标与间距同步收小。" },
      { id: "m-403", role: "user", speaker: "红豆", text: "队友图标比时间线的小，是 btn 写错了吗？" },
      { id: "m-404", role: "assistant", speaker: "小黑塔前端型", text: "不是，图标一个 14px 一个 16px，已统一成 16px。" },
    ],
  },
  {
    id: "ch-timeline",
    title: "时间线改为点击展开",
    current: true,
    messages: [
      { id: "m-501", role: "user", speaker: "红豆", text: "时间线按钮不要路过就变，应该点下去才出现。" },
      { id: "m-502", role: "assistant", speaker: "小黑塔前端型", text: "已移除悬停触发，只保留点击展开。" },
      { id: "m-503", role: "user", speaker: "红豆", text: "重新设计一下。一阶段是章节概览，二阶段是会话概览。" },
      { id: "m-504", role: "assistant", speaker: "小黑塔前端型", text: "先出一版极度简洁的两阶段 demo：章节列表点进去，再看该章节的消息。" },
    ],
  },
];

const selectedChapter = computed(() => chapters.find((chapter) => chapter.id === selectedChapterId.value) || null);

function resetDemo() {
  panelOpen.value = true;
  stage.value = "chapters";
  selectedChapterId.value = null;
  selectedMessageId.value = null;
}

function enterChapter(chapterId: string) {
  selectedChapterId.value = chapterId;
  selectedMessageId.value = null;
  stage.value = "conversation";
}

function backToChapters() {
  stage.value = "chapters";
  selectedMessageId.value = null;
}
</script>

<style scoped>
.stage-enter-active,
.stage-leave-active {
  transition: opacity 0.12s ease;
}

.stage-enter-from,
.stage-leave-to {
  opacity: 0;
}
</style>
