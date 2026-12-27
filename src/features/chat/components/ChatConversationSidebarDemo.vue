<template>
  <div class="space-y-3">
    <GalleryControls>
      <span class="text-base-content/60">宽度</span>
      <PaiSelect :model-value="demoWidth" :options="WIDTH_OPTIONS" size="xs" @update:model-value="onDemoWidthChange" />
      <template #hint>
        使用真实 ChatConversationSidebar 组件与 mock 概览数据：含 4 级分支缩进（3 级封顶）、执行中、未读、待审查与最近会话区块。
      </template>
    </GalleryControls>

    <div
      class="relative flex h-[720px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-200"
      :style="{ width: `min(${demoWidth}px, 100%)` }"
    >
      <ChatConversationSidebar
        :items="MOCK_ITEMS"
        :active-conversation-id="activeConversationId"
        user-alias="红豆"
        user-avatar-url=""
        :persona-name-map="PERSONA_NAME_MAP"
        :persona-avatar-url-map="PERSONA_AVATAR_URL_MAP"
        :active-tab="activeTab"
        :chat-model-options="[]"
        :api-providers="MOCK_API_PROVIDERS"
        @update:active-tab="activeTab = $event"
        @select="(payload) => { activeConversationId = payload.conversationId; }"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import type { ApiProviderConfigItem, ChatConversationOverviewItem } from "../../../types/app";
import type { ConversationSidebarTab } from "../utils/conversation-sections";
import ChatConversationSidebar from "./ChatConversationSidebar.vue";
import GalleryControls from "../../dev-gallery/GalleryControls.vue";
import PaiSelect from "../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../shared/components/PaiSelect.vue";

const WIDTH_OPTIONS: PaiSelectOption[] = [
  { value: 280, label: "280px" },
  { value: 320, label: "320px" },
  { value: 360, label: "360px" },
];

const demoWidth = ref(320);

function onDemoWidthChange(value: string | number) {
  demoWidth.value = Number(value);
}
const activeTab = ref<ConversationSidebarTab>("local");
const activeConversationId = ref("conv-root");

const PERSONA_NAME_MAP: Record<string, string> = {
  "agent-herta": "大黑塔",
  "agent-mona": "莫娜",
};

const PERSONA_AVATAR_URL_MAP: Record<string, string> = {};

function minutesAgo(minutes: number): string {
  return new Date(Date.now() - minutes * 60_000).toISOString();
}

function daysAgo(days: number): string {
  return new Date(Date.now() - days * 86_400_000).toISOString();
}

const MOCK_API_PROVIDERS: ApiProviderConfigItem[] = [
  {
    id: "provider-magpie",
    name: "magpie",
    requestFormat: "openai",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "https://api.example.com/v1",
    apiKeys: [],
    cachedModelOptions: [],
    models: [
      {
        model: "opencode-go/mimo-v2.6-flash",
        enableImage: false,
        enableTools: true,
        temperature: 0.7,
        contextWindowTokens: 128_000,
      },
    ],
  },
];

