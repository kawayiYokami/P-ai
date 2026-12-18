<template>
  <div class="flex shrink-0 items-center gap-2 border-b border-base-300 bg-base-200 p-2 [--radius-field:0.5rem]">
    <div v-if="$slots.leading" class="flex shrink-0 items-center">
      <slot name="leading" />
    </div>

    <div ref="tabListHostRef" class="min-w-0 flex-1 overflow-hidden">
      <div
        role="tablist"
        class="flex w-full min-w-0 items-center overflow-hidden"
        :class="fileVariant ? 'gap-1' : 'gap-0.5'"
        :aria-label="ariaLabel"
      >
        <!-- 可见标签页列表：均分可用宽度，但每个不低于 minTabWidth（和溢出计算同一个值），
             宽度不够的标签进数字框，不会把数字框挤出容器。
             标签区 host 只放标签；两个固定按钮在 host 外的独立容器里，量宽时再扣它的实际宽度。 -->
        <div
          v-for="tab in visibleTabs"
          :key="tab.key"
          class="group relative flex flex-1 basis-0"
          :style="{ minWidth: `${effectiveMinTabWidth}px` }"
          :class="[
            fileVariant ? 'max-w-44 rounded-lg' : 'max-w-40',
            tab.disabled ? 'pointer-events-none opacity-45' : 'cursor-pointer',
            fileVariant && tab.key === activeKey ? 'bg-base-300' : '',
            fileVariant && tab.key !== activeKey ? 'hover:bg-base-300/60' : '',
          ]"
          :title="tab.title || tab.label"
          @auxclick="handleTabAuxClick(tab, $event)"
          @contextmenu="handleTabContextMenu(tab, $event)"
          @pointerdown="startLongPress(tab, $event)"
          @pointermove="trackLongPressMove"
          @pointerup="clearLongPress"
          @pointercancel="clearLongPress"
        >
          <button
            type="button"
            role="tab"
            class="min-w-0 flex-nowrap"
            :class="[
              fileVariant
                ? 'flex h-auto flex-1 cursor-pointer items-center justify-start gap-1.5 rounded-lg bg-transparent px-2 py-1 text-left'
                : 'btn btn-ghost btn-md w-full',
              !fileVariant && tab.key === activeKey ? 'bg-base-300 text-base-content' : '',
              fileVariant && tab.key === activeKey ? 'text-base-content' : '',
              fileVariant && tab.key !== activeKey ? 'text-base-content/65 hover:text-base-content' : '',
              !fileVariant && (tab.iconSrc || tab.icon) ? 'gap-1.5' : '',
              // 一律左对齐：图标与标题贴左，右侧那段空位留给运行态转圈，
              // 居中会让标题随文字长短左右漂，同一排的几个 tab 也对不齐
              !fileVariant ? (shouldReserveCloseSpace(tab) ? 'justify-start pr-8' : 'justify-start') : '',
            ]"
            :aria-selected="tab.key === activeKey"
            @click.stop="selectTab(tab)"
          >
            <template v-if="fileVariant">
              <span class="relative flex size-4 shrink-0 items-center justify-center">
                <img
                  v-if="tab.iconSrc"
                  :src="tab.iconSrc"
                  alt=""
                  class="panel-tab-strip-icon absolute size-4 object-contain transition-opacity scale-125"
                  :class="(tab.closeable && !tab.disabled) ? 'group-hover:opacity-0' : ''"
                />
                <AppIcon
                  v-else-if="tab.icon"
                  :name="tab.icon"
                  class="absolute size-4 transition-opacity scale-125"
                  :class="(tab.closeable && !tab.disabled) ? 'group-hover:opacity-0' : ''"
                  aria-hidden="true"
                />
                <span
                  v-if="tab.closeable && !tab.disabled"
                  role="button"
                  class="absolute inset-0 flex cursor-pointer items-center justify-center opacity-0 transition-opacity group-hover:opacity-100"
                  :title="closeTitle"
                  @click.stop="closeTab(tab)"
                >
                  <AppIcon name="close" class="size-3" />
                </span>
              </span>
            </template>
            <template v-else>
              <span v-if="tab.iconSrc || tab.icon" class="relative flex size-4 shrink-0 items-center justify-center">
                <img
                  v-if="tab.iconSrc"
                  :src="tab.iconSrc"
                  alt=""
                  class="panel-tab-strip-icon absolute size-4 rounded-full object-cover transition-opacity scale-125"
                  :class="overlayCloseEnabled(tab) ? 'group-hover:opacity-0' : ''"
                />
                <AppIcon
                  v-else-if="tab.icon"
                  :name="tab.icon"
                  class="absolute size-4 transition-opacity scale-125"
                  :class="overlayCloseEnabled(tab) ? 'group-hover:opacity-0' : ''"
                  aria-hidden="true"
                />
                <!-- 关闭按钮和图标占同一格：悬停时图标淡出、关闭浮上来，跟文件标签同一套手感 -->
                <span
                  v-if="overlayCloseEnabled(tab)"
                  role="button"
                  class="absolute inset-0 flex cursor-pointer items-center justify-center opacity-0 transition-opacity group-hover:opacity-100"
                  :title="closeTitle"
                  @click.stop="closeTab(tab)"
                >
                  <AppIcon name="close" class="size-3" />
                </span>
              </span>
            </template>
            <!-- 会话状态圆点：与徽章/标签并列，不占标题的截断预算。类名由领域侧整套给出（几何+描边+填充），这里不猜 -->
            <span
              v-if="!fileVariant && tab.statusDotClass"
              :class="tab.statusDotClass"
              :title="tab.statusTitle"
              :aria-label="tab.statusTitle"
              role="img"
            ></span>
            <span
              v-if="!fileVariant && tab.badge"
              class="badge badge-xs shrink-0 border-base-300 bg-base-100"
            >{{ tab.badge }}</span>
            <span class="min-w-0 overflow-hidden whitespace-nowrap font-medium" :class="fileVariant ? 'file-tab-label-fade pai-fade-right' : 'truncate'">{{ tab.label }}</span>
            <!-- 忙碌态：他在跑就把圈转起来。靠标签端部固定一格，标题再长也只截标题，不挤这一格 -->
            <AppLoading
              v-if="!fileVariant && tab.busy"
              size="xs"
              class="ml-auto shrink-0 text-base-content/60"
            />
          </button>
          <button
            v-if="!fileVariant && tab.closeable && !overlayCloseEnabled(tab) && shouldShowCloseButton(tab)"
            type="button"
            class="btn btn-ghost btn-xs btn-circle absolute right-1 top-1/2 h-6 w-6 min-h-6 -translate-y-1/2 border border-base-300 bg-base-100 px-0"
            :class="tab.key === activeKey
              ? 'opacity-100'
              : 'pointer-events-none opacity-0 transition-opacity hover:opacity-100 focus:pointer-events-auto focus:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100'"
            :title="closeTitle"
            @click.stop="closeTab(tab)"
          >
            <AppIcon name="close" class="size-3" />
          </button>
        </div>

      </div>
    </div>

    <div
      v-if="hasOverflow || persistentMoreCount !== undefined || $slots.tabTrailing"
      ref="fixedControlsRef"
      class="flex shrink-0 items-center gap-1"
      data-panel-fixed-controls
    >
      <!-- 溢出：数字框点开（或悬停展开）项目统一的下拉菜单，毛玻璃、定位、点外部关闭、开合动画都由 PaiDropdown 提供 -->
      <div v-if="hasOverflow || persistentMoreCount !== undefined" class="flex shrink-0 items-center">
        <PaiDropdown
          v-model="overflowPanelOpen"
          :open-on-hover="openMoreOnHover"
          teleport
          :match-trigger-width="false"
          placement="bottom"
          :max-height="overflowMenuMaxHeight"
          :panel-class="overflowPanelClass"
        >
          <template #trigger="{ toggle }">
            <button
              type="button"
              class="btn btn-ghost btn-xs h-6 min-h-6 min-w-6 border-2 border-base-content/80 px-1 text-xs font-semibold tabular-nums leading-none transition-colors"
              :class="[
                overflowPanelOpen ? 'bg-base-300 text-base-content' : 'text-base-content/75 hover:bg-base-300/60 hover:text-base-content',
                activeInOverflow ? 'bg-base-100/80 shadow-xs ring-1 ring-base-content/15' : '',
              ]"
              :title="overflowButtonTitle"
              @click.stop="toggle"
            >
              {{ moreButtonCount }}
            </button>
          </template>

          <div class="flex max-h-[inherit] flex-col overflow-hidden">
            <OverlayScrollArea class="flex min-h-0 flex-1 flex-col" scroller-class="min-h-0 flex-1 p-2">
              <!-- 调用方可接管菜单内容（如队员栏展开完整名册）；未接管时仍是隐藏标签列表 -->
              <slot v-if="$slots.overflowContent" name="overflowContent" :close-panel="closeOverflowPanel" />
              <template v-else>
                <!-- 列表形态：一行一项（头像 + 名字），一屏能看清明显更多的溢出标签 -->
                <div class="flex flex-col gap-0.5">
                  <PanelTabOverflowRow
                    v-for="tab in overflowTabs"
                    :key="tab.key"
                    :tab="tab"
                    :active="tab.key === activeKey"
                    :close-title="closeTitle"
                    :file-variant="fileVariant"
                    @select="handleOverflowRowSelect"
                    @close="handleOverflowRowClose"
                    @contextmenu="handleTabContextMenu"
                  />
                </div>
              </template>
            </OverlayScrollArea>
          </div>
        </PaiDropdown>
      </div>

      <slot v-if="$slots.tabTrailing" name="tabTrailing" />
    </div>

    <div v-if="$slots.actions" class="flex shrink-0 items-center gap-1">
      <slot name="actions" />
    </div>

    <!-- 右键上下文菜单 -->
    <div
      v-if="closeMenu"
      class="fixed z-80 menu rounded-box border border-base-300 bg-base-100 p-1 shadow-xl"
      :style="{ left: `${closeMenu.x}px`, top: `${closeMenu.y}px` }"
      @pointerdown.stop
      @contextmenu.prevent.stop
    >
      <template v-if="contextMenuItems.length > 0">
        <button
          v-for="item in contextMenuItems"
          :key="item.label"
          type="button"
          class="btn btn-ghost btn-md justify-start"
          @click.stop="runContextMenuItem(item)"
        >
          <span aria-hidden="true" class="inline-block size-4 shrink-0"></span>
          <span>{{ item.label }}</span>
        </button>
        <div v-if="currentCloseMenuTab?.closeable" class="my-1 border-t border-base-300"></div>
      </template>
      <button type="button" class="btn btn-ghost btn-md justify-start" @click.stop="closeMenuTab">
        <AppIcon name="close" class="size-4" />
        <span>{{ closeTitle }}</span>
      </button>
      <button
        v-if="closeMenuCanCloseLeft"
        type="button"
        class="btn btn-ghost btn-md justify-start"
        @click.stop="closeMenuTabsToLeft"
      >
        <span aria-hidden="true" class="inline-block size-4 shrink-0"></span>
        <span>{{ closeLeftTitle }}</span>
      </button>
      <button
        v-if="closeMenuCanCloseRight"
        type="button"
        class="btn btn-ghost btn-md justify-start"
        @click.stop="closeMenuTabsToRight"
      >
        <span aria-hidden="true" class="inline-block size-4 shrink-0"></span>
        <span>{{ closeRightTitle }}</span>
      </button>
      <button
        v-if="closeMenuCanCloseOthers"
        type="button"
        class="btn btn-ghost btn-md justify-start"
        @click.stop="closeMenuOtherTabs"
      >
        <span aria-hidden="true" class="inline-block size-4 shrink-0"></span>
        <span>{{ closeOthersTitle }}</span>
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, toRef, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "./AppIcon.vue";
import AppLoading from "./AppLoading.vue";
import PaiDropdown from "./PaiDropdown.vue";
import OverlayScrollArea from "./OverlayScrollArea.vue";
import PanelTabOverflowRow from "./PanelTabOverflowRow.vue";
import { usePanelTabOverflow } from "../composables/use-panel-tab-overflow";
import type {
  PanelTabStripContextMenuItem,
  PanelTabStripItem,
  PanelTabStripVariant,
} from "./panel-tab-strip.types";

