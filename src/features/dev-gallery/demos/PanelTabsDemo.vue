<template>
  <div class="space-y-4">
    <GalleryControls>
      <span class="text-xs text-base-content/70">容器宽度调节：</span>
      <input
        v-model.number="containerWidth"
        type="range"
        min="200"
        max="700"
        step="10"
        class="range range-xs range-primary w-64"
      />
      <span class="font-mono text-xs">{{ containerWidth }}px</span>
      <button type="button" class="btn btn-ghost btn-xs" @click="containerWidth = 360">默认 (360px)</button>
      <button type="button" class="btn btn-ghost btn-xs" @click="containerWidth = 240">窄视口 (240px)</button>
      <button type="button" class="btn btn-ghost btn-xs" @click="containerWidth = 560">宽视口 (560px)</button>
      <button type="button" class="btn btn-ghost btn-xs text-primary" @click="resetTabs">重置标签列表</button>
      <label class="flex items-center gap-1 text-xs">
        <input v-model="navCanGoBack" type="checkbox" class="checkbox checkbox-xs" />
        可后退
      </label>
      <label class="flex items-center gap-1 text-xs">
        <input v-model="navCanGoForward" type="checkbox" class="checkbox checkbox-xs" />
        可前进
      </label>
    </GalleryControls>

    <div class="space-y-4">
      <div>
        <div class="mb-1.5 flex items-center justify-between text-xs font-medium text-base-content/70">
          <span>会话风格 (variant="default")</span>
          <span class="text-micro text-base-content/50">当前激活：{{ activeKey }}</span>
        </div>
        <div
          class="overflow-hidden rounded-box border border-base-300 bg-base-200"
          :style="{ width: `${containerWidth}px`, maxWidth: '100%' }"
        >
          <PanelTabStrip
            :tabs="tabs"
            :active-key="activeKey"
            aria-label="Demo Tabs"
            close-title="关闭"
            @select-tab="(k) => (activeKey = k)"
            @close-tab="onCloseTab"
          />
        </div>
      </div>

      <div>
        <div class="mb-1.5 flex items-center justify-between text-xs font-medium text-base-content/70">
          <span>会话风格 + 右面板导航条 (leading 插槽)</span>
          <span class="text-micro text-base-content/50">后退 / 前进 / 回预览，三颗一组贴在标签左边</span>
        </div>
        <div
          class="overflow-hidden rounded-box border border-base-300 bg-base-200"
          :style="{ width: `${containerWidth}px`, maxWidth: '100%' }"
        >
          <PanelTabStrip
            :tabs="tabs"
            :active-key="activeKey"
            aria-label="Demo Tabs With Nav"
            close-title="关闭"
            @select-tab="(k) => (activeKey = k)"
            @close-tab="onCloseTab"
          >
            <template #leading>
              <ChatRightPanelNav
                :can-go-back="navCanGoBack"
                :can-go-forward="navCanGoForward"
                @go-back="navCanGoBack = false"
                @go-forward="navCanGoForward = false"
                @select-home="() => undefined"
              />
            </template>
          </PanelTabStrip>
        </div>
      </div>

      <div>
        <div class="mb-1.5 flex items-center justify-between text-xs font-medium text-base-content/70">
          <span>文件风格 (variant="file")</span>
          <span class="text-micro text-base-content/50">当前激活：{{ fileActiveKey }}</span>
        </div>
        <div
          class="overflow-hidden rounded-box border border-base-300 bg-base-200"
          :style="{ width: `${containerWidth}px`, maxWidth: '100%' }"
        >
          <PanelTabStrip
            variant="file"
            :tabs="fileTabs"
            :active-key="fileActiveKey"
            aria-label="Demo File Tabs"
            close-title="关闭"
            @select-tab="(k) => (fileActiveKey = k)"
            @close-tab="onCloseFileTab"
          />
        </div>
      </div>

      <div>
        <div class="mb-1.5 flex items-center justify-between text-xs font-medium text-base-content/70">
          <span>队员列表弹层（ChatWorkspaceToolbar 真件，15 名队员）</span>
          <span class="text-micro text-base-content/50">点工具栏右上的队员入口，面板 16rem 高内部滚动</span>
        </div>
        <div class="w-full" :style="{ width: 'min(618px, 100%)' }">
          <ChatWorkspaceToolbar
            :chatting="false"
            :frozen="false"
            workspace-button-label="工作区"
            workspace-button-name="easy_call_ai"
            workspace-work-mode="worktree"
            workspace-permission-kind="approval"
            :show-team-button="true"
            :team-members="teamMembers"
            :team-member-avatar-url-map="avatarMap"
          />
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import GalleryControls from "../GalleryControls.vue";
import PanelTabStrip from "../../shared/components/PanelTabStrip.vue";
import ChatWorkspaceToolbar from "../../chat/components/ChatWorkspaceToolbar.vue";
import ChatRightPanelNav from "../../chat/components/ChatRightPanelNav.vue";
import type { TeamMemberTileItem } from "../../chat/components/team-member-tile";
import type { PanelTabStripItem } from "../../shared/components/panel-tab-strip.types";

