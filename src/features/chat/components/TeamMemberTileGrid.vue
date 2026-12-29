<template>
  <!--
    首页磁贴墙里的一块：每行一个队员，像联系人列表那样一行一个。
    跨列写在这里没有意义——块本身是磁贴墙的格子，跨格由墙那侧决定。
  -->
  <div class="team-member-tile-block">
    <MemberGroupShell
      v-for="group in memberGroups"
      :key="group.key"
      :group="group"
      :collapsed="finishedCollapsed"
      :finished-title="t('chat.teamMember.finished')"
      @update:collapsed="finishedCollapsed = $event"
    >
      <div class="team-member-tile-grid">
        <HoverTip
          v-for="member in group.members"
          :key="memberId(member)"
          class="w-full min-w-0"
        >
        <template #content>
          <PaiIntelCard
            :title="memberLabel(member)"
            :state="memberState(member)"
            :state-label="memberStateLabel(member)"
            :facts="memberIntelFacts(member)"
            :issue="memberIntelIssue(member)"
            :todos="memberTodos(member)"
          />
        </template>
        <div
          data-team-member-row
          class="flex h-full w-full min-w-0 cursor-pointer items-center gap-2 overflow-hidden rounded-field py-1.5 transition-colors hover:bg-base-300/85 focus-visible:bg-base-300/85 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary/50 active:scale-[0.99]"
          role="button"
          tabindex="0"
          @click="selectMember(member)"
          @keydown.enter.prevent="selectMember(member)"
          @keydown.space.prevent="selectMember(member)"
        >
        <!--
          头像三级兜底：有缓存头像用图，无人格头像时用名字首字，两者都没有才退回图标。
          首字规则与招募区 agentInitials 一致（英文取前两位大写、中文取首字）。
          这里不做「按人格名反查头像」——那需要 chatPersonaNameMap，属于传数据一侧的职责。
        -->
        <!--
          头像槽固定 1.5rem 宽并居中：这个宽度与 CardShell 标题行图标盒（.pai-home-card-icon）
          同宽，两者左边缘都等于卡内 padding，视觉中心也就落在同一条竖线上。
          槽不加水平 padding，整行的左边界就是卡内 padding，
          与标题行图标、「更多」按钮右端同一条边。
        -->
        <div class="flex w-6 shrink-0 items-center justify-center">
          <div class="h-5 w-5 rounded-full">
            <img
              v-if="avatarUrl(member)"
              :src="avatarUrl(member)"
              :alt="memberLabel(member)"
              class="h-5 w-5 rounded-full object-cover"
            />
            <div
              v-else-if="memberInitials(member)"
              class="flex h-5 w-5 items-center justify-center rounded-full bg-primary/80 text-xs font-semibold text-primary-content"
            >
              {{ memberInitials(member) }}
            </div>
            <div
              v-else
              class="flex h-5 w-5 items-center justify-center rounded-full bg-base-200 text-base-content/50"
            >
              <AppIcon name="user-round" class="h-3 w-3" aria-hidden="true" />
            </div>
          </div>
        </div>

        <!--
          队员名：优先取名册显示名（teamName，外部智能体带 `#N`），人格名兜底，不读会话标题。
          标题现在归自动标题生成（和主会话一样是内容标题），拿它当名字会让队员名随话题变。
        -->
        <div class="max-w-[40%] shrink-0 truncate text-sm text-base-content/85">
          {{ memberLabel(member) }}
        </div>
        <!--
          有在办议题时写一整句「负责 #3 标题」：说的是他手上这件事。
          一人最多一条在办，所以永远只有一条，不需要轮播或「+N」。
          吃满剩余宽度并单行截断，窄屏下先截这句，不撑破磁贴。
        -->
        <div
          v-if="workingOnLabel(member)"
          class="min-w-0 flex-1 truncate text-xs text-base-content/50"
          :title="workingOnLabel(member)"
        >
          {{ workingOnLabel(member) }}
        </div>
        <!-- 没有在办议题时不硬凑一句话，让空位把右侧状态顶到边上 -->
        <div v-else class="min-w-0 flex-1"></div>
        <!--
          运行时三态只在没有在办议题时出现：有议题时这格让给那句「负责」，
          议题状态也不再单独占一只徽章。忙碌 / 空闲 / 出错说的是他此刻在不在跑，
          与议题是两件事，不合并成一个字段。
          已结束组里全是未在工作的队员，不再重复挂「空闲」。
        -->
        <span
          v-if="!activeIssue(member) && !(group.key === 'finished' && memberState(member) === 'idle')"
          class="badge badge-xs shrink-0"
          :class="memberStateChip(member)"
        >
          {{ memberStateLabel(member) }}
        </span>
        <!-- 议题编号放行尾：紧挨在转圈之前 -->
        <span
          v-if="activeIssue(member)"
          class="shrink-0 text-xs tabular-nums text-base-content/50"
        >{{ activeIssueNumber(member) }}</span>
        <!-- 最右边永远是转圈：调度进行中就把这圈转起来，不被别的元素挤占 -->
        <AppLoading
          v-if="memberBusy(member)"
          size="xs"
          class="shrink-0 text-base-content/60"
          :label="t('chat.teamMember.busy')"
        />
        </div>
        </HoverTip>
      </div>
    </MemberGroupShell>
  </div>