export type {
  PanelTabStripContextMenuItem,
  PanelTabStripItem,
  PanelTabStripVariant,
};

const CLOSE_BUTTON_MIN_TAB_WIDTH = 72;

const props = withDefaults(defineProps<{
  tabs: PanelTabStripItem[];
  activeKey?: string;
  ariaLabel?: string;
  closeTitle?: string;
  closeLeftTitle?: string;
  closeRightTitle?: string;
  closeOthersTitle?: string;
  contextMenuItems?: PanelTabStripContextMenuItem[];
  variant?: PanelTabStripVariant;
  /** 单个卡片最小宽度保护（防止过分挤压），默认 default: 120px, file: 108px */
  minTabWidth?: number;
  /** 更多按钮下拉菜单是否悬停触发，默认 true */
  openMoreOnHover?: boolean;
  /** 常驻更多按钮：无标签溢出也显示（造型沿用数字框），并显示给定数字；缺省只在溢出时出现 */
  persistentMoreCount?: number;
  /** 溢出菜单面板类名，默认保持窄标签列表；队员栏可放宽以容纳头像与议题 */
  overflowPanelClass?: string;
}>(), {
  activeKey: "",
  ariaLabel: "",
  closeTitle: "",
  closeLeftTitle: "",
  closeRightTitle: "",
  closeOthersTitle: "",
  contextMenuItems: () => [],
  variant: "default",
  minTabWidth: undefined,
  openMoreOnHover: true,
  overflowPanelClass: "overflow-menu-panel w-52 max-w-[calc(100vw-1rem)]",
});

