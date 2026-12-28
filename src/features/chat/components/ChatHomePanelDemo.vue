<template>
  <div class="flex flex-col gap-2 p-2">
    <GalleryControls>
      <PaiSelect :model-value="demoWidth" :options="WIDTH_OPTIONS" size="xs" @update:model-value="onDemoWidthChange" />
      <label class="flex items-center gap-1 text-xs">
        <input v-model="withTeam" type="checkbox" class="checkbox checkbox-xs" />
        有名册
      </label>
      <PaiSelect :model-value="statePreset" :options="STATE_PRESET_OPTIONS" size="xs" @update:model-value="onStatePresetChange" />
      <span class="text-xs text-base-content/60">{{ members.length }} 名队员</span>
    </GalleryControls>
    <div
      class="relative flex h-[640px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-100"
      :style="{ width: `min(${demoWidth}px, 100%)` }"
    >
      <ChatHomePanel
        conversation-id="demo-conversation"
        workspace-root-path="E:/demo/workspace"
        side-chat-enabled
        :team-visible="withTeam"
        :team-members="members"
        :kanban-visible="true"
        :kanban-issues="visibleKanbanIssues"
        :open-files="demoOpenFiles"
        :automations="demoAutomations"
        @open-side-chat-panel="noop('openSideChatPanel')"
        @open-team-member="(id: string) => noop(`openTeamMember:${id}`)"
        @open-team-management="noop('openTeamManagement')"
        @open-workspace="() => noop('openWorkspace')"
      />
    </div>
    <p class="text-xs text-base-content/60">
      demo：首页磁贴区只喂「追问入口 + 队员状态表 + 自动化任务」，数据都是 mock，点击原地丢弃。
    </p>
    <p class="demo-measure text-xs text-base-content/50">{{ measureText }}</p>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import ChatHomePanel from "./ChatHomePanel.vue";
import PaiSelect from "../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../shared/components/PaiSelect.vue";
import type { KanbanIssue } from "../composables/use-kanban-board";
import type { TeamMemberTileItem } from "./team-member-tile";

/** 自动化磁贴的 mock：一个任务一张卡，卡面只放描述。 */
const demoAutomations = [
  { id: "scan-issues", description: "每 15 分钟扫一遍 issues，有新条目就投递到本会话" },
  { id: "watch-build", description: "盯着构建目录，产物更新后汇总一次差异" },
];

/**
 * 议题看板磁贴的 mock：分类数与「最长分类条数」都超过上限，用来验证磁贴高度封顶在 2 行、
 * 多出来的议题在卡内滚动，而不是把网格撑高。
 */
const demoKanbanIssues: KanbanIssue[] = [
  { number: 3, title: "发布流程要不要加一步回归检查", status: "in_review", assignee: "小吉祥草王", note: "三条回归都跑过了", updatedAt: "2026-11-01T11:20:00+08:00" },
  { number: 5, title: "看板磁贴尺寸定稿", status: "in_review", assignee: "莫娜", updatedAt: "2026-11-01T11:35:00+08:00", note: "" },
  { number: 11, title: "提问工具的回答要不要带时间戳", status: "in_review", assignee: "欧科塔维亚", updatedAt: "2026-11-01T11:46:00+08:00", note: "" },
  { number: 12, title: "队伍名册改角色后的文案", status: "in_review", assignee: "leader", updatedAt: "2026-11-01T11:47:00+08:00", note: "" },
  { number: 7, title: "队员 3 号的 worktree 有未解决冲突", status: "blocked", assignee: "桑多涅", note: "需要你定谁先合", updatedAt: "2026-11-01T10:05:00+08:00" },
  { number: 13, title: "摘要工具的回滚逻辑要重做", status: "blocked", assignee: "钟离", note: "等确认快照失败时回滚到哪一版", updatedAt: "2026-11-01T10:30:00+08:00" },
  { number: 8, title: "提问工具要不要支持多选", status: "discussing", assignee: "欧科塔维亚", updatedAt: "2026-11-01T11:40:00+08:00", note: "" },
  { number: 1, title: "模型继承链改成父会话优先", status: "in_progress", assignee: "小黑塔", updatedAt: "2026-11-01T11:10:00+08:00", note: "" },
  { number: 2, title: "专家模型改成被动跟随", status: "todo", assignee: "小黑塔", note: "" },
  { number: 6, title: "队伍名册改用角色标识", status: "done", assignee: "桑多涅", note: "已确认由界面通过" },
  { number: 14, title: "看板页要不要支持拖拽改状态", status: "done", assignee: "莫娜", updatedAt: "2026-11-01T12:10:00+08:00", note: "" },
];