function svgDataUrl(svg: string): string {
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

const avatarMap: Record<string, string> = {
  leader: svgDataUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="40" height="40"><rect width="40" height="40" rx="20" fill="#D97706"/><g fill="#FFFFFF" transform="translate(10, 10)"><path d="M10 2.5a1.5 1.5 0 0 0-1.5 1.5v3.2A7.5 7.5 0 0 0 4 10a7.5 7.5 0 0 0 7.5 7.5 7.5 7.5 0 0 0 6-3v1.5a1.5 1.5 0 0 0 3 0V4a1.5 1.5 0 0 0-1.5-1.5H10z" opacity="0.95"/><circle cx="10" cy="10" r="3" fill="#FDE68A"/></g></svg>`),
  小吉祥草王: svgDataUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="40" height="40"><rect width="40" height="40" rx="20" fill="#10B981"/><path d="M20 9c-4 5-3 10 0 14 3-4 4-9 0-14zM14 17c5-2 9 0 11 3-5 2-9 0-11-3zM26 17c-5-2-9 0-11 3 5 2 9 0 11-3z" fill="#ECFDF5"/><circle cx="20" cy="18" r="3" fill="#A7F3D0"/></svg>`),
  莫娜: svgDataUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="40" height="40"><rect width="40" height="40" rx="20" fill="#6366F1"/><path d="M20 8l2.5 8.5L31 19l-8.5 2.5L20 30l-2.5-8.5L9 19l8.5-2.5z" fill="#EEF2FF"/><circle cx="20" cy="19" r="2.5" fill="#C7D2FE"/></svg>`),
  桑多涅: svgDataUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="40" height="40"><rect width="40" height="40" rx="20" fill="#EC4899"/><circle cx="20" cy="20" r="6" fill="#FCE7F3"/><path d="M14 16c3 2 3 6 0 8 3-1 6-1 8-3-2-2-5-2-8-5zM26 16c-3 2-3 6 0 8-3-1-6-1-8-3 2-2 5-2 8-5z" fill="#FFF1F2"/></svg>`),
  钟离: svgDataUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="40" height="40"><rect width="40" height="40" rx="20" fill="#D97706"/><rect x="13" y="13" width="14" height="14" rx="2" fill="none" stroke="#FEF3C7" stroke-width="2.5"/><rect x="17" y="17" width="6" height="6" fill="#FEF3C7"/></svg>`),
  小黑塔: svgDataUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="40" height="40"><rect width="40" height="40" rx="20" fill="#8B5CF6"/><circle cx="20" cy="15" r="4.5" fill="#EDE9FE"/><path d="M13 27c0-4 3.5-6 7-6s7 2 7 6z" fill="#EDE9FE"/></svg>`),
};

const containerWidth = ref(360);
const activeKey = ref("herta");
const navCanGoBack = ref(true);
const navCanGoForward = ref(true);
const fileActiveKey = ref("readme");

const initialTabs: PanelTabStripItem[] = [
  // 不可关闭的标签：悬停只保留原图标，不出现关闭钮（队员标签的真实形态）
  {
    key: "pinned",
    label: "本会话",
    iconSrc: avatarMap["钟离"],
    statusDotClass: "size-2 shrink-0 rounded-full bg-base-content/30 border border-base-100",
    statusTitle: "固定标签",
    closeable: false,
  },
  {
    key: "herta",
    label: "小黑塔",
    iconSrc: avatarMap["小黑塔"],
    statusDotClass: "size-2 shrink-0 rounded-full bg-success border border-base-100",
    statusTitle: "在线执行中",
    closeable: true,
  },
  {
    key: "alhaitham",
    label: "书记官",
    iconSrc: avatarMap["leader"],
    statusDotClass: "size-2 shrink-0 rounded-full bg-base-content/30 border border-base-100",
    statusTitle: "空闲就绪",
    closeable: true,
  },
  { key: "yae", label: "八重神子", iconSrc: avatarMap["莫娜"], closeable: true },
  { key: "nahida", label: "小吉祥草王", iconSrc: avatarMap["小吉祥草王"], closeable: true },
  { key: "sandrone", label: "桑多涅", iconSrc: avatarMap["桑多涅"], closeable: true },
  { key: "zhongli", label: "钟离", iconSrc: avatarMap["钟离"], busy: true, closeable: true },
  // 以下只用于压出溢出面板：宽 360 时溢出行 14 条，一屏能看全
  { key: "venti", label: "温迪", iconSrc: avatarMap["小吉祥草王"], closeable: true },
  { key: "raiden", label: "雷电将军", iconSrc: avatarMap["leader"], closeable: true },
  { key: "furina", label: "芙宁娜", iconSrc: avatarMap["莫娜"], closeable: true },
  { key: "hutao", label: "胡桃", iconSrc: avatarMap["桑多涅"], closeable: true },
  { key: "ganyu", label: "甘雨", iconSrc: avatarMap["小黑塔"], closeable: true },
  { key: "yelan", label: "夜兰", iconSrc: avatarMap["钟离"], closeable: true },
  { key: "xiao", label: "魈", iconSrc: avatarMap["leader"], closeable: true },
  { key: "klee", label: "可莉", iconSrc: avatarMap["莫娜"], closeable: true },
  { key: "keqing", label: "刻晴", iconSrc: avatarMap["小吉祥草王"], closeable: true },
];