const emit = defineEmits<{
  (e: "selectTab", key: string): void;
  (e: "closeTab", key: string): void;
  (e: "closeTabsToLeft", key: string): void;
  (e: "closeTabsToRight", key: string): void;
  (e: "closeOtherTabs", key: string): void;
}>();

const { t } = useI18n();

const tabListHostRef = ref<HTMLElement | null>(null);
const hostWidth = ref(0);
/**
 * 溢出下拉菜单：点数字框后在它下方展开，尺寸、定位、点外部关闭、开合动画都交给
 * 项目统一的 PaiDropdown（毛玻璃 + rounded-box + shadow-xl）。
 * 这里只管菜单里放什么，以及菜单能长多高。
 */
const overflowPanelOpen = ref(false);
/** 菜单高度上限：PaiDropdown 会再按视口剩余空间收敛，所以这里给宽一点即可 */
const overflowMenuMaxHeight = 760;
const closeMenu = ref<{ key: string; x: number; y: number } | null>(null);
let longPressTimer: ReturnType<typeof setTimeout> | null = null;
let longPressStart: { key: string; x: number; y: number } | null = null;
let suppressNextSelectKey = "";
let hostResizeObserver: ResizeObserver | null = null;

const fileVariant = computed(() => props.variant === "file");

const effectiveMinTabWidth = computed(() => {
  if (typeof props.minTabWidth === "number" && props.minTabWidth > 0) {
    return props.minTabWidth;
  }
  return fileVariant.value ? 108 : 120;
});