/** 文件磁贴 mock：覆盖长驼峰文件名与多种扩展名，用来验证折行省略与图标回落。 */
const demoOpenFiles = [
  { path: "E:/demo/workspace/docs/team-leader-rule.md", label: "team-leader-rule.md" },
  { path: "E:/demo/workspace/src/views/ChatConversationSidebar.vue", label: "ChatConversationSidebar.vue" },
  { path: "E:/demo/workspace/src/views/HomeKanbanCard.vue", label: "HomeKanbanCard.vue" },
  { path: "E:/demo/workspace/src/views/HomeOpenFilesCard.vue", label: "HomeOpenFilesCard.vue" },
  { path: "E:/demo/workspace/src/views/ChatHomePanel.vue", label: "ChatHomePanel.vue" },
  { path: "E:/demo/workspace/src/locales/zh-CN.json", label: "zh-CN.json" },
  { path: "E:/demo/workspace/src-tauri/src/main.rs", label: "main.rs" },
  { path: "E:/demo/workspace/data/unknown.foo", label: "unknown.foo" },
];

const widthParam = Number(new URLSearchParams(window.location.search).get("w") || 0);
const demoWidth = ref(widthParam > 0 ? widthParam : 586);
const withTeam = ref(true);

/** `?k=progress` 只喂进展态议题（决策态一条没有），用来验证「另一侧空时切换按钮不可点」。 */
const kanbanPreset = new URLSearchParams(window.location.search).get("k") || "both";
const PROGRESS_STATUSES = ["in_progress", "done"];

const visibleKanbanIssues = computed(() =>
  kanbanPreset === "progress"
    ? demoKanbanIssues.filter((issue) => PROGRESS_STATUSES.includes(issue.status))
    : demoKanbanIssues,
);

/** 队员磁贴的实际高度与列数：用来核对「两行固定高度」是否算对，别靠猜 */
const measureText = ref("量测中…");

const baseMembers = [
  // 第一条专门验证标题降级：没有标题时应当落到人格名，而不是显示裸 id 或空行
  { conversationId: "m0", title: "", teamName: "郑工", agentId: "a0", agentName: "郑工" },
  { conversationId: "m1", title: "重构登录流程", teamName: "李工", agentId: "a1", agentName: "李工" },
  { conversationId: "m2", title: "补齐结算页用例", teamName: "王工", agentId: "a2", agentName: "王工" },
  { conversationId: "m3", title: "一个特别特别长的会话标题用来验证单行截断是否生效", teamName: "赵工", agentId: "a3", agentName: "赵工" },
  { conversationId: "m4", title: "远程队长名册", teamName: "钱工", agentId: "", agentName: "钱工" },
  { conversationId: "m5", title: "第五个人验证滚动", teamName: "孙工", agentId: "a5", agentName: "孙工" },
  { conversationId: "m6", title: "第六个人验证滚动", teamName: "周工", agentId: "a6", agentName: "周工" },
];

const countParam = Number(new URLSearchParams(window.location.search).get("n") || 0);

/**
 * 两种状态都备好，用来截「有队员在工作」与「全部空闲」：
 * 工作中那一档三种情形各放一个（忙碌且有议题、仅忙碌、仅有议题），
 * 空闲与出错的两条故意留在数据里——它们正是要被筛掉的那两类。
 */
