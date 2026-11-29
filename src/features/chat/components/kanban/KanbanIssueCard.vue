<template>
  <div
    class="ecall-issue-shell flex flex-col transition-colors"
    :class="[
      densityClass,
      issue.status === 'in_review' ? 'ecall-issue-shell--review' : '',
      issue.status === 'blocked' ? 'ecall-issue-shell--blocked' : '',
      canTapCard ? 'cursor-pointer' : '',
    ]"
    role="article"
    :tabindex="canTapCard ? 0 : undefined"
    @click="handleCardTap"
    @keydown.enter.prevent="handleCardTap"
  >
    <!-- 顶行：编号 + 计划文件外链 -->
    <div class="flex items-center justify-between gap-1.5 text-caption">
      <!-- 编号：纯展示。引用入口在底行左下角，两种形态都有 -->
      <span class="font-mono text-xs font-medium tabular-nums text-base-content/50">
        #{{ issue.number }}
      </span>

      <button
        v-if="showPlanLink && issue.planPath"
        type="button"
        class="flex max-w-[140px] cursor-pointer items-center gap-1 truncate text-caption text-base-content/50 transition-colors hover:text-primary"
        :title="issue.planPath"
        @click.stop="emit('openPlan', issue.planPath)"
      >
        <AppIcon name="quill-write-02" class="size-3 shrink-0" aria-hidden="true" />
        <span class="truncate">{{ planFileName(issue.planPath) }}</span>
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

    <!-- 底行：执行人 + 相对时间 / 审核通过按钮 -->
    <div class="flex items-center justify-between gap-1.5 pt-0.5 text-caption">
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

      <!-- 待审状态直出通过按钮：这张卡的动作，任何形态都有 -->
      <div class="flex shrink-0 items-center gap-1">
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
        <span
          v-else-if="timeLabel"
          class="shrink-0 text-caption tabular-nums text-base-content/40"
        >
          {{ timeLabel }}
        </span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import {
  formatTimeRelative,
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
  /** board = 全屏看板（白底、宽松）；tile = 首页磁贴（更紧、底色下沉一档）。 */
  density?: "board" | "tile";
  showPlanLink?: boolean;
}>(), {
  avatarUrl: "",
  approvingNumber: null,
  density: "board",
  showPlanLink: true,
});

const emit = defineEmits<{
  (e: "approve", number: number): void;
  (e: "openPlan", path: string): void;
  (e: "reference", issue: KanbanIssue): void;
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

const timeLabel = computed(() => {
  return formatTimeRelative(props.issue.updatedAt || props.issue.createdAt);
});

function handleCardTap(): void {
  if (!canTapCard.value) return;
  emit("reference", props.issue);
}

function handleReference(): void {
  emit("reference", props.issue);
}

function planFileName(path: string): string {
  const parts = String(path || "").split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] || String(path || "");
}
</script>

<style scoped>
/* 磁贴密度的议题条：底色取与磁贴卡面相反的那一档，悬停再推一格。
   磁贴墙没下发变量时退回原来的 base-200/50，看板页那套密度不受影响。 */
.ecall-issue-tile {
  background-color: var(--ecall-home-layer, color-mix(in oklab, var(--color-base-200) 50%, transparent));
}

.ecall-issue-tile:hover {
  background-color: var(--ecall-home-layer-hover, color-mix(in oklab, var(--color-base-200) 80%, transparent));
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
</style>
