<template>
  <div class="space-y-3">
    <GalleryControls>
      <label class="flex cursor-pointer items-center gap-1">
        <input v-model="panelOpen" type="checkbox" class="checkbox checkbox-xs" />
        打开搜索覆盖层
      </label>
      <span class="text-base-content/45">真实 PaiConversationSearchPanel（reka-ui Dialog 覆盖层），标题模式可即时输入关键词过滤</span>
    </GalleryControls>

    <div class="relative h-[420px] overflow-hidden rounded-box border border-base-300 bg-base-200 p-4">
      <div class="flex flex-col gap-2 opacity-70">
        <div class="h-9 w-2/3 self-start rounded-xl bg-base-100"></div>
        <div class="h-14 w-4/5 self-end rounded-xl bg-primary/15"></div>
        <div class="h-9 w-1/2 self-start rounded-xl bg-base-100"></div>
      </div>
    </div>

    <PaiConversationSearchPanel
      :open="panelOpen"
      :conversations="MOCK_CONVERSATIONS"
      :agent-options="MOCK_AGENTS"
      :workspace-options="MOCK_WORKSPACES"
      notice=""
      @close="panelOpen = false"
      @select="handleSelect"
    />
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import type { ChatConversationOverviewItem } from "../../../types/app";
import PaiConversationSearchPanel from "./PaiConversationSearchPanel.vue";
import type { ConversationSearchSelection } from "../composables/use-conversation-search";
import GalleryControls from "../../dev-gallery/GalleryControls.vue";

const panelOpen = ref(true);
const lastSelectedId = ref("");

const MOCK_AGENTS = [
  { id: "agent-herta", name: "大黑塔" },
  { id: "agent-mona", name: "莫娜" },
];

const MOCK_WORKSPACES = [
  { path: "E:/github/easy_call_ai", label: "easy_call_ai" },
  { path: "E:/github/paimonhome", label: "paimonhome" },
];

function minutesAgo(minutes: number): string {
  return new Date(Date.now() - minutes * 60_000).toISOString();
}

const MOCK_CONVERSATIONS: ChatConversationOverviewItem[] = [
  {
    conversationId: "conv-search-overlay",
    kind: "local_unarchived",
    title: "会话搜索覆盖层改造",
    agentId: "agent-herta",
    workspaceRootPath: "E:/github/easy_call_ai",
    workspaceLabel: "easy_call_ai",
    updatedAt: minutesAgo(3),
    lastMessageAt: minutesAgo(3),
    messageCount: 12,
    unreadCount: 0,
    previewMessages: [
      { messageId: "m1", role: "user", createdAt: minutesAgo(5), textPreview: "把过滤会话合并进搜索面板，用覆盖层别盖住 ChatView。" },
      { messageId: "m2", role: "assistant", speakerAgentId: "agent-herta", createdAt: minutesAgo(3), textPreview: "已改成 reka-ui Dialog 覆盖层，标题模式沿用旧过滤算法。" },
    ],
  },
  {
    conversationId: "conv-sidebar",
    kind: "local_unarchived",
    title: "侧边会话栏重构",
    agentId: "agent-herta",
    workspaceRootPath: "E:/github/easy_call_ai",
    workspaceLabel: "easy_call_ai",
    updatedAt: minutesAgo(18),
    lastMessageAt: minutesAgo(18),
    messageCount: 18,
    unreadCount: 0,
    previewMessages: [
      { messageId: "m3", role: "assistant", speakerAgentId: "agent-herta", createdAt: minutesAgo(18), textPreview: "分组、拖拽排序与最近区块都已收口。" },
    ],
  },
  {
    conversationId: "conv-timer",
    kind: "local_unarchived",
    title: "定时器会话提醒",
    agentId: "agent-mona",
    workspaceRootPath: "E:/github/paimonhome",
    workspaceLabel: "paimonhome",
    updatedAt: minutesAgo(42),
    lastMessageAt: minutesAgo(42),
    messageCount: 4,
    unreadCount: 0,
    previewMessages: [
      { messageId: "m4", role: "user", createdAt: minutesAgo(42), textPreview: "到点自动给会话发一条提醒。" },
    ],
  },
  {
    conversationId: "conv-memory",
    kind: "local_unarchived",
    title: "内存快照与单写者写盘",
    agentId: "agent-mona",
    workspaceRootPath: "E:/github/easy_call_ai",
    workspaceLabel: "easy_call_ai",
    updatedAt: minutesAgo(75),
    lastMessageAt: minutesAgo(75),
    messageCount: 9,
    unreadCount: 0,
    previewMessages: [
      { messageId: "m5", role: "assistant", speakerAgentId: "agent-mona", createdAt: minutesAgo(75), textPreview: "高频状态常驻内存，落盘走单写者。" },
    ],
  },
];

function handleSelect(selection: ConversationSearchSelection) {
  lastSelectedId.value = selection.conversationId;
  panelOpen.value = false;
}
</script>