</template>

<script setup lang="ts">
import { computed, defineComponent, h, ref, type PropType } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import AppLoading from "../../shared/components/AppLoading.vue";
import HoverTip from "../../shared/components/HoverTip.vue";
import PaiIntelCard from "../../shared/components/PaiIntelCard.vue";
import CollapsibleGroup from "./CollapsibleGroup.vue";
import { isTeamMemberFinished } from "./team-member-tile";
import { conversationRuntimeBusy } from "../utils/conversation-item-display";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";
import type { ChatTodoItem } from "../../../types/app";
import type { TeamMemberActiveIssue, TeamMemberTileItem } from "./team-member-tile";

const props = withDefaults(defineProps<{
  members?: TeamMemberTileItem[];
  avatarUrlMap?: Record<string, string>;
  /** 选择面板里把无议题且不在工作的队员收进「已结束」折叠组；默认不分组 */
  collapseFinished?: boolean;
}>(), {
  members: () => [],
  avatarUrlMap: () => ({}),
  collapseFinished: false,
});

const { t, locale } = useI18n();

type MemberGroup = {
  key: "all" | "active" | "finished";
  members: TeamMemberTileItem[];
  collapsible: boolean;
};

const finishedCollapsed = ref(true);

const memberGroups = computed<MemberGroup[]>(() => {
  if (!props.collapseFinished) {
    return props.members.length
      ? [{ key: "all", members: props.members, collapsible: false }]
      : [];
  }
  const active = props.members.filter((member) => !memberFinished(member));
  const finished = props.members.filter(memberFinished);
  const groups: MemberGroup[] = [];
  if (active.length) groups.push({ key: "active", members: active, collapsible: false });
  if (finished.length) groups.push({ key: "finished", members: finished, collapsible: true });
  return groups;
});

const MemberGroupShell = defineComponent({
  name: "MemberGroupShell",
  props: {
    group: { type: Object as PropType<MemberGroup>, required: true },
    collapsed: { type: Boolean, default: true },
    finishedTitle: { type: String, default: "" },
  },
  emits: ["update:collapsed"],
  setup(props, { slots, emit }) {
    return () => {
      const children = slots.default?.();
      const attrs = { "data-team-member-group": props.group.key };
      if (!props.group.collapsible) {
        return h("div", { ...attrs, class: "contents" }, children);
      }
      return h(
        CollapsibleGroup,
        {
          ...attrs,
          title: props.finishedTitle,
          count: props.group.members.length,
          modelValue: props.collapsed,
          "onUpdate:modelValue": (value: boolean) => emit("update:collapsed", value),
        },
        { default: () => children },
      );
    };
  },
});

/**
 * 点一格就打开这名队员的会话。
 * 交互留在组件里、只抛事件，打开哪个面板、激活哪个会话由传数据一侧决定。
 */
const emit = defineEmits<{
  (e: "selectMember", conversationId: string): void;
}>();

function selectMember(member: TeamMemberTileItem) {
  const id = memberId(member);
  if (!id) return;
  emit("selectMember", id);
}

function memberId(member: TeamMemberTileItem): string {
  return String(member.conversationId || "").trim();
}

/**
 * 磁贴上的队员名：优先用队长名册下发的名字（teamName），同一智能体招多人时
 * 这里带编号（`莫娜 #2`）；没有时退回会话绑定的人格名，再退回会话标题链兜底。
 * 名字只有名册一处来源，前端不另存。
 */
function memberLabel(member: TeamMemberTileItem): string {
  const rosterName = String(member.teamName || "").trim();
  if (rosterName) return rosterName;
  const personaName = String(member.agentName || "").trim();
  if (personaName) return personaName;
  return resolveConversationDisplayTitle(
    {
      conversationId: member.conversationId,
      title: member.title,
      summaryTitle: member.summaryTitle,
      updatedAt: member.updatedAt,
      lastMessageAt: member.lastMessageAt,
      teamName: member.teamName,
      agentName: member.agentName,
    },
    { locale: locale.value, untitledLabel: t("chat.untitledConversation"), draftLabel: t("chat.draftRecipientDefaultTitle") },
  );
}

function avatarUrl(member: TeamMemberTileItem): string {
  const agentId = String(member.agentId || "").trim();
  if (!agentId) return "";
  return String(props.avatarUrlMap?.[agentId] || "").trim();
}

/**
 * 头像首字兜底取人名，不取会话标题：
 * 头像代表的是这个人，标题代表的是这件事，用「重」当「李工」的头像会读不出来。
 */
function memberPersonName(member: TeamMemberTileItem): string {
  return String(member.agentName || member.teamName || "").trim();
}

