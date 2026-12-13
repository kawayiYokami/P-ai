<template>
  <EcallDropdown
    v-model="open"
    teleport
    :match-trigger-width="false"
    placement="auto"
    root-class="w-auto min-w-0 max-w-[90vw]"
    :panel-class="iconMode ? 'w-max min-w-0 max-w-[90vw]' : 'w-max min-w-52 max-w-[90vw]'"
  >
    <template #trigger="{ toggle }">
      <!--
        `form`（默认）：宽表单里的大块下拉，带边框与底色。
        `toolbar`：工具条气质——有底色无边框、高度与同排按钮齐；
        选项都带图标时只显示当前图标（没有汉字），汉字留在 title / aria-label 里。
        两种形态都靠这一层 class 切换，不在使用点外面覆盖样式。
      -->
      <button
        type="button"
        :class="triggerClass"
        :disabled="disabled"
        :title="selectedLabel"
        :aria-label="iconMode ? selectedLabel : undefined"
        @click="toggle"
      >
        <AppIcon v-if="iconMode && selectedIcon" :name="selectedIcon" class="size-4 shrink-0" />
        <!--
          文字形态的宽度自适应：把所有选项标签叠在同一个网格单元里（不可见的那几份只负责撑宽），
          所以宽度恒等于最宽的那个标签，换档时不会左右跳。写在按钮内部，不依赖测量脚本。
        -->
        <span v-else-if="variant === 'toolbar'" class="inline-grid min-w-0 items-center">
          <span
            v-for="label in measureLabels"
            :key="label"
            aria-hidden="true"
            class="invisible col-start-1 row-start-1 truncate"
          >{{ label }}</span>
          <span class="col-start-1 row-start-1 truncate">{{ selectedLabel }}</span>
        </span>
        <span v-else class="min-w-0 flex-1 truncate">{{ selectedLabel }}</span>
        <AppIcon name="chevron-down" class="size-4 shrink-0" />
      </button>
    </template>

    <OverlayScrollArea scroller-class="max-h-64 overscroll-contain">
      <ul class="menu menu-sm w-full p-1" :class="iconMode ? 'menu-horizontal' : ''">
        <li v-if="placeholder">
          <button
            type="button"
            class="text-sm"
            :class="!modelValue ? 'menu-active' : ''"
            @click="select('')"
          >
            <span class="min-w-0 flex-1 truncate">{{ placeholder }}</span>
            <span v-if="!modelValue" class="badge badge-xs badge-primary shrink-0">✓</span>
          </button>
        </li>
        <li v-for="option in options" :key="option.value">
          <!--
            图标模式：菜单项只画图标并居中，汉字进 title 与 aria-label——机器能读、悬停能看，
            但不摆在脸上。当前项靠 `menu-active` 的底色区分，不再叠 ✓（那样就不是「只有图标」了）。
            图标统一 size-4、行高 min-h-10：与全站按钮图标同档，靠 content-center 落在几何中心（见下）。

            `content-center` 不能省：daisyUI 的 `.menu` 给 li > button 上的是 `display: grid`，
            并且显式写了 `align-content: flex-start`，单行网格的行轨道贴内容区顶部，
            于是 `justify-center` 只管了左右，图标在纵向比按钮中心高 6px（实测 40px 高按钮、20px 图标）。
            `align-content: center` 把这条轨道放进内容区中间，图标才真正落在几何中心。

            选中态类名是 `menu-active`，不是 `active`：daisyUI 5.x 的选择器只认
            `.menu-active` / `[aria-current]`，`.active` 是 v4 残留，实测带它的按钮
            `background-color` 仍是 `rgba(0,0,0,0)`。之前看到的灰块其实是鼠标悬停态。
          -->
          <button
            type="button"
            class="text-sm"
            :class="[
              option.value === modelValue ? 'menu-active' : '',
              iconMode ? 'min-h-10 content-center justify-center px-3' : '',
            ]"
            :title="iconMode ? option.label : undefined"
            :aria-label="iconMode ? option.label : undefined"
            @click="select(option.value)"
          >
            <AppIcon v-if="iconMode && option.icon" :name="option.icon" class="size-4 shrink-0" />
            <span v-else class="min-w-0 flex-1 truncate">{{ option.label }}</span>
            <span v-if="!iconMode && option.value === modelValue" class="badge badge-xs badge-primary shrink-0">✓</span>
          </button>
        </li>
        <li v-if="options.length === 0 && !placeholder">
          <span class="text-sm text-base-content/50">{{ emptyText }}</span>
        </li>
      </ul>
    </OverlayScrollArea>
  </EcallDropdown>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import AppIcon from "../../shared/components/AppIcon.vue";
