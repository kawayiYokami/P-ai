<template>
  <div ref="triggerWrapRef" :class="variant === 'field' ? 'relative min-w-0 max-w-[90vw]' : 'relative min-w-0 max-w-[90vw]'" v-bind="$attrs">
    <button
      ref="triggerButtonRef"
      type="button"
      :class="variant === 'field'
        ? ['select select-bordered bg-none flex w-full items-center justify-between gap-2 pr-3 text-left', size === 'sm' ? 'select-sm' : '']
        : 'btn btn-sm h-8 min-h-8 w-full min-w-0 justify-start rounded-md text-left border-0 bg-transparent text-base-content shadow-none hover:bg-base-300'"
      :disabled="disabled || (normalizedOptions.length === 0 && extraOptions.length === 0 && !placeholder)"
      :title="selectedModelTitle"
      @pointerdown.prevent
      @mousedown.prevent
      @click="toggleDropdown"
    >
      <span
        :class="variant === 'field'
          ? ['min-w-0 flex-1 truncate', selectedModelName ? '' : 'text-base-content/50']
          : 'min-w-0 truncate'"
      >
        {{ triggerLabel }}
      </span>
      <!-- 等级独立成段且不收缩：模型名再长也不会把它截掉 -->
      <span v-if="triggerEffort" class="ml-1 shrink-0 whitespace-nowrap text-base-content/70">· {{ triggerEffort }}</span>
      <AppIcon name="chevron-down"
        :class="['h-3 w-3 shrink-0 opacity-50 transition-transform', variant === 'field' ? '' : 'ml-auto', dropdownOpen ? 'rotate-0' : 'rotate-180']"
        :size="variant === 'field' ? 16 : 12"
      />
    </button>
  </div>
  <Teleport :to="teleportTarget">
    <Transition :name="mobileTouchViewport ? 'ecall-drawer-mask' : ''">
      <div
        v-if="dropdownOpen && !disabled && mobileTouchViewport"
        class="fixed inset-0 z-[1190] bg-black/40"
        :data-theme="teleportTheme"
      ></div>
    </Transition>
    <Transition :name="mobileTouchViewport ? 'ecall-drawer' : 'ecall-dropdown'">
      <div
        v-if="dropdownOpen && !disabled"
        ref="panelRef"
        class="fixed z-1200 flex flex-col overflow-hidden border border-base-300/80 bg-base-100/95 text-base-content shadow-xl backdrop-blur-md"
        :class="mobileTouchViewport
          ? 'inset-x-0 bottom-0 max-h-[65vh] rounded-t-[20px] pb-[max(0.25rem,env(safe-area-inset-bottom))] shadow-2xl'
          : 'rounded-2xl transition-[width,height] duration-200 ease-out motion-reduce:transition-none'"
        :data-theme="teleportTheme"
        :style="mobileTouchViewport ? undefined : panelStyle"
        @click.stop
      >
      <div class="relative flex min-h-0 flex-1 flex-col">
        <!-- 一级：当前模型的思考等级。顶部合并为同一按钮，点击展开为模型列表 -->
        <div
          v-if="panelView === 'effort'"
          class="ecall-picker-content flex min-h-0 flex-col items-center gap-2 px-3 pb-3 pt-2.5"
        >
          <button
            type="button"
            class="btn btn-ghost h-auto min-h-0 max-w-full flex-col gap-0.5 px-2.5 py-1 font-normal"
            @click="switchPanelView('model')"
          >
            <span class="text-base font-semibold leading-tight text-primary">
              {{ triggerEffort || t("config.api.reasoningEffort") }}
            </span>
            <span class="flex min-w-0 max-w-full items-center gap-0.5 text-xs text-base-content/60">
              <span class="min-w-0 truncate">{{ effortPageModelName }}</span>
              <AppIcon name="chevron-right" class="size-3.5 shrink-0" />
            </span>
          </button>
          <ChatModelEffortAdjuster
            :options="selectionItems"
            :selected-id="modelValue"
            @select="handleEffortSelect"
          />
        </div>
        <div
          v-else
          class="ecall-picker-content flex min-h-0 flex-1 flex-col"
        >
          <OverlayScrollArea
            ref="scrollAreaRef"
            class="min-h-0 flex-1 max-h-[inherit]"
            scroller-class="max-h-[inherit]"
          >
            <ApiConfigSelectionMenu
              :tree="modelOnlyTree"
              :selected-id="modelValue"
              :extra-options="extraOptions"
              :placeholder="placeholder"
              @select="handleSelect"
            />
          </OverlayScrollArea>
        </div>
      </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { autoUpdate, flip, offset, shift, size as floatingSize, useFloating } from "@floating-ui/vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import type { ApiConfigItem, ApiProviderConfigItem } from "../../../types/app";