// ==================== 自适应溢出计算 ====================
const fixedControlsRef = ref<HTMLElement | null>(null);
const fixedControlsWidth = ref(0);

const { visibleTabs, overflowTabs, hasOverflow, activeInOverflow } = usePanelTabOverflow({
  tabs: toRef(props, "tabs"),
  activeKey: toRef(props, "activeKey"),
  // hostWidth 只量标签区；固定容器宽只决定「溢出按钮是否已预留」。
  // overflowButtonWidth 仍按按钮自身宽传入：无溢出时标签可吃满 host，
  // 进入溢出态后再从同一 host 里扣按钮宽，避免固定容器反向挤掉刚算出的可见标签数。
  containerWidth: hostWidth,
  minTabWidth: effectiveMinTabWidth,
  overflowButtonWidth: 32,
  gap: computed(() => (fileVariant.value ? 4 : 2)),
});

const moreButtonCount = computed(() => props.persistentMoreCount ?? overflowTabs.value.length);
const overflowButtonTitle = computed(() => {
  if (props.persistentMoreCount !== undefined) {
    return `${t("chat.teamMember.listHint")} (${props.persistentMoreCount})`;
  }
  return `${t("chat.moreTabs")} (${overflowTabs.value.length})`;
});

const estimatedTabWidth = computed(() => {
  const tabCount = Math.max(visibleTabs.value.length, 1);
  const available = Math.max(hostWidth.value, 0);
  if (available <= 0) return 160;
  return Math.min(160, available / tabCount);
});

const compactInactiveClose = computed(() => estimatedTabWidth.value < CLOSE_BUTTON_MIN_TAB_WIDTH);

/**
 * 关闭按钮是否与图标叠在同一格。
 * 有图标的标签（追问、队员）照文件标签的做法叠上去；没图标的仍留在标签右端，
 * 免得关闭入口失去落点。队员标签 closeable 为 false，这里自然不参与。
 */
