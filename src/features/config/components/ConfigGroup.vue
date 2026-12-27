<!-- 设置页统一卡片容器：标题栏（`title` 或 `#title`）外置 + `#actions` + 内部卡片内容区。
     全仓设置页共用的设置分组：标题放在框外上方，内容放进单层圆角分组框。
     新页面一律用它，不要手搓 `rounded-box border` 当分组。
     `interactive`：整组可点（hover 提亮 + 按下反馈），用于列表里的可点条目。
     `overflowVisible`：默认裁边（圆角干净）。分组里有内联下拉/悬浮层（未 teleport 的 `absolute` 面板）时打开它，
     否则面板越过分组底边会被裁掉。
     `fill`：让卡片与内容盒一起撑满父级剩余高度（主从分栏等固定工作区用）。 -->
<template>
  <section
    v-if="title || $slots.title || $slots.actions"
    class="pai-theme-config space-y-2"
    :class="{ 'flex h-full min-h-0 flex-col': fill }"
  >
    <header class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 px-3.5">
      <slot name="title">
        <h3 v-if="title" class="text-sm font-normal text-base-content/60">{{ title }}</h3>
        <div v-else />
      </slot>
      <div v-if="$slots.actions" class="flex items-center gap-2">
        <slot name="actions" />
      </div>
    </header>
    <div
      class="rounded-xl border border-base-300/70 bg-base-100 shadow-xs"
      :class="[
        overflowVisible ? 'overflow-visible' : 'overflow-hidden',
        interactive ? 'cursor-pointer select-none transition-all duration-150 hover:border-primary/50 active:scale-[0.99]' : '',
        fill ? 'flex min-h-0 flex-1 flex-col' : '',
      ]"
    >
      <div :class="[flush ? '' : 'px-3.5', fill ? 'flex min-h-0 flex-1 flex-col' : '']">
        <slot />
      </div>
    </div>
  </section>
  <div
    v-else
    class="rounded-xl border border-base-300/70 bg-base-100 shadow-xs"
    :class="[
      overflowVisible ? 'overflow-visible' : 'overflow-hidden',
      interactive ? 'cursor-pointer select-none transition-all duration-150 hover:border-primary/50 active:scale-[0.99]' : '',
      fill ? 'flex h-full min-h-0 flex-col' : '',
    ]"
  >
    <!-- flush 时不加内边距。这里保留一个空盒：改成 `contents` 会让父级 `space-y-*`
         直接作用到内容子节点上，改变既有调用方（PersonaXxx 等把 space-y 写在 ConfigGroup 上）的间距。 -->
    <div :class="[flush ? '' : 'px-3.5', fill ? 'flex min-h-0 flex-1 flex-col' : '']">
      <slot />
    </div>
  </div>
</template>

<script setup lang="ts">
withDefaults(defineProps<{
  title?: string;
  /** 内容区不要内边距（由调用方自己排内边距） */
  flush?: boolean;
  /** 整组可点：hover 提亮边框 + 按下轻微缩放 */
  interactive?: boolean;
  /** 允许内容溢出分组边界（分组内有未 teleport 的下拉面板时打开） */
  overflowVisible?: boolean;
  /** 撑满父级剩余高度，内部内容盒也按纵向弹性容器参与布局 */
  fill?: boolean;
}>(), {
  flush: false,
  interactive: false,
  overflowVisible: false,
  fill: false,
});
</script>