const workingPreset: TeamMemberTileItem[] = [
  { ...baseMembers[0], memberState: "busy", activeIssue: { number: 3, title: "重构登录流程", status: "in_progress" } },
  { ...baseMembers[1], memberState: "busy", runtimeState: "streaming" },
  { ...baseMembers[2], memberState: "idle", activeIssue: { number: 8, title: "补齐结算页用例", status: "in_progress" } },
  { ...baseMembers[3], memberState: "idle" },
  { ...baseMembers[4], memberState: "error" },
];

const idlePreset: TeamMemberTileItem[] = (
  countParam > 0 ? baseMembers.slice(0, countParam) : baseMembers
).map((member) => ({ ...member, memberState: "idle" }));

const WIDTH_OPTIONS: PaiSelectOption[] = [
  { value: 586, label: "586（两列贴墙）" },
  { value: 420, label: "420" },
  { value: 320, label: "320（真机右栏默认宽度）" },
  { value: 300, label: "300" },
];

const STATE_PRESET_OPTIONS: PaiSelectOption[] = [
  { value: "working", label: "有队员在工作" },
  { value: "idle", label: "全部空闲" },
];

const statePreset = ref<"working" | "idle">("working");
const members = computed(() => (statePreset.value === "working" ? workingPreset : idlePreset));

function onDemoWidthChange(value: string | number) {
  demoWidth.value = Number(value);
}

function onStatePresetChange(value: string | number) {
  statePreset.value = value as "working" | "idle";
}

async function measure() {
  try {
    await nextTick();
    const flow = document.querySelector(".pai-home-flow") as HTMLElement | null;
    const tileCards = Array.from(document.querySelectorAll(".pai-home-card-tile")) as HTMLElement[];
    const overflowFiles: string[] = [];
    for (const card of tileCards) {
      const labelEl = card.querySelector("span.line-clamp-2") as HTMLElement | null;
      if (!labelEl) continue;
      if (labelEl.scrollWidth > labelEl.clientWidth + 1) {
        overflowFiles.push(labelEl.textContent?.trim() || "?");
      }
    }
    const workspaceRows = document.querySelector(".pai-workspace-rows") as HTMLElement | null;
    const wsOverflow = workspaceRows
      ? Math.max(0, Math.round(workspaceRows.scrollHeight - workspaceRows.clientHeight))
      : -1;

    const firstCard = flow?.firstElementChild as HTMLElement | null;
    const flowStyle = flow ? window.getComputedStyle(flow) : null;
    const flowCols = flowStyle ? flowStyle.gridTemplateColumns.split(" ").filter(Boolean).length : 0;
    const rowHeight = firstCard ? Math.round(firstCard.getBoundingClientRect().height * 10) / 10 : 0;

    const grid = document.querySelector(".team-member-tile-grid") as HTMLElement | null;
    const tile = grid?.firstElementChild as HTMLElement | null;
    const parts = [
      `墙 ${flowCols} 列`,
      `基准行高 ${rowHeight}px`,
      `文件溢出 ${overflowFiles.length} 个${overflowFiles.length ? `（${overflowFiles.join(", ")}）` : ""}`,
      wsOverflow >= 0 ? `环境行溢出 ${wsOverflow}px` : "环境卡未挂载",
    ];
    if (grid && tile) {
      const tileHeight = Math.round(tile.getBoundingClientRect().height * 10) / 10;
      const gridStyle = window.getComputedStyle(grid);
      const columns = gridStyle.gridTemplateColumns.split(" ").filter(Boolean).length;
      parts.push(`队员磁贴 ${tileHeight}px · ${columns} 列`);
    }
    measureText.value = parts.join(" · ");
  } catch (error) {
    measureText.value = `量测失败：${String(error)}`;
  }
}

onMounted(() => {
  void measure();
  // 磁贴墙有 220ms 入场动画（transform scale），动画期间 getBoundingClientRect 会偏小，
  // 量测必须等动画结束，否则会把 56px 量成 53.3px。
  window.setTimeout(() => void measure(), 900);
});

watch(demoWidth, () => {
  window.setTimeout(() => void measure(), 500);
});

function noop(label: string) {
  console.log("[demo]", label);
}
</script>