const tabs = ref<PanelTabStripItem[]>([...initialTabs]);

const initialFileTabs: PanelTabStripItem[] = [
  { key: "readme", label: "README.md", icon: "file-text", closeable: true },
  { key: "tabstrip", label: "PanelTabStrip.vue", icon: "file-text", closeable: true },
  { key: "overflow", label: "use-panel-tab-overflow.ts", icon: "file-text", closeable: true },
  { key: "package", label: "package.json", icon: "file-text", closeable: true },
  { key: "cargo", label: "Cargo.toml", icon: "file-text", closeable: true },
  { key: "vite", label: "vite.config.ts", icon: "file-text", closeable: true },
];

const fileTabs = ref<PanelTabStripItem[]>([...initialFileTabs]);

// 15 名队员：面板高度上限 16rem，列表在内部滚；前两名在跑调度且带议题，排序会排到最前
const teamMembers: TeamMemberTileItem[] = [
  {
    conversationId: "demo-tm-1",
    title: "温迪",
    teamName: "温迪",
    agentId: "小吉祥草王",
    agentName: "温迪",
    runtimeState: "assistant_streaming",
    memberState: "busy",
    activeIssue: { number: 12, title: "整理回归测试清单", status: "in_progress" },
  },
  {
    conversationId: "demo-tm-2",
    title: "雷电将军",
    teamName: "雷电将军",
    agentId: "leader",
    agentName: "雷电将军",
    runtimeState: "organizing_context",
    memberState: "busy",
    activeIssue: { number: 18, title: "补齐标签栏溢出用例", status: "in_progress" },
  },
  { conversationId: "demo-tm-3", title: "钟离", teamName: "钟离", agentId: "钟离", agentName: "钟离", memberState: "error" },
  { conversationId: "demo-tm-4", title: "纳西妲", teamName: "纳西妲", agentId: "小吉祥草王", agentName: "纳西妲", memberState: "idle" },
  { conversationId: "demo-tm-5", title: "芙宁娜", teamName: "芙宁娜", agentId: "莫娜", agentName: "芙宁娜", memberState: "idle" },
  { conversationId: "demo-tm-6", title: "那维莱特", teamName: "那维莱特", agentId: "leader", agentName: "那维莱特", memberState: "idle" },
  { conversationId: "demo-tm-7", title: "胡桃", teamName: "胡桃", agentId: "桑多涅", agentName: "胡桃", memberState: "idle" },
  { conversationId: "demo-tm-8", title: "甘雨", teamName: "甘雨", agentId: "小黑塔", agentName: "甘雨", memberState: "idle" },
  { conversationId: "demo-tm-9", title: "夜兰", teamName: "夜兰", agentId: "钟离", agentName: "夜兰", memberState: "idle" },
  { conversationId: "demo-tm-10", title: "魈", teamName: "魈", agentId: "桑多涅", agentName: "魈", memberState: "idle" },
  { conversationId: "demo-tm-11", title: "可莉", teamName: "可莉", agentId: "莫娜", agentName: "可莉", memberState: "idle" },
  { conversationId: "demo-tm-12", title: "迪卢克", teamName: "迪卢克", agentId: "leader", agentName: "迪卢克", memberState: "idle" },
  { conversationId: "demo-tm-13", title: "刻晴", teamName: "刻晴", agentId: "小黑塔", agentName: "刻晴", memberState: "idle" },
  { conversationId: "demo-tm-14", title: "莫娜", teamName: "莫娜", agentId: "小吉祥草王", agentName: "莫娜", memberState: "idle" },
  { conversationId: "demo-tm-15", title: "妮露", teamName: "妮露", agentId: "钟离", agentName: "妮露", memberState: "idle" },
];

function resetTabs() {
  tabs.value = [...initialTabs];
  activeKey.value = "herta";
  fileTabs.value = [...initialFileTabs];
  fileActiveKey.value = "readme";
}

function onCloseTab(key: string) {
  tabs.value = tabs.value.filter((t) => t.key !== key);
  if (activeKey.value === key && tabs.value.length > 0) {
    activeKey.value = tabs.value[0].key;
  }
}

function onCloseFileTab(key: string) {
  fileTabs.value = fileTabs.value.filter((t) => t.key !== key);
  if (fileActiveKey.value === key && fileTabs.value.length > 0) {
    fileActiveKey.value = fileTabs.value[0].key;
  }
}
</script>
