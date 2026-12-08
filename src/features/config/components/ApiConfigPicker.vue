<template>
  <div ref="triggerWrapRef" class="relative min-w-0 max-w-[90vw]" v-bind="$attrs">
    <button
      ref="triggerButtonRef"
      type="button"
      :class="variant === 'field'
        ? ['select select-bordered bg-none flex w-full items-center justify-between gap-2 pr-3 text-left', size === 'sm' ? 'select-sm' : '']
        : 'btn btn-sm h-8 min-h-8 w-full min-w-0 justify-start rounded-md text-left border-0 bg-transparent text-base-content shadow-none hover:bg-base-300'"
      :disabled="triggerDisabled"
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
      <span v-if="triggerEffort" class="ml-1 shrink-0 whitespace-nowrap">· {{ triggerEffort }}</span>
      <AppIcon
        name="chevron-down"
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
          : 'rounded-2xl transition-[height] duration-200 ease-out motion-reduce:transition-none'"
        :data-theme="teleportTheme"
        :style="mobileTouchViewport ? undefined : panelStyle"
        @click.stop
      >
        <!-- 单层模型列表（默认只展示当前供应商并带上下展开箭头；滚动、点击箭头或搜索后展开全部供应商到最大高） + 底部思考等级条 -->
        <div
          class="flex min-h-0 flex-1 flex-col overflow-hidden"
          :class="mobileTouchViewport ? 'max-h-[65vh]' : ''"
        >
          <div v-if="showSearchBar" class="shrink-0 border-b border-base-300/40 px-2.5 py-2">
            <label class="input input-bordered input-xs flex h-7 w-full items-center gap-1.5">
              <AppIcon name="search" class="size-3.5 shrink-0 opacity-50" />
              <input
                v-model="searchQuery"
                type="text"
                class="min-w-0 flex-1 bg-transparent text-xs outline-none"
                :placeholder="t('config.api.searchModel')"
                @keydown.esc.stop.prevent="searchQuery ? (searchQuery = '') : (dropdownOpen = false)"
              />
              <button
                v-if="searchQuery"
                type="button"
                class="btn btn-ghost btn-xs btn-circle h-4 min-h-4 w-4 p-0 opacity-60 hover:opacity-100"
                :aria-label="t('common.close')"
                @click="searchQuery = ''"
              >
                <AppIcon name="close" class="size-3" />
              </button>
            </label>
          </div>
          <button
            v-if="hasPrevProviderInCompact"
            type="button"
            class="flex h-5 w-full shrink-0 items-center justify-center text-base-content/45 transition-colors hover:bg-base-200/70 hover:text-base-content/80"
            data-picker-expand-prev
            @click="expandToAllTier"
          >
            <AppIcon name="chevron-down" class="size-3.5 rotate-180" />
          </button>
          <div
            class="flex min-h-0 flex-1 flex-col overflow-hidden"
            @wheel="expandToAllTier"
            @touchmove="expandToAllTier"
            @scroll.capture="expandToAllTier"
          >
            <OverlayScrollArea
              ref="scrollAreaRef"
              class="flex min-h-0 flex-1 flex-col overflow-hidden"
              scroller-class="min-h-0 flex-1"
            >
              <ApiConfigSelectionMenu
                :tree="displayedTree"
                :selected-id="modelValue"
                :extra-options="extraOptions"
                :placeholder="placeholder"
                :expand-all="Boolean(trimmedSearchQuery)"
                @select="handleSelect"
              />
            </OverlayScrollArea>
          </div>
          <button
            v-if="hasNextProviderInCompact"
            type="button"
            class="flex h-5 w-full shrink-0 items-center justify-center text-base-content/45 transition-colors hover:bg-base-200/70 hover:text-base-content/80"
            data-picker-expand-next
            @click="expandToAllTier"
          >
            <AppIcon name="chevron-down" class="size-3.5" />
          </button>
          <div v-if="currentModelEffortCount > 1" class="shrink-0 border-t border-base-300/40 px-3 pb-2.5 pt-2">
            <div class="mb-2 grid min-h-6 grid-cols-[1fr_auto_1fr] items-center gap-2 px-0.5 text-xs">
              <span class="justify-self-start text-base-content/50">{{ t("config.api.reasoningEffort") }}</span>
              <span class="justify-self-center text-sm font-semibold leading-5 text-primary">{{ triggerEffort }}</span>
              <button
                ref="effortHintButtonRef"
                type="button"
                class="justify-self-end inline-flex cursor-help items-center text-base-content/45 transition-colors hover:text-base-content/80"
                :aria-label="t('config.api.reasoningEffortHint')"
                @mouseenter="openEffortHint"
                @mouseleave="effortHintOpen = false"
                @focus="openEffortHint"
                @blur="effortHintOpen = false"
                @click.stop="toggleEffortHint"
              >
                <AppIcon name="help-circle" class="size-3.5" />
              </button>
            </div>
            <ChatModelEffortAdjuster
              :options="selectionItems"
              :selected-id="modelValue"
              @select="handleEffortSelect"
            />
          </div>
        </div>
      </div>
    </Transition>
    <div
      v-if="dropdownOpen && !disabled && effortHintOpen"
      class="pointer-events-none fixed z-[1250] max-w-56 rounded-lg border border-base-300 bg-base-100 px-2.5 py-1.5 text-xs leading-relaxed text-base-content shadow-lg"
      :data-theme="teleportTheme"
      :style="effortHintStyle"
      role="tooltip"
    >
      {{ t("config.api.reasoningEffortHint") }}
    </div>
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
const expandedAllProviders = ref(false);
const searchQuery = ref("");
const effortHintOpen = ref(false);
const effortHintStyle = ref<Record<string, string>>({});
const effortHintButtonRef = ref<HTMLButtonElement | null>(null);
const animatedHeight = ref<string | null>(null);
let heightAnimTimer: ReturnType<typeof setTimeout> | null = null;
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

