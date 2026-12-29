<template>
  <div class="flex flex-col gap-3">
    <GalleryControls>
      <label class="flex items-center gap-2 text-xs text-base-content/70">
        磁贴墙宽度
        <PaiSelect :model-value="demoWidth" :options="WIDTH_OPTIONS" size="xs" @update:model-value="onDemoWidthChange" />
      </label>
      <label class="flex items-center gap-2 text-xs text-base-content/70">
        数据档位
        <PaiSelect :model-value="demoPreset" :options="PRESET_OPTIONS" size="xs" @update:model-value="onDemoPresetChange" />
      </label>
    </GalleryControls>

    <!-- 直接复用首页的磁贴墙与队员状态表组件：跨列、行高、滚动高度都来自真实实现，
         手抄一份样式只会在改参数时两边不一致 -->
    <div class="rounded-box border border-base-300 bg-base-100 p-3" :style="{ width: `min(${demoWidth}px, 100%)` }">
      <HomeTileFlow>
        <div class="demo-home-card">讨论入口（占位）</div>
        <HomeTeamMemberBlock :members="members" :avatar-url-map="avatarUrlMap" />
      </HomeTileFlow>
    </div>

    <div class="demo-panel-box" :style="{ width: `min(${demoWidth}px, 100%)` }">
      <div class="pb-2 text-xs text-base-content/60">选择面板：在役与已结束分组</div>
      <div class="px-3 pb-3">
        <TeamMemberTileGrid
          :members="selectionMembers"
          :avatar-url-map="avatarUrlMap"
          collapse-finished
          @select-member="noop"
        />
      </div>
    </div>

    <div class="demo-notes rounded-box border border-base-300 bg-base-200/40 p-3 text-xs leading-relaxed text-base-content/60">
      <div>数据是 mock，交互一律不写库。当前档位：{{ presetLabel }}。</div>
      <div>「讨论入口（占位）」是磁贴墙里相邻的另一块，用来看跨列块和它的对齐关系，不是本次组件。</div>
      <div>这里渲染的就是首页那两个组件：磁贴墙用 HomeTileFlow，队员状态表用 HomeTeamMemberBlock，不另写样式。</div>
      <div>头像三级兜底：有缓存头像用图 → 无人格头像用名字首字 → 连名字都没有才退回图标。</div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import type { TeamMemberTileItem } from "./team-member-tile";
import HomeTileFlow from "./chat-home/HomeTileFlow.vue";
import HomeTeamMemberBlock from "./chat-home/HomeTeamMemberBlock.vue";
import TeamMemberTileGrid from "./TeamMemberTileGrid.vue";
import GalleryControls from "../../dev-gallery/GalleryControls.vue";
import PaiSelect from "../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../shared/components/PaiSelect.vue";

const WIDTH_OPTIONS: PaiSelectOption[] = [
  { value: 586, label: "586（首页右栏默认，磁贴墙出 3 列）" },
  { value: 440, label: "440（磁贴墙出 2 列，跨列块吃满整行）" },
  { value: 320, label: "320（单列极限，块占满整行）" },
];
const PRESET_OPTIONS: PaiSelectOption[] = [
  { value: "full", label: "完整状态（六态 + 三种头像兜底）" },
  { value: "remote", label: "远程路径（无 agentId、无状态）" },
  { value: "with-issue", label: "有在办议题（写「负责 #编号 标题」）" },
  { value: "no-issue", label: "没有议题（徽章显忙碌 / 空闲 / 出错）" },
];

const demoWidth = ref(586);
const demoPreset = ref<"full" | "remote" | "with-issue" | "no-issue">("full");

function onDemoWidthChange(value: string | number) {
  demoWidth.value = Number(value);
}

function onDemoPresetChange(value: string | number) {
  demoPreset.value = value as "full" | "remote" | "with-issue" | "no-issue";
}

const PRESET_LABEL: Record<string, string> = {
  full: "完整状态",
  remote: "远程路径",
  "with-issue": "有在办议题",
  "no-issue": "没有议题",
};
const presetLabel = computed(() => PRESET_LABEL[demoPreset.value] || demoPreset.value);

// 截图脚本改不走 Runtime.evaluate（上次带 js 的任务卡死），档位从 URL 读，一个档位一条 URL。
const demoParams = new URLSearchParams(window.location.search);
const initialWidth = Number(demoParams.get("w"));
if (Number.isFinite(initialWidth) && initialWidth > 0) {
  demoWidth.value = initialWidth;
}
if (demoParams.get("preset") === "remote") {
  demoPreset.value = "remote";
}
if (demoParams.get("preset") === "with-issue" || demoParams.get("preset") === "no-issue") {
  demoPreset.value = demoParams.get("preset") as "with-issue" | "no-issue";
}

