<template>
  <div
    class="ecall-issue-shell flex shrink-0 flex-col transition-colors"
    :class="[
      densityClass,
      issue.status === 'in_review' ? 'ecall-issue-shell--review' : '',
      issue.status === 'blocked' ? 'ecall-issue-shell--blocked' : '',
      highlighted ? 'ecall-issue-shell--highlighted' : '',
      canTapCard ? 'cursor-pointer' : '',
    ]"
    :data-issue-number="issue.number"
    role="article"
    :tabindex="canTapCard ? 0 : undefined"
    @click="handleCardTap"
    @keydown.enter.prevent="handleCardTap"
  >
    <!-- 顶行：自身编号 + 右上角关联父议题跳转胶囊 -->
    <div class="flex min-h-5 items-center justify-between gap-1.5 text-caption">
      <span class="font-mono text-xs font-medium tabular-nums text-base-content/50">
        #{{ issue.number }}
      </span>
      <button
        v-if="issue.parentNumber"
        type="button"
        class="badge badge-ghost badge-xs h-5 min-h-5 shrink-0 cursor-pointer gap-0.5 border-0 px-1.5 font-mono text-base-content/60 hover:bg-primary/15 hover:text-primary"
        :title="`#${issue.parentNumber}`"
        @click.stop="emit('jumpToIssue', issue.parentNumber)"
      >
        <span>↳</span>
        <span>#{{ issue.parentNumber }}</span>
      </button>
    </div>

    <!-- 中行：标题（最多 2 行）。提示走 teleport 浮层：
         卡片在列内的滚动容器里，daisyUI tooltip 的伪元素会被 overflow 裁掉 -->
    <div
      class="block w-full"
      @mouseenter="handleTooltipEnter"
      @mouseleave="tooltipVisible = false"
    >
      <div class="line-clamp-2 text-xs font-medium leading-snug text-base-content/90">
        {{ issue.title }}
      </div>
    </div>

    <teleport to="body">
      <div
        v-if="tooltipVisible"
        class="pointer-events-none fixed z-[60] max-w-[16rem] rounded-box bg-neutral px-2 py-1 text-xs leading-snug text-neutral-content shadow-lg"
        :style="tooltipStyle"
      >
        <div class="font-medium">{{ issue.title }}</div>
        <div v-if="issue.note" class="mt-0.5 opacity-80">{{ issue.note }}</div>
      </div>
    </teleport>

    <!-- 备注是写给人格/工具看的信息（例如「用户在看板上确认通过」），不进界面 -->

    <!-- 底行：执行人 + 计划图标 / 审核通过按钮 -->
    <div class="flex min-h-5 items-center justify-between gap-1.5 pt-0.5 text-caption">
      <div class="flex min-w-0 items-center gap-1.5">
        <!-- 引用入口固定在卡片左下角，两种形态一致：点击把编号挂进输入框 -->
        <button
          type="button"
          class="flex size-4 shrink-0 cursor-pointer items-center justify-center rounded-full text-base-content/40 transition-colors hover:bg-base-300/60 hover:text-primary"
          :title="t('chat.kanban.referenceHint')"
          @click.stop="handleReference"
        >
          <AppIcon name="arrow-down-left" class="size-3" aria-hidden="true" />
        </button>
        <div class="avatar size-4 shrink-0">
          <div
            class="flex size-4 items-center justify-center overflow-hidden rounded-full font-bold text-micro text-white"
            :style="avatarContainerStyle"
          >
            <img
              v-if="avatarUrl"
              :src="avatarUrl"
              :alt="assigneeName"
              class="size-full object-cover"
            />
            <span v-else>{{ initialChar }}</span>
          </div>
        </div>
        <span
          class="max-w-[100px] truncate text-caption text-base-content/75"
          :title="assigneeName"
        >
          {{ assigneeName }}
        </span>
      </div>

      <!-- 右下角：计划图标按钮 + 待审通过按钮 -->
      <div class="flex shrink-0 items-center gap-1">
        <button
          v-if="showPlanLink && issue.planPath"
          type="button"
          class="btn btn-ghost btn-xs btn-square h-5 min-h-5 w-5 text-base-content/50 hover:text-primary"
          :title="issue.planPath"
          @click.stop="emit('openPlan', issue.planPath)"
        >
          <AppIcon name="quill-write-02" class="size-3" aria-hidden="true" />
        </button>
        <button
          v-if="issue.status === 'in_review'"
          type="button"
          class="btn btn-warning btn-xs h-5 min-h-5 gap-1 px-1.5 text-caption font-medium"
          :disabled="approvingNumber === issue.number"
          :title="t('chat.kanban.approveHint')"
          @click.stop="emit('approve', issue.number)"
        >
          <AppIcon name="check" class="size-3" aria-hidden="true" />
          <span>{{ t("chat.kanban.approve") }}</span>
        </button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import {
  getAvatarColorByName,
  type KanbanIssue,
} from "./kanban-types";

