<template>
  <div
    class="indicator w-full"
    :style="{ gridColumn: `span ${colSpan}`, gridRow: `span ${rowSpan}` }"
  >
    <span
      v-if="busy || unreadCount > 0 || hasError"
      class="indicator-item indicator-top indicator-end z-10 border-0 bg-transparent p-0"
    >
      <AppLoading
        v-if="busy"
        size="sm"
        class="text-base-content"
      />
      <span
        v-else-if="hasError"
        class="badge badge-sm badge-error p-1 text-error-content shadow-xs ring-1 ring-base-100"
        :title="t('chat.scheduleFailed')"
      ><AppIcon name="circle-alert" class="size-3" aria-hidden="true" /></span>
      <span
        v-else-if="unreadCount > 0"
        class="badge badge-sm badge-success px-1.5 text-xs font-medium text-success-content shadow-xs ring-1 ring-base-100"
      >{{ unreadCount > 99 ? "99+" : unreadCount }}</span>
    </span>
    <div
      class="pai-home-card flex h-full w-full min-w-0 flex-col gap-2 overflow-hidden px-4 py-3 transition-all duration-150"
      :class="[
        layout === 'tile' ? 'pai-home-card-tile' : '',
        interactive
          ? 'pai-home-card--interactive cursor-pointer active:scale-[0.99] focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary/50'
          : '',
      ]"
      :role="interactive ? 'button' : undefined"
      :tabindex="interactive ? 0 : undefined"
      @click="handleSelect"
      @keydown.enter.prevent="handleSelect"
      @keydown.space.prevent="handleSelect"
    >
    <template v-if="layout === 'tile'">
      <span class="pai-home-card-icon pai-home-card-icon-tile" :class="toneTileClass">
        <img
          v-if="avatarSrc"
          :src="avatarSrc"
          alt=""
          class="size-5 rounded-full object-cover"
        />
        <img v-else-if="iconSrc" :src="iconSrc" alt="" class="size-5 object-contain" />
        <AppIcon v-else :name="icon" class="size-5" aria-hidden="true" />
      </span>
      <span class="line-clamp-2 min-w-0 max-w-full break-words [overflow-wrap:anywhere] text-xs leading-snug font-medium text-base-content/85">{{ label }}</span>
      <slot />
    </template>
    <template v-else>
      <div class="flex h-6 min-w-0 shrink-0 items-center gap-2">
        <!-- 标题行内容可由插槽整体替换：磁贴用它把「图标 + 标题」换成切换按钮 -->
        <slot name="leading">
          <span class="pai-home-card-icon shrink-0" :class="toneRowClass">
            <img
              v-if="avatarSrc"
              :src="avatarSrc"
              alt=""
              class="size-3.5 rounded-full object-cover"
            />
            <img v-else-if="iconSrc" :src="iconSrc" alt="" class="size-3.5 shrink-0 object-contain" />
            <AppIcon v-else :name="icon" class="size-3.5 shrink-0" aria-hidden="true" />
          </span>
          <span v-if="pulsing && !busy" class="relative flex h-2 w-2 shrink-0 items-center justify-center">
            <span class="absolute inline-flex h-full w-full animate-ping rounded-full opacity-75" :class="toneDot.ping"></span>
            <span class="relative inline-flex h-1.5 w-1.5 rounded-full" :class="toneDot.core"></span>
          </span>
          <span class="shrink-0 whitespace-nowrap text-xs font-medium text-base-content/90">{{ label }}</span>
        </slot>
        <slot name="trailing" />
      </div>
      <div class="flex min-h-0 min-w-0 flex-1 flex-col">
        <slot />
      </div>
    </template>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { computed } from "vue";
import type { AppIconName } from "../../../shared/icons/icon-map";
import AppIcon from "../../../shared/components/AppIcon.vue";
import AppLoading from "../../../shared/components/AppLoading.vue";

const { t } = useI18n();