const MOCK_ITEMS: ChatConversationOverviewItem[] = [
  {
    conversationId: "conv-root",
    kind: "local_unarchived",
    title: "侧边会话栏重构",
    agentId: "agent-herta",
    workspaceLabel: "easy_call_ai",
    workspaceRootPath: "E:/github/easy_call_ai",
    lastMessageAt: minutesAgo(2),
    updatedAt: minutesAgo(2),
    messageCount: 18,
    unreadCount: 0,
    questionCount: 1,
    previewMessages: [
      { messageId: "m1", role: "user", createdAt: minutesAgo(4), textPreview: "只保留智能体分组和项目分组" },
      { messageId: "m2", role: "assistant", speakerAgentId: "agent-herta", createdAt: minutesAgo(2), textPreview: "已完成单行重构，缩进最多三层。" },
    ],
  },
  {
    conversationId: "conv-branch-1",
    kind: "local_unarchived",
    title: "分支撑开：父会话缩进",
    parentConversationId: "conv-root",
    agentId: "agent-herta",
    workspaceLabel: "easy_call_ai",
    workspaceRootPath: "E:/github/easy_call_ai",
    lastMessageAt: minutesAgo(3),
    updatedAt: minutesAgo(3),
    messageCount: 6,
    unreadCount: 0,
    previewMessages: [
      { messageId: "b1-m1", role: "assistant", speakerAgentId: "agent-herta", createdAt: minutesAgo(3), textPreview: "第一级分支缩进。" },
    ],
  },
  {
    conversationId: "conv-branch-2",
    kind: "local_unarchived",
    title: "分支再分支：第二层缩进",
    parentConversationId: "conv-branch-1",
    agentId: "agent-herta",
    workspaceLabel: "easy_call_ai",
    workspaceRootPath: "E:/github/easy_call_ai",
    lastMessageAt: minutesAgo(4),
    updatedAt: minutesAgo(4),
    messageCount: 4,
    unreadCount: 0,
  },
  {
    conversationId: "conv-branch-3",
    kind: "local_unarchived",
    title: "第三层缩进（封顶前）",
    parentConversationId: "conv-branch-2",
    agentId: "agent-herta",
    workspaceLabel: "easy_call_ai",
    workspaceRootPath: "E:/github/easy_call_ai",
    lastMessageAt: minutesAgo(5),
    updatedAt: minutesAgo(5),
    messageCount: 2,
    unreadCount: 0,
  },
  {
    conversationId: "conv-branch-4",
    kind: "local_unarchived",
    title: "第四层起缩进不再增加",
    parentConversationId: "conv-branch-3",
    agentId: "agent-herta",
    workspaceLabel: "easy_call_ai",
    workspaceRootPath: "E:/github/easy_call_ai",
    lastMessageAt: minutesAgo(6),
    updatedAt: minutesAgo(6),
    messageCount: 2,
    unreadCount: 0,
  },
  {
    conversationId: "conv-busy",
    kind: "local_unarchived",
    title: "内存快照与单写者写盘",
    agentId: "agent-mona",
    workspaceLabel: "easy_call_ai",
    workspaceRootPath: "E:/github/easy_call_ai",
    runtimeState: "assistant_streaming",
    lastMessageAt: minutesAgo(8),
    updatedAt: minutesAgo(8),
    messageCount: 12,
    unreadCount: 0,
    previewMessages: [
      { messageId: "busy-1", role: "assistant", speakerAgentId: "agent-mona", createdAt: minutesAgo(8), textPreview: "正在跑单测与增量刷新。" },
    ],
  },
  {
    conversationId: "conv-unread",
    kind: "local_unarchived",
    title: "skill 文档整理",
    agentId: "agent-herta",
    workspaceLabel: "paimonhome",
    workspaceRootPath: "E:/github/paimonhome",
    lastMessageAt: minutesAgo(12),
    updatedAt: minutesAgo(12),
    messageCount: 9,
    unreadCount: 3,
    previewMessages: [
      { messageId: "u-1", role: "assistant", speakerAgentId: "agent-herta", createdAt: minutesAgo(12), textPreview: "整理完了，等你过一眼。" },
    ],
  },
  {
    conversationId: "conv-old-1",
    kind: "local_unarchived",
    title: "腾讯云 CNB 管理 git",
    agentId: "agent-herta",
    workspaceLabel: "easy_call_ai",
    workspaceRootPath: "E:/github/easy_call_ai",
    lastMessageAt: daysAgo(127),
    updatedAt: daysAgo(127),
    messageCount: 6,
    unreadCount: 0,
  },
  {
    conversationId: "conv-old-2",
    kind: "local_unarchived",
    title: "多线修复与部门选项定案",
    agentId: "agent-mona",
    workspaceLabel: "easy_call_ai",
    workspaceRootPath: "E:/github/easy_call_ai",
    lastMessageAt: daysAgo(127),
    updatedAt: daysAgo(127),
    messageCount: 4,
    unreadCount: 0,
  },
  {
    conversationId: "conv-old-3",
    kind: "local_unarchived",
    title: "天空岛目录结构整理",
    agentId: "agent-herta",
    workspaceLabel: "天空岛",
    workspaceRootPath: "E:/github/tiankongdao",
    lastMessageAt: daysAgo(126),
    updatedAt: daysAgo(126),
    messageCount: 8,
    unreadCount: 0,
  },
];
</script>