/** 宽度只受可用空间约束：至少与触发器同宽，理想 20rem；第二档展开到最大可用高度 */
const panelStyle = computed<Record<string, string>>(() => ({
  ...floatingStyles.value,
  width: "max(var(--picker-anchor-width), min(20rem, var(--picker-available-width)))",
  maxWidth: "var(--picker-available-width)",
  maxHeight: "min(28rem, var(--picker-available-height))",
  minHeight: "min(6rem, calc(100vh - 1.5rem))",
  ...(animatedHeight.value
    ? { height: animatedHeight.value }
    : !isCompactTier.value && hasOtherProviders.value
      ? { height: "min(28rem, var(--picker-available-height))" }
      : {}),
}));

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

const triggerDisabled = computed(
  () => props.disabled || (normalizedOptions.value.length === 0 && props.extraOptions.length === 0 && !props.placeholder),
);

const currentModelEffortCount = computed(() => {
  const entry = groupIndex.value.get(String(props.modelValue || "").trim());
  return entry?.items.length ?? 0;
});

/**
 * 下拉只列模型（供应商 → 模型两层）：每个模型组折叠成代表叶。
 * 选中组保留全部档位（方便 isModelSelected 高亮）；未选中组按记忆规则预演默认档位。
 */
const modelTree = computed(() => {
  const tree = buildApiConfigSelectionTree(props.apiProviders, props.capability, t);
  return tree.map((provider) => ({
    ...provider,
    models: provider.models.map((group) => {
      const orderedLeaves = [...group.leaves].sort((left, right) => {
        const ordered = sortReasoningEffortValues([effortOf(left.item), effortOf(right.item)]);
        return ordered.indexOf(effortOf(left.item)) - ordered.indexOf(effortOf(right.item));
      });
      if (orderedLeaves.length === 0) return { ...group, leaves: [], hasMultipleEfforts: false };
      const hasMultipleEfforts = orderedLeaves.length > 1;
      const activeLeaf = orderedLeaves.find((leaf) => leaf.id === props.modelValue);
      if (activeLeaf) return { ...group, leaves: orderedLeaves, hasMultipleEfforts };
      const indexEntry = groupIndex.value.get(orderedLeaves[0].id);
      const preview = indexEntry
        ? resolveModelEffortSelection(indexEntry.items, indexEntry.groupKey, orderedLeaves[0].id, getModelEffortMemory())
        : null;
      const previewLeaf = (preview && orderedLeaves.find((leaf) => leaf.id === preview.leafId)) || orderedLeaves[0];
      return { ...group, leaves: [previewLeaf], hasMultipleEfforts };
    }),
  }));
});

/** 按搜索词过滤模型树：匹配供应商名或模型名 */
const trimmedSearchQuery = computed(() => searchQuery.value.trim().toLowerCase());

const currentProviderIndex = computed(() => {
  const selected = String(props.modelValue || "").trim();
  if (!selected) return -1;
  return modelTree.value.findIndex((provider) =>
    provider.models.some((model) => model.leaves.some((leaf) => leaf.id === selected)),
  );
});

const currentProvider = computed(() =>
  currentProviderIndex.value >= 0 ? modelTree.value[currentProviderIndex.value] : null,
);

const hasOtherProviders = computed(() => Boolean(currentProvider.value) && modelTree.value.length > 1);