import EcallDropdown from "../../shared/components/EcallDropdown.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import type { AppIconName } from "../../shared/icons/icon-map";

const props = withDefaults(defineProps<{
  modelValue?: string;
  options: Array<{ value: string; label: string; icon?: AppIconName }>;
  /** 空值选项文案；为空时不显示空值项 */
  placeholder?: string;
  disabled?: boolean;
  size?: "sm" | "md";
  /**
   * 外观：`form` 是宽表单里的大块下拉（带边框与底色）；
   * `toolbar` 是工具条里的扁平下拉（透明底、无边框、按最宽选项定宽）。
   */
  variant?: "form" | "toolbar";
  emptyText?: string;
}>(), {
  modelValue: "",
  placeholder: "",
  disabled: false,
  size: "md",
  variant: "form",
  emptyText: "",
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
}>();

const open = ref(false);

const selectedLabel = computed(() => {
  const found = props.options.find((option) => option.value === props.modelValue);
  if (found) return found.label;
  if (!props.modelValue) return props.placeholder;
  return props.modelValue;
});

/**
 * 撑宽用的标签集合：选项标签 + 空值文案，去重。
 * 只在不显示的副本上渲染，宽度取最宽那个——换档时按钮宽度不会跟着文字长度跳。
 */
const measureLabels = computed(() => {
  const labels = props.options.map((option) => option.label);
  if (props.placeholder) labels.push(props.placeholder);
  return Array.from(new Set(labels.filter((label) => label !== "")));
});

/** 工具条 + 每个选项都配了图标：进图标模式，脸上只留图标，汉字进 title / aria-label。 */
const iconMode = computed(
  () => props.variant === "toolbar" && props.options.length > 0 && props.options.every((option) => !!option.icon),
);

const selectedIcon = computed<AppIconName | null>(() => {
  const found = props.options.find((option) => option.value === props.modelValue);
  return found?.icon ?? null;
});

const triggerClass = computed(() => {
  if (props.variant === "toolbar") {
    // `btn btn-ghost` 不是拿来借样式的：项目 `style.css` 的焦点描边覆盖只认
    // `.input/.textarea/.select/.btn/.menu a/[tabindex]`，不给 `.btn` 就匹配不到，
    // 键盘聚焦时会露出浏览器默认的粗描边。底色是无边框的 `bg-base-200`，聚焦深一档。
    //
    // 圆角用 `rounded-lg`（8px）破例，不走全局 `rounded-field`（1rem）：工具条里的控件是
    // 宽而扁的长条，16px 半径会让两端变成半圆、整块像胶囊。那个 token 是给接近正方形的
    // 控件定的，长条上比例过了。不是漏改，别改回去。
    return [
      "btn btn-ghost h-8 min-h-8 min-w-0 gap-1 rounded-lg border-0 bg-base-200 px-1.5 font-normal",
      "transition-colors hover:bg-base-300/60 focus:bg-base-300",
      "disabled:cursor-not-allowed disabled:opacity-50",
    ].join(" ");
  }
  return [
    "select select-bordered bg-none flex w-full min-w-0 items-center justify-between gap-2 pr-3 text-left",
    props.size === "sm" ? "select-sm" : "",
    "disabled:cursor-not-allowed disabled:opacity-50",
  ]
    .filter((item) => item !== "")
    .join(" ");
});

function select(value: string) {
  open.value = false;
  if (value === props.modelValue) return;
  emit("update:modelValue", value);
}
</script>