import ApiConfigSelectionMenu from "./ApiConfigSelectionMenu.vue";
import ChatModelEffortAdjuster from "./ChatModelEffortAdjuster.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import { isMobileTouchViewport } from "../../shared/utils/mobile-viewport";
import { formatApiConfigOptionLabel, normalizeReasoningEffortValue, reasoningEffortDisplayLabel, sortReasoningEffortValues } from "../utils/api-config-display";
import { buildApiConfigSelectionTree, buildSelectionApiConfigs, type ApiConfigSelectionCapability } from "../utils/api-config-selection-tree";
import { buildModelGroupIndex, getModelEffortMemory, rememberModelEffort, resolveModelEffortSelection } from "../utils/model-effort-memory";

defineOptions({ inheritAttrs: false });

const props = withDefaults(defineProps<{
  modelValue?: string;
  /**
   * 选择器的数据源是嵌套的「供应商 → 模型」。
   * 供应商身份取自配置里的供应商本身，不再从模型行反推——改一个模型不会牵连供应商的去留。
   */
  apiProviders: ApiProviderConfigItem[];
  /** 能力口径：text 只要文本对话模型，image 只要带图/音/视频能力的模型，all 不过滤 */
  capability?: ApiConfigSelectionCapability;
  /** 触发器形态：chip = 聊天输入面板小按钮；field = 配置表单整行选择框 */
  variant?: "chip" | "field";
  /** field 形态的尺寸档：sm 与原生 select-sm 对齐，md 为默认高度 */
  size?: "sm" | "md";
  placeholder?: string;
  extraOptions?: Array<{ id: string; label: string }>;
  disabled?: boolean;
  /** Teleport 面板主题（默认取 document 根主题） */
  theme?: string;
}>(), {
  modelValue: "",
  capability: "text",
  variant: "field",
  size: "md",
  placeholder: "",
  extraOptions: () => [],
  disabled: false,
  theme: "",
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
}>();

const { t } = useI18n();

const dropdownOpen = ref(false);
/** 面板当前显示的页：思考等级（一级）/ 模型列表（点「模型 ›」进入） */
const panelView = ref<"model" | "effort">("effort");
const triggerWrapRef = ref<HTMLElement | null>(null);
const triggerButtonRef = ref<HTMLButtonElement | null>(null);
const panelRef = ref<HTMLElement | null>(null);
const scrollAreaRef = ref<InstanceType<typeof OverlayScrollArea> | null>(null);
/** 手机窄屏触摸端：下拉改为底部上拉抽屉，跳过浮层定位 */
const mobileTouchViewport = ref(isMobileTouchViewport());

function syncMobileTouchViewport() {
  mobileTouchViewport.value = isMobileTouchViewport();
}
/**
 * 定位与尺寸交给 floating-ui：翻边、贴边、可用空间都由中间件算，
 * 手算那一版把宽度写成 `max(触发宽, 320)`，窄窗口或靠右的触发器必然被挤出屏幕。
 */
const PICKER_MARGIN = 8;
const { floatingStyles, update } = useFloating(
  triggerButtonRef,
  panelRef,
  {
    strategy: "fixed",
    placement: "bottom-start",
    whileElementsMounted: (...args) => autoUpdate(...args),
    middleware: computed(() => [
      offset(8),
      flip({ padding: PICKER_MARGIN }),
      shift({ padding: PICKER_MARGIN }),
      floatingSize({
        padding: PICKER_MARGIN,
        apply({ elements, rects, availableWidth, availableHeight }) {
          const style = elements.floating.style;
          style.setProperty("--picker-available-width", `${Math.round(availableWidth)}px`);
          style.setProperty("--picker-available-height", `${Math.round(availableHeight)}px`);
          style.setProperty("--picker-anchor-width", `${Math.round(rects.reference.width)}px`);
        },
      }),
    ]),
  },
);

/** 宽度只受可用空间约束：至少与触发器同宽，等级页紧凑 15rem，模型列表 20rem，绝不超出可用宽度 */
const animatedHeight = ref<string | null>(null);
let heightAnimTimer: ReturnType<typeof setTimeout> | null = null;

const panelStyle = computed<Record<string, string>>(() => {
  const idealWidth = panelView.value === "effort" ? "15rem" : "20rem";
  return {
    ...floatingStyles.value,
    width: `max(var(--picker-anchor-width), min(${idealWidth}, var(--picker-available-width)))`,
    maxWidth: "var(--picker-available-width)",
    maxHeight: "var(--picker-available-height)",
    // 给一个最小高度：没有它，面板被压到刚好放得下时 flip 会认为「不溢出」而不再翻边，
    // 内容（强度页的滑杆）就被裁在底部。最小高度让 flip 按真实需求判断，宁可翻到上方。
    minHeight: "min(6rem, calc(100vh - 1.5rem))",
    ...(animatedHeight.value ? { height: animatedHeight.value } : {}),
  };
});

/**
 * Teleport 目标：
 * 只有 showModal() 打开的顶层模态框才位于浏览器 top layer，必须挂进该 dialog 才能不被遮挡；
 * 非 top-layer（如 :open）或普通页面统一挂 body，避免被 dialog 上的 transform/backdrop-filter 截断 fixed 定位。
 */
const teleportTarget = ref<string | HTMLElement>("body");

function resolveTeleportTarget() {
  const trigger = triggerButtonRef.value || triggerWrapRef.value;
  const dialog = (trigger?.closest?.("dialog") as HTMLDialogElement | null) ?? null;
  teleportTarget.value = dialog?.matches?.(":modal") ? dialog : "body";
}

/** 可选模型项：由嵌套配置按能力口径摊平，等级记忆与调档条都吃这一份。 */
const selectionItems = computed<ApiConfigItem[]>(() =>
  buildSelectionApiConfigs(props.apiProviders, props.capability)
    .filter((item) => !!String(item?.id || "").trim()),
);

const normalizedOptions = selectionItems;

// 分组索引只在选项列表变化时重建一次，避免每次选中变化重复深度序列化
const groupIndex = computed(() => buildModelGroupIndex(normalizedOptions.value));

function effortOf(item: ApiConfigItem | null | undefined): string {
  return normalizeReasoningEffortValue(item?.reasoningEffort) || "default";
}

function itemById(id: string): ApiConfigItem | undefined {
  const entry = groupIndex.value.get(String(id || "").trim());
  return entry?.items.find((item) => String(item.id || "").trim() === String(id || "").trim());
}

const teleportTheme = computed(() => {
  const documentTheme = typeof document === "undefined" ? "" : document.documentElement.getAttribute("data-theme");
  return String(props.theme || documentTheme || "light").trim() || "light";
});

// 模型名段不含等级：等级由独立不收缩段渲染，模型名再长也截不掉等级
const selectedModelName = computed(() => {
  const found = itemById(props.modelValue);
  if (!found) return "";
  return formatApiConfigOptionLabel(
    { ...found, reasoningEffort: "" },
    t,
    { providerMaxCharacters: props.variant === "chip" ? 2 : undefined },
  );
});
// 悬浮标题与 triggerLabel 对齐：extraOptions 用自身文案，模型用完整「供应商/模型 · 等级」
const selectedModelTitle = computed(() => {
  const extraOption = props.extraOptions.find((option) => option.id === props.modelValue);
  if (extraOption) return extraOption.label;
  const found = itemById(props.modelValue);
  if (found) return formatApiConfigOptionLabel({ ...found, reasoningEffort: effortOf(found) }, t);
  return props.placeholder || props.modelValue;
});
// 等级段：空等级归一为 default，保证「· 默认」始终可见；extraOptions 无等级概念
const triggerEffort = computed(() => {
  if (props.extraOptions.some((option) => option.id === props.modelValue)) return "";
  const found = itemById(props.modelValue);
  if (!found) return "";
  return reasoningEffortDisplayLabel(effortOf(found), t);
});

const triggerLabel = computed(() => {
  const extraOption = props.extraOptions.find((option) => option.id === props.modelValue);
  if (extraOption) return extraOption.label;
  return selectedModelName.value || props.placeholder || props.modelValue;
});

/** 一级页「模型 ›」入口：取当前生效模型的显示口径 */
const effortPageModelName = computed(() => selectedModelName.value || props.placeholder || props.modelValue);

/**
 * 下拉只列模型：等级只在当前选中的那个模型下展开，其它模型保持单叶。
 * 选中的模型保留全部档位并默认展开（details 的 :open 由 isCurrentModel 决定）；
 * 未选中的组按与点击生效完全相同的规则预演（记忆档 → default → 最近档），
 * 保证它代表的档位就是点击后实际生效的档位，且不随当前选择漂移。
 */
const modelOnlyTree = computed(() => {
  const tree = buildApiConfigSelectionTree(props.apiProviders, props.capability, t);
  return tree.map((provider) => ({
    ...provider,
    models: provider.models.map((group) => {
      const orderedLeaves = [...group.leaves].sort((left, right) => {
        const ordered = sortReasoningEffortValues([effortOf(left.item), effortOf(right.item)]);
        return ordered.indexOf(effortOf(left.item)) - ordered.indexOf(effortOf(right.item));
      });
      if (orderedLeaves.length === 0) return { ...group, leaves: [] };
      const activeLeaf = orderedLeaves.find((leaf) => leaf.id === props.modelValue);
      // 选中的模型：整档列出来，供在模型下面直接换档
      if (activeLeaf) return { ...group, leaves: orderedLeaves };
      const indexEntry = groupIndex.value.get(orderedLeaves[0].id);
      const preview = indexEntry
        ? resolveModelEffortSelection(indexEntry.items, indexEntry.groupKey, orderedLeaves[0].id, getModelEffortMemory())
        : null;
      const previewLeaf = (preview && orderedLeaves.find((leaf) => leaf.id === preview.leafId)) || orderedLeaves[0];
      return { ...group, leaves: [previewLeaf] };
    }),
  }));
});

/** 当前选中模型所属分组的档位数量（<=1 时不展示思考等级调节页） */
const currentModelEffortCount = computed(() => {
  const entry = groupIndex.value.get(String(props.modelValue || "").trim());
  return entry?.items.length ?? 0;
});

async function switchPanelView(view: "model" | "effort") {
  if (panelView.value === view) return;
  const panel = panelRef.value;
  const reducedMotion = typeof window !== "undefined"
    && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  if (!panel || mobileTouchViewport.value || reducedMotion) {
    panelView.value = view;
    void refreshPosition();
    return;
  }
  if (heightAnimTimer) {
    clearTimeout(heightAnimTimer);
    heightAnimTimer = null;
  }
  const startHeight = panel.getBoundingClientRect().height;
  animatedHeight.value = null;
  panelView.value = view;
  await nextTick();
  await update();
  const targetHeight = panel.getBoundingClientRect().height;
  if (Math.abs(targetHeight - startHeight) < 2) {
    scrollAreaRef.value?.updateThumb();
    return;
  }
  animatedHeight.value = `${Math.round(startHeight)}px`;
  void panel.offsetHeight;
  animatedHeight.value = `${Math.round(targetHeight)}px`;
  heightAnimTimer = setTimeout(() => {
    animatedHeight.value = null;
    heightAnimTimer = null;
    void refreshPosition();
  }, 210);
}

function toggleDropdown() {
  if (props.disabled) return;
  if (!dropdownOpen.value) {
    resolveTeleportTarget();
    // 只有当前模型支持多档思考等级时才直接打开思考等级页；否则直接进模型列表
    panelView.value = currentModelEffortCount.value > 1 ? "effort" : "model";
  }
  dropdownOpen.value = !dropdownOpen.value;
}

function handleClickOutside(event: MouseEvent) {
  const target = event.target as Node | null;
  if (!target) return;
  if (triggerWrapRef.value?.contains(target)) return;
  if (panelRef.value?.contains(target)) return;
  dropdownOpen.value = false;
}

async function refreshPosition() {
  if (!dropdownOpen.value || mobileTouchViewport.value) return;
  await nextTick();
  await update();
  scrollAreaRef.value?.updateThumb();
}

watch(dropdownOpen, (open) => {
  if (open) {
    nextTick(() => {
      void refreshPosition();
      document.addEventListener("click", handleClickOutside);
    });
  } else {
    document.removeEventListener("click", handleClickOutside);
  }
});

onMounted(() => {
  syncMobileTouchViewport();
  window.addEventListener("resize", syncMobileTouchViewport);
});

onBeforeUnmount(() => {
  if (heightAnimTimer) {
    clearTimeout(heightAnimTimer);
    heightAnimTimer = null;
  }
  window.removeEventListener("resize", syncMobileTouchViewport);
  document.removeEventListener("click", handleClickOutside);
});

/** 二级页的强度滑杆：显式换档，不离开强度页，便于连续试档 */
function handleEffortSelect(id: string) {
  emit("update:modelValue", String(id || "").trim());
}

/**
 * 下拉选模型：点击的叶子按模型组解析实际生效等级
 * （记忆等级 → default → 最近档），并回写记忆。
 * 目标模型有多个等级时保持面板打开，方便接着在模型下面换档；单档位直接关闭。
 * placeholder / extraOptions 的值（不在模型列表内）原样透传。
 */
function handleSelect(id: string) {
  const nextId = String(id || "").trim();
  if (nextId === props.modelValue) {
    dropdownOpen.value = false;
    return;
  }
  const requestedEntry = nextId ? groupIndex.value.get(nextId) : undefined;
  let effectiveId = nextId;
  let keepOpen = false;
  if (requestedEntry) {
    const current = itemById(props.modelValue);
    const currentEntry = current ? groupIndex.value.get(String(current.id)) : undefined;
    if (!currentEntry || currentEntry.groupKey !== requestedEntry.groupKey) {
      const resolution = resolveModelEffortSelection(
        requestedEntry.items,
        requestedEntry.groupKey,
        nextId,
        getModelEffortMemory(),
      );
      if (resolution) {
        effectiveId = resolution.leafId;
        rememberModelEffort(resolution.groupKey, resolution.effort);
        // 目标模型有多个等级时保持打开，方便接着在底部调档
        keepOpen = requestedEntry.items.length > 1;
      }
    } else {
      // 同模型组重选：视为确认当前选择，刷新记忆
      rememberModelEffort(requestedEntry.groupKey, effortOf(itemById(nextId)));
    }
  }
  dropdownOpen.value = keepOpen;
  // 先回写选中值，父组件同步后面板底部等级条完成渲染，refreshPosition
  // 的 nextTick 才能测到最终尺寸
  emit("update:modelValue", effectiveId);
  if (keepOpen) {
    void switchPanelView("effort");
  }
}
</script>

<style scoped>
/* 面板高度/宽度变化时，新内容轻量淡入 */
.ecall-picker-content {
  animation: ecall-picker-content-fade 0.16s ease-out;
}
@keyframes ecall-picker-content-fade {
  from {
    opacity: 0;
  }
  to {
    opacity: 1;
  }
}

/* 底部抽屉：打开上滑、收起下滑；遮罩淡入淡出。桌面浮层使用全局 ecall-dropdown 淡入淡出 */
.ecall-drawer-enter-active {
  animation: ecall-model-drawer-up 0.22s ease-out;
}
.ecall-drawer-leave-active {
  animation: ecall-model-drawer-down 0.18s ease-in forwards;
}
@keyframes ecall-model-drawer-up {
  from {
    transform: translateY(100%);
  }
  to {
    transform: translateY(0);
  }
}
@keyframes ecall-model-drawer-down {
  from {
    transform: translateY(0);
  }
  to {
    transform: translateY(100%);
  }
}
.ecall-drawer-mask-enter-active,
.ecall-drawer-mask-leave-active {
  transition: opacity 0.2s ease;
}
.ecall-drawer-mask-enter-from,
.ecall-drawer-mask-leave-to {
  opacity: 0;
}
@media (prefers-reduced-motion: reduce) {
  .ecall-picker-content {
    animation: none;
  }
  .ecall-drawer-enter-active,
  .ecall-drawer-leave-active {
    animation: none;
  }
  .ecall-drawer-mask-enter-active,
  .ecall-drawer-mask-leave-active {
    transition: none;
  }
}
</style>