function overlayCloseEnabled(tab: PanelTabStripItem) {
  if (fileVariant.value) return false;
  if (!tab.closeable || tab.disabled) return false;
  return Boolean(tab.icon || tab.iconSrc);
}

function shouldShowCloseButton(tab: PanelTabStripItem) {
  if (!tab.closeable || tab.disabled) return false;
  if (tab.key === props.activeKey) return true;
  return !compactInactiveClose.value;
}

function shouldReserveCloseSpace(tab: PanelTabStripItem) {
  return shouldShowCloseButton(tab) && !overlayCloseEnabled(tab);
}

function selectTab(tab: PanelTabStripItem) {
  if (tab.disabled) return;
  if (suppressNextSelectKey === tab.key) {
    suppressNextSelectKey = "";
    return;
  }
  closeMenu.value = null;
  emit("selectTab", tab.key);
}

function selectOverflowTab(tab: PanelTabStripItem) {
  overflowPanelOpen.value = false;
  selectTab(tab);
}

/** 自定义溢出内容选中后收起菜单 */
function closeOverflowPanel() {
  overflowPanelOpen.value = false;
}

/** 溢出行只带 key 回来，这里按 key 找回标签再走原来的选中/关闭逻辑 */
function handleOverflowRowSelect(key: string) {
  const tab = overflowTabs.value.find((item) => item.key === key);
  if (tab) selectOverflowTab(tab);
}

function handleOverflowRowClose(key: string) {
  const tab = overflowTabs.value.find((item) => item.key === key);
  if (tab) closeOverflowTab(tab);
}

function closeTab(tab: PanelTabStripItem) {
  if (tab.disabled || !tab.closeable) return;
  closeMenu.value = null;
  emit("closeTab", tab.key);
}

function closeOverflowTab(tab: PanelTabStripItem) {
  closeTab(tab);
  if (overflowTabs.value.length <= 1) {
    overflowPanelOpen.value = false;
  }
}

function handleTabAuxClick(tab: PanelTabStripItem, event: MouseEvent) {
  if (event.button !== 1) return;
  event.preventDefault();
  closeTab(tab);
}

function runContextMenuItem(item: PanelTabStripContextMenuItem) {
  const tab = currentCloseMenuTab.value;
  closeMenu.value = null;
  if (!tab) return;
  item.onClick(tab.key);
}

function clearLongPress() {
  if (longPressTimer) {
    clearTimeout(longPressTimer);
    longPressTimer = null;
  }
  longPressStart = null;
}

function syncHostWidth() {
  hostWidth.value = tabListHostRef.value?.clientWidth ?? 0;
  fixedControlsWidth.value = fixedControlsRef.value?.getBoundingClientRect().width ?? 0;
}

function observeTabListHost() {
  hostResizeObserver?.disconnect();
  hostResizeObserver = null;
  const host = tabListHostRef.value;
  if (!host) {
    hostWidth.value = 0;
    return;
  }
  syncHostWidth();
  if (typeof ResizeObserver === "undefined") return;
  hostResizeObserver = new ResizeObserver(() => {
    syncHostWidth();
  });
  hostResizeObserver.observe(host);
  if (fixedControlsRef.value) hostResizeObserver.observe(fixedControlsRef.value);
}

function menuPosition(x: number, y: number) {
  const menuWidth = 208;
  const menuItemCount = props.contextMenuItems.length
    + (currentCloseMenuTab.value?.closeable ? 1 : 0)
    + Number(closeMenuCanCloseLeft.value)
    + Number(closeMenuCanCloseRight.value)
    + Number(closeMenuCanCloseOthers.value);
  const menuHeight = 16 + menuItemCount * 40 + (props.contextMenuItems.length > 0 && currentCloseMenuTab.value?.closeable ? 9 : 0);
  const padding = 8;
  return {
    x: Math.min(Math.max(padding, x), Math.max(padding, window.innerWidth - menuWidth - padding)),
    y: Math.min(Math.max(padding, y), Math.max(padding, window.innerHeight - menuHeight - padding)),
  };
}

function openCloseMenu(tab: PanelTabStripItem, x: number, y: number) {
  if (tab.disabled || !tab.closeable) return;
  const position = menuPosition(x, y);
  closeMenu.value = { key: tab.key, ...position };
}