const isCompactTier = computed(
  () => hasOtherProviders.value && !expandedAllProviders.value && !trimmedSearchQuery.value,
);

const totalModelCount = computed(() =>
  modelTree.value.reduce((sum, provider) => sum + provider.models.length, 0),
);

const showSearchBar = computed(() => totalModelCount.value > 10 && !isCompactTier.value);

const hasPrevProviderInCompact = computed(() => isCompactTier.value && currentProviderIndex.value > 0);
const hasNextProviderInCompact = computed(
  () => isCompactTier.value && currentProviderIndex.value >= 0 && currentProviderIndex.value < modelTree.value.length - 1,
);

const filteredTree = computed(() => {
  const q = trimmedSearchQuery.value;
  if (!q) return modelTree.value;
  return modelTree.value
    .map((provider) => {
      if (provider.name.toLowerCase().includes(q)) return provider;
      // 备注名与模型键都要能搜到：备注名只是展示层（`Qwen4-Max`），用户手里拿到的
      // 往往是模型键（`qmodel_latest`）；只匹配备注名的话，记住键名的人搜索会得到空列表。
      const models = provider.models.filter(
        (model) => model.name.toLowerCase().includes(q)
          || model.leaves.some((leaf) => [leaf.item.model, leaf.item.name]
            .some((text) => String(text || "").toLowerCase().includes(q))),
      );
      return models.length > 0 ? { ...provider, models } : null;
    })
    .filter((provider): provider is NonNullable<typeof provider> => provider !== null);
});

const displayedTree = computed(() => {
  if (isCompactTier.value && currentProvider.value) return [currentProvider.value];
  return filteredTree.value;
});

async function expandToAllTier() {
  if (expandedAllProviders.value || !hasOtherProviders.value) return;
  const panel = panelRef.value;
  const reducedMotion = typeof window !== "undefined"
    && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  if (!panel || mobileTouchViewport.value || reducedMotion) {
    expandedAllProviders.value = true;
    void refreshPosition();
    return;
  }
  if (heightAnimTimer) {
    clearTimeout(heightAnimTimer);
    heightAnimTimer = null;
  }
  const startHeight = panel.getBoundingClientRect().height;
  // 先把高度钉在当前紧凑高度，再切到第二档，避免在 nextTick/update 期间先瞬跳到 28rem
  animatedHeight.value = `${Math.round(startHeight)}px`;
  expandedAllProviders.value = true;
  await nextTick();
  const maxCssHeight = parseFloat(getComputedStyle(panel).maxHeight);
  const targetHeight = Number.isFinite(maxCssHeight) && maxCssHeight > 0 ? maxCssHeight : startHeight;
  if (Math.abs(targetHeight - startHeight) < 2) {
    animatedHeight.value = null;
    void refreshPosition();
    return;
  }
  void panel.offsetHeight;
  requestAnimationFrame(() => {
    if (!expandedAllProviders.value || !dropdownOpen.value) return;
    animatedHeight.value = `${Math.round(targetHeight)}px`;
    void update();
  });
  heightAnimTimer = setTimeout(() => {
    animatedHeight.value = null;
    heightAnimTimer = null;
    void refreshPosition();
  }, 220);
}

watch(trimmedSearchQuery, (q) => {
  if (q && !expandedAllProviders.value) {
    void expandToAllTier();
  }
});

function openEffortHint() {
  const btn = effortHintButtonRef.value;
  if (!btn) return;
  const rect = btn.getBoundingClientRect();
  effortHintStyle.value = {
    right: `${Math.max(8, window.innerWidth - rect.right)}px`,
    bottom: `${Math.max(8, window.innerHeight - rect.top + 6)}px`,
  };
  effortHintOpen.value = true;
}

function toggleEffortHint() {
  if (effortHintOpen.value) {
    effortHintOpen.value = false;
  } else {
    openEffortHint();
  }
}

function toggleDropdown() {
  if (triggerDisabled.value) return;
  if (!dropdownOpen.value) {
    resolveTeleportTarget();
    searchQuery.value = "";
    expandedAllProviders.value = false;
    animatedHeight.value = null;
  }
  effortHintOpen.value = false;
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
    effortHintOpen.value = false;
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

function handleEffortSelect(id: string) {
  emit("update:modelValue", String(id || "").trim());
}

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
        // 切到多档位模型时保持浮层打开，方便紧接着在底部选一次思考等级
        keepOpen = requestedEntry.items.length > 1;
      }
    } else {
      rememberModelEffort(requestedEntry.groupKey, effortOf(itemById(nextId)));
    }
  }
  dropdownOpen.value = keepOpen;
  emit("update:modelValue", effectiveId);
}
</script>

<style scoped>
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
