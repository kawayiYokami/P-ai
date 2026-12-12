<template>
  <!--
    整张磁贴就是一个浏览器窗口，不是「卡片里放一个浏览器」：
    顶部那条地址栏就是窗口自己的地址栏，横贯卡面，下面直接是页面区。
    卡面样式沿用磁贴墙下发的变量，与旁边的磁贴同圆角、同描边、同底色。
  -->
  <div
    class="ecall-browser-tile flex min-w-0 flex-col overflow-hidden transition-colors duration-150"
    :style="{ gridColumn: `span ${colSpan}`, gridRow: `span ${rowSpan}` }"
    role="button"
    tabindex="0"
    :title="url"
    @click="emit('open')"
    @keydown.enter.prevent="emit('open')"
    @keydown.space.prevent="emit('open')"
  >
    <div class="flex min-w-0 shrink-0 items-center gap-1.5 border-b border-base-300/70 px-2.5 py-2">
      <AppIcon name="browser" class="size-3.5 shrink-0 text-base-content/50" aria-hidden="true" />
      <span class="truncate text-[0.6875rem] leading-4 text-base-content/65">{{ address }}</span>
    </div>
    <div class="relative flex min-h-0 min-w-0 flex-1 items-center justify-center overflow-hidden px-2.5 py-2">
      <!--
        后端缩略图已裁好缩到 400×400，前端不再裁剪，直接铺满页面区（object-cover）；
        地址栏留在上边压着图，不被图盖住。没有缩略图（空串）或图加载失败时回落纯文字形态，不显示破图。
      -->
      <img
        v-if="thumbnailSrc"
        :src="thumbnailSrc"
        alt=""
        class="absolute inset-0 h-full w-full object-cover"
        @error="thumbnailBroken = true"
      >
      <span v-else class="line-clamp-3 text-center text-[0.6875rem] leading-4 text-base-content/45">
        {{ title }}
      </span>
    </div>
  </div>
</template>

<script setup lang="ts">
/**
 * 首页的浏览器磁贴：浏览器跑起来之后才出现，形状就是那个窗口本身。
 *
 * 地址栏占卡片顶部第一行、页面区吃满剩下的高度——所以它读起来是一扇浏览器，
 * 而不是一张写着「浏览器」的卡片。
 *
 * 卡面（底色、圆角、描边）全部取自磁贴墙下发的 CSS 变量，自己不写死颜色；
 * 出现条件由 composable 决定，这里只画。
 */
import { computed, ref, watch } from "vue";
import AppIcon from "../../../shared/components/AppIcon.vue";
import { formatBrowserAddress } from "../../composables/use-browser-home-tile";

const props = withDefaults(defineProps<{
  /** 当前页面地址，空串表示没有地址——调用方据此决定不渲染整张卡 */
  url: string;
  /** 页面标题，显示在页面区（没有缩略图时） */
  title?: string;
  /** 后端页面缩略图 data URL，已裁好缩放；空串表示没有，走纯文字形态 */
  thumbnail?: string;
  /** 占几列：宿主 ChatHomePanel 算好下发 */
  colSpan?: number;
  /** 占几行：宿主 ChatHomePanel 算好下发 */
  rowSpan?: number;
}>(), {
  title: "",
  thumbnail: "",
  colSpan: 1,
  rowSpan: 1,
});

const emit = defineEmits<{
  (e: "open"): void;
}>();

const address = computed(() => formatBrowserAddress(props.url));

/** 某一张缩略图加载失败就不再试它（切到新图时重置），避免磁贴上挂一张破图。 */
const thumbnailBroken = ref(false);
watch(
  () => props.thumbnail,
  () => {
    thumbnailBroken.value = false;
  },
);
const thumbnailSrc = computed(() => (thumbnailBroken.value ? "" : String(props.thumbnail || "").trim()));
</script>

<style scoped>
/* 卡面沿用磁贴墙的变量：磁贴态是圆角加 1px 内描边，网格态是直角加右下格线，两态自动跟随 */
.ecall-browser-tile {
  cursor: pointer;
  background-color: var(--ecall-home-card-bg, var(--color-base-100));
  background-image: var(--ecall-home-card-image, none);
  border-radius: var(--ecall-home-card-radius, var(--radius-box));
  box-shadow: var(--ecall-home-card-shadow, none);
}

.ecall-browser-tile:hover {
  background-color: var(--ecall-home-card-bg-hover, var(--color-base-200));
  /* 与其它入口磁贴同一档悬停提示：一圈淡主色描边 */
  box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--color-primary) 55%, transparent);
}

.ecall-browser-tile:active {
  transform: scale(0.99);
}

.ecall-browser-tile:focus-visible {
  outline: 2px solid color-mix(in oklab, var(--color-primary) 50%, transparent);
  outline-offset: 1px;
}
</style>