function handleTabContextMenu(tab: PanelTabStripItem, event: MouseEvent) {
  if (tab.disabled || !tab.closeable) return;
  event.preventDefault();
  event.stopPropagation();
  openCloseMenu(tab, event.clientX, event.clientY);
}

function startLongPress(tab: PanelTabStripItem, event: PointerEvent) {
  if (tab.disabled || !tab.closeable || event.pointerType === "mouse") return;
  clearLongPress();
  longPressStart = { key: tab.key, x: event.clientX, y: event.clientY };
  longPressTimer = setTimeout(() => {
    if (!longPressStart || longPressStart.key !== tab.key) return;
    suppressNextSelectKey = tab.key;
    openCloseMenu(tab, longPressStart.x, longPressStart.y);
    clearLongPress();
  }, 560);
}

function trackLongPressMove(event: PointerEvent) {
  if (!longPressStart) return;
  if (Math.abs(event.clientX - longPressStart.x) > 8 || Math.abs(event.clientY - longPressStart.y) > 8) {
    clearLongPress();
  }
}

function closeMenuTab() {
  const tab = currentCloseMenuTab.value;
  if (!tab) {
    closeMenu.value = null;
    return;
  }
  closeTab(tab);
}

const currentCloseMenuTab = computed(() => {
  const key = closeMenu.value?.key || "";
  return props.tabs.find((item) => item.key === key) || null;
});

const currentCloseMenuIndex = computed(() => {
  const key = currentCloseMenuTab.value?.key || "";
  return props.tabs.findIndex((item) => item.key === key);
});

const closeableTabs = computed(() => props.tabs.filter((item) => item.closeable && !item.disabled));

const closeMenuCanCloseLeft = computed(() => {
  const index = currentCloseMenuIndex.value;
  if (index <= 0) return false;
  return props.tabs.slice(0, index).some((item) => item.closeable && !item.disabled);
});

const closeMenuCanCloseRight = computed(() => {
  const index = currentCloseMenuIndex.value;
  if (index < 0) return false;
  return props.tabs.slice(index + 1).some((item) => item.closeable && !item.disabled);
});

const closeMenuCanCloseOthers = computed(() => {
  const currentKey = currentCloseMenuTab.value?.key || "";
  if (!currentKey) return false;
  return closeableTabs.value.some((item) => item.key !== currentKey);
});

function closeMenuTabsToLeft() {
  const tab = currentCloseMenuTab.value;
  if (!tab || !closeMenuCanCloseLeft.value) {
    closeMenu.value = null;
    return;
  }
  closeMenu.value = null;
  emit("closeTabsToLeft", tab.key);
}

function closeMenuTabsToRight() {
  const tab = currentCloseMenuTab.value;
  if (!tab || !closeMenuCanCloseRight.value) {
    closeMenu.value = null;
    return;
  }
  closeMenu.value = null;
  emit("closeTabsToRight", tab.key);
}

function closeMenuOtherTabs() {
  const tab = currentCloseMenuTab.value;
  if (!tab || !closeMenuCanCloseOthers.value) {
    closeMenu.value = null;
    return;
  }
  closeMenu.value = null;
  emit("closeOtherTabs", tab.key);
}

function closeFloatingMenu() {
  // 溢出菜单由 PaiDropdown 自己处理「点外部关闭」，这里只管标签右键菜单
  closeMenu.value = null;
}

function handleWindowKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    closeFloatingMenu();
    overflowPanelOpen.value = false;
  }
}

watch(
  () => props.tabs.length,
  () => {
    void nextTick(syncHostWidth);
  },
);

onMounted(() => {
  window.addEventListener("pointerdown", closeFloatingMenu);
  window.addEventListener("keydown", handleWindowKeydown);
  void nextTick(observeTabListHost);
});

onBeforeUnmount(() => {
  clearLongPress();
  hostResizeObserver?.disconnect();
  hostResizeObserver = null;
  window.removeEventListener("pointerdown", closeFloatingMenu);
  window.removeEventListener("keydown", handleWindowKeydown);
});
</script>

<style scoped>
.panel-tab-strip-icon {
  filter:
    drop-shadow(0 0 0.35px rgb(255 255 255 / 0.45))
    drop-shadow(0 0 0.45px rgb(15 23 42 / 0.22));
}

.file-tab-label-fade {
  flex: 1 1 0%;
  white-space: nowrap;
  overflow: hidden;
}
</style>