/** 纯色 SVG 头像，避免 demo 依赖外网图片导致截图时首帧空白 */
function mockAvatar(color: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="${color}"/></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

const avatarUrlMap: Record<string, string> = {
  keqing: mockAvatar("#6d5bd0"),
  hutao: mockAvatar("#b45309"),
  ganyu: mockAvatar("#0f766e"),
};

const fullMembers: TeamMemberTileItem[] = [
  // 第一条带运行态与悬停详情：行尾挂转圈，悬停弹出「模型 + 议题 + 待办」情报卡
  {
    conversationId: "c1",
    title: "刻晴的会话",
    teamName: "刻晴",
    agentId: "keqing",
    agentName: "刻晴",
    runtimeState: "assistant_streaming",
    memberState: "busy",
    modelName: "deepseek-flash",
    activeIssue: { number: 5, title: "修复舌战手牌文字错位", status: "in_progress" },
    currentTodos: [
      { content: "定位左侧文字偏移 (-10,-10) 真实根因", status: "in_progress" },
      { content: "确认点击命中链与熟悉按钮实际矩形", status: "pending" },
      { content: "定 hook 方案并查可用洞穴", status: "pending" },
      { content: "编写编译舌战界面缩放 CEA/SCP", status: "pending" },
      { content: "派 reviewer 审查并整理调试要点汇报", status: "pending" },
    ],
  },
  { conversationId: "c2", title: "胡桃的会话", teamName: "胡桃", agentId: "hutao", agentName: "胡桃" },
  { conversationId: "c3", title: "甘雨的会话", teamName: "甘雨", agentId: "ganyu", agentName: "甘雨" },
  // 无头像但有 agentId：验证首字兜底（中文取首字）
  { conversationId: "c4", title: "钟离的会话", teamName: "钟离", agentId: "zhongli", agentName: "钟离" },
  // 无 agentId：验证首字兜底（走 teamName）
  { conversationId: "c5", title: "温迪的会话", teamName: "温迪" },
  { conversationId: "c6", title: "可莉的会话", teamName: "可莉", agentId: "klee", agentName: "可莉" },
  // 有 agentId 但头像未缓存：验证首字兜底而不是空圆
  { conversationId: "c7", title: "阿贝多的会话", teamName: "阿贝多", agentId: "albedo", agentName: "阿贝多" },
  // 超长名字：验证单行截断不会撑破行
  { conversationId: "c8", title: "一斗的会话", teamName: "荒泷一斗和他的帮派全名", agentId: "itto", agentName: "荒泷一斗" },
];

const remoteMembers: TeamMemberTileItem[] = [
  { conversationId: "r1", title: "纳西妲", teamName: "纳西妲" },
  { conversationId: "r2", title: "雷电将军", teamName: "雷电将军" },
  { conversationId: "r3", title: "八重神子", teamName: "八重神子" },
  { conversationId: "r4", title: "Remote Contact Long Name Here", teamName: "Remote Contact Long Name Here" },
];

/**
 * 有在办议题：徽章显示议题状态，名字后面跟议题标题。
 * 第二条故意不带议题，用来对照「同一个墙里两种口径并存」——
 * 带议题的看议题，不带议题的退回自己的运行时状态。
 * 只放两条：队员块内部一次只看得到两行，多了会被滚动裁掉，截图里反而像丢人。
 */
const withIssueMembers: TeamMemberTileItem[] = [
  {
    conversationId: "i1",
    title: "刻晴的会话",
    teamName: "刻晴",
    agentId: "keqing",
    agentName: "刻晴",
    memberState: "busy",
    runtimeState: "assistant_streaming",
    modelName: "claude-opus-4.6",
    activeIssue: { number: 3, title: "磁贴徽章口径重做", status: "in_progress" },
    currentTodos: [
      { content: "复现长列表卡顿", status: "completed" },
      { content: "定位虚拟列表重复渲染来源", status: "completed" },
      { content: "收敛 memo 边界", status: "in_progress" },
      { content: "补类型检查与回归", status: "pending" },
    ],
  },
  {
    conversationId: "i2",
    title: "钟离的会话",
    teamName: "钟离",
    agentId: "zhongli",
    agentName: "钟离",
    memberState: "idle",
  },
];

/** 没有议题：徽章退回运行时三态，忙碌与出错各一条（空闲那条在有议题档位里） */
const noIssueMembers: TeamMemberTileItem[] = [
  { conversationId: "n1", title: "刻晴的会话", teamName: "刻晴", agentId: "keqing", agentName: "刻晴", memberState: "busy" },
  { conversationId: "n2", title: "钟离的会话", teamName: "钟离", agentId: "zhongli", agentName: "钟离", memberState: "error" },
];

const selectionMembers: TeamMemberTileItem[] = [
  {
    conversationId: "s1",
    title: "刻晴的会话",
    teamName: "刻晴-1",
    agentId: "keqing",
    agentName: "刻晴",
    activeIssue: { number: 3, title: "修复登录超时", status: "in_progress" },
  },
  {
    conversationId: "s2",
    title: "甘雨的会话",
    teamName: "甘雨-2",
    agentId: "ganyu",
    agentName: "甘雨",
    memberState: "busy",
  },
  { conversationId: "s3", title: "胡桃的会话", teamName: "胡桃-3", agentId: "hutao", agentName: "胡桃", memberState: "idle" },
  { conversationId: "s4", title: "钟离的会话", teamName: "钟离-4", agentId: "zhongli", agentName: "钟离", memberState: "idle" },
  { conversationId: "s5", title: "温迪的会话", teamName: "温迪-5", memberState: "idle" },
];

const noop = () => {};

const members = computed(() => {
  if (demoPreset.value === "remote") return remoteMembers;
  if (demoPreset.value === "with-issue") return withIssueMembers;
  if (demoPreset.value === "no-issue") return noIssueMembers;
  return fullMembers;
});
</script>

<style scoped>
.demo-panel-box {
  min-width: 0;
  border: 1px solid var(--color-base-300, #d1d5db);
  border-radius: var(--radius-box, 1rem);
  background: var(--color-base-100, #fff);
  padding-top: 0.75rem;
}

/* 占位块只提供参照，样式故意做轻，别让人误认成产品界面 */
.demo-home-card {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 6.5rem;
  border: 1px dashed var(--color-base-content, #888);
  border-radius: 1rem;
  opacity: 0.35;
  font-size: 0.75rem;
  text-align: center;
  padding: 0.5rem;
}
</style>