function memberInitials(member: TeamMemberTileItem): string {
  const name = memberPersonName(member);
  if (!name) return "";
  const firstTwo = name.slice(0, 2);
  if (/^[A-Za-z]{2}/.test(firstTwo)) {
    return firstTwo.toUpperCase();
  }
  return name.charAt(0).toUpperCase();
}

/** 这条会话是否正在跑：与列表的忙碌判断同一份口径 */
function memberBusy(member: TeamMemberTileItem): boolean {
  return conversationRuntimeBusy(member.runtimeState as Parameters<typeof conversationRuntimeBusy>[0]);
}

/** 在役/已结束判定共用同一口径，标签栏与选择面板不会各自维护一份 */
function memberFinished(member: TeamMemberTileItem): boolean {
  return isTeamMemberFinished(member);
}

/** 运行时三态取色：忙 = 正在跑，空闲 = 中性，出错 = 错误色 */
const MEMBER_STATE_CHIP: Record<string, string> = {
  busy: "badge-primary",
  idle: "bg-base-content/15 text-base-content",
  error: "badge-error",
};

/** 他手上在办的那条议题；没有就是 null，磁贴退回运行时状态 */
function activeIssue(member: TeamMemberTileItem): TeamMemberActiveIssue | null {
  const issue = member.activeIssue;
  if (!issue || !String(issue.status || "").trim()) return null;
  return issue;
}

/** 议题编号那一截：`#3` */
function activeIssueNumber(member: TeamMemberTileItem): string {
  const issue = activeIssue(member);
  return issue ? `#${issue.number}` : "";
}

/**
 * 有在办议题时那一行文字：只写标题（「修复登录超时」）。
 * 议题编号另起一截放在行尾（转圈之前），不再跟在文字前面。
 */
function workingOnLabel(member: TeamMemberTileItem): string {
  const issue = activeIssue(member);
  if (!issue) return "";
  return String(issue.title || "").trim();
}

/**
 * 运行时三态。后端只给 busy / idle / error 三个值，
 * 拿不到（非队员会话或字段尚未下发）时按空闲处理，不停在一只空徽章上。
 */
function memberState(member: TeamMemberTileItem): "busy" | "idle" | "error" {
  const raw = String(member.memberState || "").trim();
  return raw === "busy" || raw === "error" ? raw : "idle";
}

function memberStateChip(member: TeamMemberTileItem): string {
  return MEMBER_STATE_CHIP[memberState(member)];
}

function memberStateLabel(member: TeamMemberTileItem): string {
  return t(`chat.teamMember.state.${memberState(member)}`);
}

/** 模型只展示最后一段模型名；后端没下发就整行省略 */
function shortModelName(member: TeamMemberTileItem): string {
  const raw = String(member.modelName || "").trim();
  if (!raw) return "";
  const tail = raw.split("/").pop()?.trim() || raw;
  return tail;
}

/** 悬停卡：模型一行（后端没下发就省略） */
function memberIntelFacts(member: TeamMemberTileItem): { label: string; value: string; mono: boolean }[] {
  const model = shortModelName(member);
  return model ? [{ label: t("chat.teamMember.model"), value: model, mono: true }] : [];
}

/** 悬停卡：在办议题一行（编号 + 标题），没有议题就不占行 */
function memberIntelIssue(member: TeamMemberTileItem): { number: string; title: string } | null {
  const issue = activeIssue(member);
  if (!issue) return null;
  return { number: activeIssueNumber(member), title: workingOnLabel(member) };
}

/** 悬停卡：该会话自己的待办，空正文的条目不占行 */
function memberTodos(member: TeamMemberTileItem): ChatTodoItem[] {
  const todos = Array.isArray(member.currentTodos) ? member.currentTodos : [];
  return todos.filter((item) => String(item.content || "").trim().length > 0);
}
</script>

<style scoped>
/* 块自身不做跨格：占几格由磁贴墙那侧决定，这里只管内部排布 */
.team-member-tile-block {
  display: flex;
  flex-direction: column;
  gap: var(--pai-team-member-gap, 0.5rem);
  min-width: 0;
}

/*
  每行一个队员：联系人列表那种简洁行，不再给每行套卡片壳
  （卡片里套卡片是列表分组最差的做法，分组靠行距与 hover 底色就够）。
  行高与间距取磁贴墙给的变量，行高固定后内容多的行也不会把整行撑高，
  滚动区算出来的高度才作数。
*/
.team-member-tile-grid {
  display: grid;
  gap: var(--pai-team-member-gap, 0.5rem);
  grid-template-columns: minmax(0, 1fr);
  grid-auto-rows: var(--pai-team-member-row, 2rem);
}

/*
 * 选择面板的「已结束」折叠头与队员行左缘对齐：
 * 行首是 24px 头像位 + 8px 间距，折叠头把 16px 箭头撑到同一 24px 槽位。
 */
:deep([data-team-member-group="finished"] > [role="button"]) {
  margin-left: 0;
  margin-right: 0;
  padding-left: 0;
  padding-right: 0;
}

:deep([data-team-member-group="finished"] > [role="button"] > svg) {
  width: 1.5rem;
}
</style>
