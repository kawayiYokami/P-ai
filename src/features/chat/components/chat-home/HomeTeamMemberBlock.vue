<template>
  <!-- 卡面、标题行、角标全部由 CardShell 提供：这一块不再自己画一份卡片样式，
       否则卡面每加一个属性（比如网格态的渐变）就得在两处各写一遍，漏一处就不同色。 -->
  <CardShell
    v-if="orderedMembers.length === 0"
    layout="tile"
    tone="info"
    icon="users"
    :label="t('chat.teamMember.blockTitle')"
    :col-span="1"
    :row-span="1"
    interactive
    @select="emit('openTeamManagement')"
  />
  <CardShell
    v-else
    class="pai-home-team-block"
    :label="t('chat.teamMember.blockTitle')"
    icon="users"
    tone="info"
    :col-span="colSpan"
    :row-span="rowSpan"
  >
    <template #trailing>
      <button
        type="button"
        class="btn btn-ghost btn-xs h-6 shrink-0 gap-1 px-1.5 text-xs text-base-content/50 transition-colors hover:bg-base-content/10 hover:text-base-content"
        @click="emit('openTeamManagement')"
      >
        <span>{{ t("chat.teamMember.more") }}</span>
        <AppIcon name="arrow-up-right" class="size-3" aria-hidden="true" />
      </button>
    </template>

    <OverlayScrollArea v-if="orderedMembers.length" class="flex-1 min-h-0 w-full" scroller-class="pai-home-team-scroller pai-fade-bottom">
      <TeamMemberTileGrid
        :members="orderedMembers"
        :avatar-url-map="avatarUrlMap"
        @select-member="emit('selectMember', $event)"
      />
    </OverlayScrollArea>
    <div v-else class="flex flex-1 items-center justify-center px-2 text-center text-xs text-base-content/50">
      {{ t("chat.teamMember.empty") }}
    </div>
  </CardShell>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import CardShell from "./CardShell.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import TeamMemberTileGrid from "../TeamMemberTileGrid.vue";
import { isTeamMemberFinished, teamMemberWorkRank, type TeamMemberTileItem } from "../team-member-tile";

/**
 * 首页「队员状态表」整块：标题行 + 全体队员 + 内部滚动。
 *
 * 只列在役队员：已结束（没有在办议题且不在工作）的不上这块表，
 * 判定复用 isTeamMemberFinished，和「已结束」分组、数字框计数同一口径。
 * 排序仍走 teamMemberWorkRank，调度中（0 忙碌且有议题、1 仅忙碌）自然排在最前，出错排在后。
 *
 * 占几行几列由宿主 ChatHomePanel 算好通过 colSpan / rowSpan 下发，
 * 这一块不按人数自己涨高；超出可用高度后在内部平滑滚动，
 * 底部由全局 `.pai-fade-bottom` 渐隐，不在组件里另写渐变。
 *
 * 排序：按 teamMemberWorkRank 分级，同状态内保持稳定招募顺序。
 */
const props = withDefaults(defineProps<{
  members?: TeamMemberTileItem[];
  avatarUrlMap?: Record<string, string>;
  /** 占几列：宿主算好下发 */
  colSpan?: number;
  /** 占几行：宿主算好下发 */
  rowSpan?: number;
}>(), {
  members: () => [],
  avatarUrlMap: () => ({}),
  colSpan: 2,
  rowSpan: 1,
});

const orderedMembers = computed(() => {
  const indexed = props.members
    .filter((member) => !isTeamMemberFinished(member))
    .map((member, index) => ({ member, index }));
  indexed.sort((a, b) =>
    teamMemberWorkRank(a.member) - teamMemberWorkRank(b.member)
    || a.index - b.index,
  );
  return indexed.map((entry) => entry.member);
});

const emit = defineEmits<{
  (e: "selectMember", conversationId: string): void;
  /** 右上角「更多」：打开队员页，由上层接到队伍管理入口。 */
  (e: "openTeamManagement"): void;
}>();

const { t } = useI18n();
</script>

<style scoped>
.pai-home-team-block {
  /* 行高用 rem，不写死 32px：头像 h-5 与标题行图标盒都是 rem，
     行高若固定成 px，切到另一档字号时头像缩了、行没缩，上下留白就跟着变。
     两个值在这里定义，磁贴组件只读不写，避免宿主与组件各改一半。
     卡面本身由 CardShell 画，这里只留这一块自己的度量。 */
  --pai-team-member-row: 2rem;
  --pai-team-member-gap: 0.25rem;
}

/* 滚动区自适应吃满卡片剩余高度；超出的队员在里面滚。
   这里不写内边距：行右端要与标题行「更多」右端对齐，一加 padding 就错开。 */
:deep(.pai-home-team-scroller) {
  height: 100%;
}
</style>