const props = withDefaults(defineProps<{
  label: string;
  icon: AppIconName;
  tone?: "primary" | "secondary" | "info" | "success" | "warning" | "neutral";
  /** 占几列：由宿主 ChatHomePanel 算好下发，磁贴自己不改尺寸 */
  colSpan?: number;
  /** 占几行：由宿主 ChatHomePanel 算好下发，磁贴自己不改尺寸 */
  rowSpan?: number;
  /** row 为带标题行的内容卡；tile 为入口磁贴（图标与标题居中，不出现标题行） */
  layout?: "row" | "tile";
  interactive?: boolean;
  /** 标题行显示活动脉冲指示灯，形态与运行监控胶囊一致；颜色默认取卡片色调，可用 pulseTone 单独指定 */
  pulsing?: boolean;
  /** 脉冲点颜色；不给则跟随卡片 tone */
  pulseTone?: "primary" | "secondary" | "info" | "success" | "warning" | "neutral";
  /** 磁贴头像：给了就显示圆形头像代替纯图标 */
  avatarSrc?: string;
  /** 图标图片地址：给了就用图片代替组件图标（按文件类型取 VS Code 同款图标时用） */
  iconSrc?: string;
  /** 磁贴忙态：头像右下角挂转圈 */
  busy?: boolean;
  /** 磁贴未读数：绿色角标，0 不显示 */
  unreadCount?: number;
  /** 调度失败：红色角标；未读绿色、报错红色 */
  hasError?: boolean;
}>(), {
  tone: "neutral",
  colSpan: 1,
  rowSpan: 1,
  layout: "row",
  interactive: false,
  pulsing: false,
  pulseTone: undefined,
  avatarSrc: "",
  iconSrc: "",
  busy: false,
  unreadCount: 0,
  hasError: false,
});

const emit = defineEmits<{
  (e: "select"): void;
}>();

const toneTileMap: Record<string, string> = {
  primary: "bg-primary/15 text-primary",
  secondary: "bg-secondary/15 text-secondary",
  info: "bg-info/15 text-info",
  success: "bg-success/15 text-success",
  warning: "bg-warning/15 text-warning",
  neutral: "bg-base-content/10 text-base-content/75",
};

const toneRowMap: Record<string, string> = {
  primary: "bg-primary/10 text-primary",
  secondary: "bg-secondary/10 text-secondary",
  info: "bg-info/10 text-info",
  success: "bg-success/10 text-success",
  warning: "bg-warning/10 text-warning",
  neutral: "bg-base-content/8 text-base-content/65",
};

const toneTileClass = computed(() => toneTileMap[props.tone] || toneTileMap.neutral);
const toneRowClass = computed(() => toneRowMap[props.tone] || toneRowMap.neutral);

// 脉冲点取卡片色调；有运行时另行指定取指定色。三张运行卡刻意分色：委托＝primary、任务＝warning、终端＝success
const toneDotMap: Record<string, { ping: string; core: string }> = {
  primary: { ping: "bg-primary/60", core: "bg-primary" },
  secondary: { ping: "bg-secondary/60", core: "bg-secondary" },
  info: { ping: "bg-info/60", core: "bg-info" },
  success: { ping: "bg-success/60", core: "bg-success" },
  warning: { ping: "bg-warning/60", core: "bg-warning" },
  neutral: { ping: "bg-base-content/60", core: "bg-base-content/70" },
};
const toneDot = computed(() => toneDotMap[props.pulseTone || props.tone] || toneDotMap.neutral);

function handleSelect() {
  if (!props.interactive) return;
  emit("select");
}
</script>

<style scoped>
/* 宽度由所在网格列决定；占几行几列由宿主通过 colSpan / rowSpan 写入行内样式 */

/* 无缝拼接后卡与卡之间没有缝隙，靠每格右边、下边各一条 1px 内线当网格线：
   相邻两卡共用一条，跨列卡内部不会多出线。
   线色与卡片标题栏的 border-base-300 同源，两处横线在视觉上是一档重量。 */
.pai-home-card {
  /* 卡面、圆角、描边/格线全部由磁贴墙按样式态下发：
     磁贴＝圆角加四周描边，网格＝直角无描边、只留右下格线。
     描边也用 inset 阴影画，切换时不改盒尺寸、内容不跳。 */
  background-color: var(--pai-home-card-bg, var(--color-base-100));
  /* 卡面渐变由样式态下发（网格态是 45° 的 base-100 → base-100/50）；
     用 background-image 而不是 background，悬停仍能靠 background-color 透出来。 */
  background-image: var(--pai-home-card-image, none);
  border-radius: var(--pai-home-card-radius, var(--radius-box));
  box-shadow: var(--pai-home-card-shadow, none);
}

.pai-home-card--interactive:hover {
  background-color: var(--pai-home-card-bg-hover, var(--color-base-200));
  /* 可点磁贴悬停：一圈淡主色描边，压到 1px 半透明，够认出来但不抢眼。 */
  box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--color-primary) 55%, transparent);
}

.pai-home-card-icon {
  display: grid;
  place-items: center;
  width: 1.5rem;
  height: 1.5rem;
  flex-shrink: 0;
  border-radius: 0.5rem;
}

/* 入口磁贴：整卡居中，图标与标题竖排，不与内容卡的标题行同构 */
.pai-home-card-tile {
  align-items: center;
  justify-content: center;
  text-align: center;
  gap: 0.5rem;
}

.pai-home-card-icon-tile {
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 0.75rem;
}
</style>
