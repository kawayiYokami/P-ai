<template>
  <SelectRoot
    :model-value="internalValue"
    :disabled="disabled"
    v-model:open="open"
    @update:model-value="onInternalChange"
  >
    <SelectTrigger as-child>
      <button
        v-bind="$attrs"
        type="button"
        :disabled="disabled"
        :class="triggerClass"
      >
        <AppIcon
          v-if="iconOnlyMode && selectedIcon"
          :name="selectedIcon"
          class="size-4 shrink-0"
        />
        <span v-else class="min-w-0 flex-1 truncate">{{ selectedLabel }}</span>
        <AppIcon
          name="chevron-down"
          class="size-4 shrink-0 transition-transform"
          :class="open ? 'rotate-180' : ''"
        />
      </button>
    </SelectTrigger>

    <!-- 弹层挂到 body：必须压过首次启动向导的全屏覆盖层（z-[9000]），否则下拉被盖住像没反应 -->
    <SelectPortal>
      <SelectContent
        position="popper"
        align="start"
        :side-offset="4"
        :collision-padding="12"
        :avoid-collisions="true"
        :body-lock="false"
        class="z-[9500] overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl"
        :style="contentStyle"
      >
        <SelectViewport>
          <ul
            class="menu w-full p-1"
            :class="[menuSizeClass, iconOnlyMode ? 'menu-horizontal' : '']"
          >
            <li v-for="option in normalizedOptions" :key="option.key" :class="{ 'cursor-not-allowed': option.disabled }">
              <SelectItem
                :value="option.internalValue"
                :disabled="option.disabled"
                :text-value="option.label"
                as-child
              >
                <button
                  type="button"
                  :disabled="option.disabled"
                  :aria-label="iconOnlyMode ? option.label : undefined"
                  :title="iconOnlyMode ? option.label : undefined"
                  :class="[
                    option.disabled ? 'pointer-events-none text-base-content/50!' :
                      isSelected(option) ? 'menu-active' : 'data-[highlighted]:bg-base-200',
                    iconOnlyMode ? 'min-h-10 content-center justify-center px-3' : '',
                  ]"
                >
                  <AppIcon
                    v-if="iconOnlyMode && option.icon"
                    :name="option.icon"
                    class="size-4 shrink-0"
                  />
                  <span v-else class="min-w-0 flex-1 truncate">{{ option.label }}</span>
                </button>
              </SelectItem>
            </li>
            <li v-if="normalizedOptions.length === 0">
              <span class="text-base-content/50">{{ emptyText }}</span>
            </li>
          </ul>
        </SelectViewport>
      </SelectContent>
    </SelectPortal>
  </SelectRoot>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import {
  SelectContent,
  SelectItem,
  SelectPortal,
  SelectRoot,
  SelectTrigger,
  SelectViewport,
} from "reka-ui";
import AppIcon from "./AppIcon.vue";
import type { AppIconName } from "../icons/icon-map";

defineOptions({ inheritAttrs: false });

type SelectValue = string | number;

export interface PaiSelectOption {
  value: SelectValue;
  label: string;
  disabled?: boolean;
  icon?: AppIconName;
}

const props = withDefaults(defineProps<{
  modelValue?: SelectValue;
  options?: PaiSelectOption[];
  placeholder?: string;
  emptyText?: string;
  disabled?: boolean;
  size?: "xs" | "sm" | "md" | "lg";
  variant?: "select" | "toolbar";
  /** 工具条变体：所有选项都有图标时只显示当前图标 */
  iconOnly?: boolean;
}>(), {
  modelValue: "",
  options: () => [],
  placeholder: "",
  emptyText: "",
  disabled: false,
  size: "md",
  variant: "select",
  iconOnly: false,
});

const emit = defineEmits<{
  (event: "update:modelValue", value: SelectValue): void;
  (event: "change", value: SelectValue): void;
}>();

/** Reka SelectItem 禁止空字符串值；用内部哨兵承接「不配置 / 全部」这类空值选项。 */
const EMPTY_VALUE = "__pai_select_empty__";

const open = ref(false);

const normalizedOptions = computed(() =>
  props.options.map((option, index) => ({
    ...option,
    key: `${index}:${String(option.value)}`,
    internalValue: option.value === "" ? EMPTY_VALUE : option.value,
  })),
);

const hasEmptyOption = computed(() => normalizedOptions.value.some((option) => option.value === ""));

const internalValue = computed<SelectValue | undefined>(() => {
  if (props.modelValue === "") return hasEmptyOption.value ? EMPTY_VALUE : undefined;
  return props.modelValue;
});

const selectedLabel = computed(() => {
  const matched = normalizedOptions.value.find((option) => option.value === props.modelValue);
  if (matched) return matched.label;
  if (!props.modelValue) return props.placeholder;
  return String(props.modelValue);
});

const iconOnlyMode = computed(() =>
  props.iconOnly && normalizedOptions.value.length > 0 && normalizedOptions.value.every((option) => !!option.icon),
);

const selectedIcon = computed<AppIconName | null>(() => {
  const matched = props.options.find((option) => option.value === props.modelValue);
  return matched?.icon ?? null;
});

const triggerClass = computed(() => {
  if (props.variant === "toolbar") {
    return [
      "btn btn-ghost h-8 min-h-8 min-w-0 gap-1 border-0 bg-base-200 px-1.5 font-normal",
      "transition-colors hover:bg-base-300/60 focus:bg-base-300",
      "disabled:cursor-not-allowed disabled:opacity-50",
    ].join(" ");
  }
  return [
    "select select-bordered bg-none flex min-w-0 items-center justify-between gap-2 text-left font-normal",
    sizeClass.value,
    props.disabled ? "cursor-not-allowed opacity-50" : "cursor-pointer",
  ].join(" ");
});

const sizeClass = computed(() => {
  switch (props.size) {
    case "xs":
      return "select-xs";
    case "sm":
      return "select-sm";
    case "lg":
      return "select-lg";
    default:
      return "select-md";
  }
});

const menuSizeClass = computed(() => {
  switch (props.size) {
    case "xs":
      return "menu-xs";
    case "sm":
      return "menu-sm";
    case "lg":
      return "menu-lg";
    default:
      return "menu-md";
  }
});

const contentStyle = computed<Record<string, string>>(() => ({
  width: "var(--reka-select-trigger-width)",
  maxWidth: "var(--reka-select-content-available-width)",
  maxHeight: "var(--reka-select-content-available-height)",
}));

function isSelected(option: (typeof normalizedOptions.value)[number]) {
  return internalValue.value === option.internalValue;
}

function onInternalChange(value: unknown) {
  const matched = normalizedOptions.value.find((option) => option.internalValue === value);
  const next = matched ? matched.value : String(value ?? "");
  emit("update:modelValue", next);
  emit("change", next);
}
</script>