/**
 * 议题卡：全屏看板与首页磁贴共用同一份实现。
 *
 * 形态差异只走 prop —— `density` 管内边距与底色，
 * `showPlanLink` 管计划文件外链。行为不随形态分叉：两种形态都有引用入口，
 * 也都不响应整卡点击。通过按钮不设开关：它就是这张卡的动作。
 */
const props = withDefaults(defineProps<{
  issue: KanbanIssue;
  assigneeName: string;
  avatarUrl?: string;
  approvingNumber?: number | null;
  highlighted?: boolean;
  /** board = 全屏看板（白底、宽松）；tile = 首页磁贴（更紧、底色下沉一档）。 */
  density?: "board" | "tile";
  showPlanLink?: boolean;
}>(), {
  avatarUrl: "",
  approvingNumber: null,
  highlighted: false,
  density: "board",
  showPlanLink: true,
});

const emit = defineEmits<{
  (e: "approve", number: number): void;
  (e: "openPlan", path: string): void;
  (e: "reference", issue: KanbanIssue): void;
  (e: "jumpToIssue", number: number): void;
}>();

const { t } = useI18n();

/** 标题悬停提示：走 teleport 到 body 的浮层，避免被列内滚动容器裁掉 */
const tooltipVisible = ref(false);
const tooltipAnchor = ref({ x: 0, y: 0 });

const tooltipStyle = computed(() => ({
  left: `${tooltipAnchor.value.x}px`,
  top: `${tooltipAnchor.value.y - 8}px`,
  transform: "translateY(-100%)",
}));

function handleTooltipEnter(event: MouseEvent) {
  const rect = (event.currentTarget as HTMLElement | null)?.getBoundingClientRect();
  if (!rect) return;
  tooltipAnchor.value = { x: rect.left, y: rect.top };
  tooltipVisible.value = true;
}

const densityClass = computed(() =>
  props.density === "tile"
    ? "ecall-issue-tile gap-1.5 p-2"
    : "gap-1.5 p-2.5 bg-base-100",
);

/** 整卡点击：议题页里点卡片等同左下角那个引用箭头，把编号挂进输入框。
 *  首页磁贴是汇总视角，误点一下就改输入框太吵，所以磁贴只认箭头。 */
const canTapCard = computed(() => props.density !== "tile");

const avatarContainerStyle = computed(() => {
  if (props.avatarUrl) return {};
  return { backgroundColor: getAvatarColorByName(props.assigneeName) };
});

const initialChar = computed(() => {
  const name = props.assigneeName.trim();
  return name ? name.charAt(0).toUpperCase() : "?";
});

function handleCardTap(): void {
  if (!canTapCard.value) return;
  emit("reference", props.issue);
}

function handleReference(): void {
  emit("reference", props.issue);
}
</script>

<style scoped>
/* 磁贴密度的议题条：只认议题卡自己的 --ecall-issue-bg，不复用卡内按钮的
   --ecall-home-layer——那是 chip 与环境卡行按钮的底，两处需求相反，共用一个变量
   就会出现「按钮刚能看见、议题条被一起染灰」。
   磁贴墙没下发变量时退回原来的 base-200/50，看板页那套密度不受影响。 */
.ecall-issue-tile {
  background-color: var(--ecall-issue-bg, color-mix(in oklab, var(--color-base-200) 50%, transparent));
}

.ecall-issue-tile:hover {
  background-color: var(--ecall-issue-bg-hover, color-mix(in oklab, var(--color-base-200) 80%, transparent));
}

/* 议题条目的框与圆角：默认与全屏看板一致，网格态由磁贴墙把
   --ecall-issue-border 置为 transparent、--ecall-issue-radius 置 0，
   改用条目之间的分割线分区，不再每条都画一个框。 */
.ecall-issue-shell {
  border: 1px solid var(--ecall-issue-border, color-mix(in oklab, var(--color-base-content) 10%, transparent));
  border-radius: var(--ecall-issue-radius, var(--radius-field));
}

.ecall-issue-shell:hover {
  border-color: var(--ecall-issue-border-hover, color-mix(in oklab, var(--color-base-content) 25%, transparent));
}

.ecall-issue-shell--review {
  border-color: var(--ecall-issue-border-review, color-mix(in oklab, var(--color-warning) 40%, transparent));
}

.ecall-issue-shell--blocked {
  border-color: var(--ecall-issue-border-blocked, color-mix(in oklab, var(--color-error) 40%, transparent));
}

.ecall-issue-shell--highlighted {
  border-color: var(--color-primary);
  box-shadow: 0 0 0 2px color-mix(in oklab, var(--color-primary) 25%, transparent);
}
</style>
