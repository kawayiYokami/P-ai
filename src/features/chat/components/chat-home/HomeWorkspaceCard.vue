<template>
  <CardShell
    class="group relative"
    :col-span="colSpan"
    :row-span="rowSpan"
    :tone="currentTone"
    :icon="currentIcon"
    :label="currentLabel"
    :interactive="false"
    @contextmenu.prevent.stop="handleContextMenu"
  >
    <template #trailing>
      <div class="flex min-w-0 shrink-0 items-center gap-2" @click.stop @keydown.stop>
        <!-- 工作树模式下在工作目录与工作树之间切换 -->
        <button
          v-if="canToggleWorktree"
          type="button"
          class="ecall-home-workspace-toggle inline-flex h-6 max-w-[80px] items-center gap-1 rounded-md px-1.5 text-xs font-normal text-base-content/50 transition-colors hover:bg-base-content/6 hover:text-base-content/85 active:scale-95"
          :title="switchTooltip"
          @click.stop="toggleTarget"
        >
          <AppIcon name="arrow-left-right" class="size-3 shrink-0 opacity-70" />
          <span class="truncate">{{ nextTargetButtonText }}</span>
        </button>

        <!-- 桌面端外部应用/终端打开操作：去厚重胶囊壳，改成轻量文字按钮 -->
        <div v-if="showOpenActions" class="ecall-home-workspace-actions -mr-1.5 flex items-center">
          <EcallDropdown
            v-model="dropdownOpen"
            teleport
            :match-trigger-width="false"
            panel-class="w-56 p-0"
            placement="bottom"
          >
            <template #trigger="{ toggle }">
              <div class="inline-flex max-w-full items-center rounded-md text-xs text-base-content/55">
                <button
                  type="button"
                  class="flex h-6 min-w-0 items-center gap-1 rounded-l-md px-1.5 font-normal leading-none transition-colors hover:bg-base-content/6 hover:text-base-content/90"
                  :title="selectedDirectoryOpenTargetTitle"
                  :disabled="directoryOpenTargetsLoading"
                  @click.stop="handleDirectOpen"
                >
                  <span class="max-w-[72px] truncate">{{ currentDirectoryOpenTarget.label }}</span>
                </button>
                <button
                  type="button"
                  class="flex h-6 shrink-0 items-center rounded-r-md px-1 text-base-content/40 transition-colors hover:bg-base-content/6 hover:text-base-content/85"
                  title="切换打开目标"
                  :disabled="directoryOpenTargetsLoading"
                  @click.stop="toggle"
                >
                  <AppIcon
                    name="chevron-down"
                    class="size-3 transition-transform duration-150"
                    :class="{ 'rotate-180': dropdownOpen }"
                  />
                </button>
              </div>
            </template>
            <template #default="{ close }">
              <DirectoryOpenTargetMenu
                :targets="directoryOpenTargets"
                :selected-kind="selectedDirectoryOpenTargetKind"
                :disabled="directoryOpenTargetsLoading"
                @select="(kind) => handleSelectTarget(kind, close)"
              />
            </template>
          </EcallDropdown>
        </div>
      </div>
    </template>

    <div class="ecall-workspace-rows">
      <!-- 第 1 行：目录名 · 父路径，点击打开文件浏览 -->
      <button
        type="button"
        class="ecall-workspace-row"
        :title="currentDisplayPath"
        :disabled="!currentPath"
        @click="handleCardSelect"
      >
        <span class="ecall-workspace-icon-slot" aria-hidden="true">
          <AppIcon :name="currentIcon" class="size-3.5" />
        </span>
        <span class="min-w-0 flex-1 truncate">
          <span class="font-normal text-base-content/90">{{ currentName }}</span>
          <span v-if="currentParentPath" class="text-base-content/45"> · {{ currentParentPath }}</span>
        </span>
        <AppIcon
          name="arrow-up-right"
          class="size-3 shrink-0 text-base-content/30 opacity-0 transition-opacity group-hover:opacity-100"
          aria-hidden="true"
        />
      </button>

      <!-- 第 2 行：分支，直接显示分支名，点击就地展开下拉切换 -->
      <EcallDropdown
        v-model="branchPickerOpen"
        teleport
        :disabled="!effectiveRepoRoot"
        root-class="min-w-0"
        panel-class="w-full"
      >
        <template #trigger="{ toggle, open }">
          <button
            type="button"
            class="ecall-workspace-row"
            :title="branchTitle"
            :disabled="!effectiveRepoRoot"
            @click="toggle"
          >
            <span class="ecall-workspace-icon-slot" aria-hidden="true">
              <AppIcon name="git-branch" class="size-3.5" />
            </span>
            <span v-if="loading" class="inline-block h-2.5 w-16 rounded-full bg-base-300/60" />
            <span v-else class="min-w-0 flex-1 truncate text-base-content/90">{{ branchDisplay }}</span>
            <AppIcon
              name="chevron-down"
              class="size-3 shrink-0 text-base-content/35 transition-transform"
              :class="{ 'rotate-180': open }"
              aria-hidden="true"
            />
          </button>
        </template>
        <template #default>
          <OverlayScrollArea class="p-1" scroller-class="max-h-64 overscroll-contain">
            <GitBranchPicker
              :repo-root="effectiveRepoRoot"
              :current-branch="branch"
              @switched="onBranchSwitched"
              @error="(message) => emit('error', message)"
            />
          </OverlayScrollArea>
        </template>
      </EcallDropdown>

      <!-- 第 3 行：变更概况，直接显示变更数，点击打开变更集合 -->
      <button
        type="button"
        class="ecall-workspace-row"
        :title="changeTitle"
        @click="emit('openChanges')"
      >
        <span class="ecall-workspace-icon-slot" aria-hidden="true">
          <AppIcon name="file-diff" class="size-3.5" />
        </span>
        <span v-if="loading" class="inline-block h-2.5 w-16 rounded-full bg-base-300/60" />
        <span
          v-else
          class="ecall-home-num min-w-0 flex-1 truncate"
          :class="changeCount > 0 ? 'text-base-content/90' : 'text-base-content/45'"
        >
          {{ changeText }}
        </span>
      </button>

      <!-- 第 4 行：最新提交，整行给提交主题，点击打开提交历史 -->
      <button
        type="button"
        class="ecall-workspace-row"
        :title="latestCommitTitle"
        :disabled="!latestCommit"
        @click="emit('openCommits')"
      >
        <span class="ecall-workspace-icon-slot" aria-hidden="true">
          <AppIcon name="history" class="size-3.5" />
        </span>
        <span v-if="loading" class="inline-block h-2.5 w-28 rounded-full bg-base-300/60" />
        <span
          v-else
          class="min-w-0 flex-1 truncate"
          :class="latestCommitSubject ? 'text-base-content/60' : 'text-base-content/40'"
        >
          {{ latestCommitSubject || t("chat.homePanel.noCommits") }}
        </span>
      </button>
    </div>
  </CardShell>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import type { ShellWorkMode } from "../../../../types/app";
import CardShell from "./CardShell.vue";
import EcallDropdown from "../../../shared/components/EcallDropdown.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import DirectoryOpenTargetMenu from "../../../file-reader/components/DirectoryOpenTargetMenu.vue";
import GitBranchPicker from "../../../file-reader/components/GitBranchPicker.vue";
import { useDirectoryOpenTargets } from "../../../file-reader/composables/use-directory-open-targets";
import { isMobileTouchViewport } from "../../../shared/utils/mobile-viewport";

const props = withDefaults(defineProps<{
  workspaceRootPath?: string;
  worktreePath?: string;
  worktreeBranch?: string;
  workMode?: ShellWorkMode;
  /** Git 仓库根；为空时回落到当前工作目录 */
  repoRoot?: string;
  branch?: string;
  changeCount?: number;
  /** 最近提交；只取第一条作为「最新提交」 */
  commits?: Array<{ hash: string; message: string }>;
  /** 仓库与状态正在解析：Git 行显示骨架 */
  loading?: boolean;
  /** 占几列：宿主 ChatHomePanel 算好下发 */
  colSpan?: number;
  /** 占几行：宿主 ChatHomePanel 算好下发 */
  rowSpan?: number;
}>(), {
  workspaceRootPath: "",
  worktreePath: "",
  worktreeBranch: "",
  workMode: "directory",
  repoRoot: "",
  branch: "",
  changeCount: 0,
  commits: () => [],
  loading: false,
  colSpan: 2,
  rowSpan: 1,
});

const emit = defineEmits<{
  (e: "open", path?: string): void;
  (e: "openChanges"): void;
  (e: "openCommits"): void;
  (e: "branchSwitched"): void;
  (e: "error", message: string): void;
}>();

const { t } = useI18n();

const dropdownOpen = ref(false);
const branchPickerOpen = ref(false);
const isMobile = ref(isMobileTouchViewport());

function updateViewportState() {
  isMobile.value = isMobileTouchViewport();
}

function normalizePath(p?: string) {
  return String(p || "").trim().replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

/** 仅在处于工作树模式且工作树路径有效且与主工作区不同时，才允许切换 */
const canToggleWorktree = computed(() => {
  if (props.workMode !== "worktree") return false;
  const main = normalizePath(props.workspaceRootPath);
  const wt = normalizePath(props.worktreePath);
  return Boolean(main && wt && main !== wt);
});

type TargetKind = "workspace" | "worktree";
const activeTarget = ref<TargetKind>("worktree");

watch(
  canToggleWorktree,
  (canToggle) => {
    if (canToggle) {
      activeTarget.value = "worktree";
    }
  },
  { immediate: true },
);

const effectiveTarget = computed<TargetKind>(() => {
  return canToggleWorktree.value ? activeTarget.value : "workspace";
});

const isWorktreeTarget = computed(() => effectiveTarget.value === "worktree");

function toggleTarget() {
  activeTarget.value = isWorktreeTarget.value ? "workspace" : "worktree";
}

const workspaceName = computed(() => {
  const normalized = String(props.workspaceRootPath || "").replace(/\\/g, "/").replace(/\/+$/, "");
  return normalized.split("/").filter(Boolean).pop() || normalized;
});

const worktreeName = computed(() => {
  if (props.worktreeBranch) {
    return props.worktreeBranch;
  }
  const normalized = String(props.worktreePath || "").replace(/\\/g, "/").replace(/\/+$/, "");
  return normalized.split("/").filter(Boolean).pop() || normalized;
});

const currentPath = computed(() => {
  return isWorktreeTarget.value ? (props.worktreePath || props.workspaceRootPath) : props.workspaceRootPath;
});

/** 去掉 Windows canonicalize 带来的 `\\?\` / `\\?\UNC\` 内部前缀，仅用于展示 */
function stripWindowsVerbatimPrefix(path: string): string {
  const trimmed = String(path || "").trim();
  if (/^\\\\\?\\UNC\\/i.test(trimmed)) {
    return `\\\\${trimmed.slice(8)}`;
  }
  if (/^\\\\\?\\/.test(trimmed)) {
    return trimmed.slice(4);
  }
  return trimmed;
}

const currentDisplayPath = computed(() => stripWindowsVerbatimPrefix(currentPath.value));

/** 目录父路径：用于「目录名 · 父路径」的灰字后缀，与路径分隔符保持原样 */
const currentParentPath = computed(() => {
  const raw = currentDisplayPath.value.replace(/[\\/]+$/, "");
  if (!raw) return "";
  const sepIndex = Math.max(raw.lastIndexOf("/"), raw.lastIndexOf("\\"));
  if (sepIndex <= 0) return "";
  return raw.slice(0, sepIndex);
});

const effectiveRepoRoot = computed(() => {
  return String(props.repoRoot || "").trim() || currentPath.value;
});

const currentName = computed(() => {
  return isWorktreeTarget.value ? worktreeName.value : workspaceName.value;
});

const currentLabel = computed(() => {
  return isWorktreeTarget.value ? t("chat.homePanel.worktree") : t("chat.homePanel.envLabel");
});

const currentIcon = computed(() => {
  return isWorktreeTarget.value ? "git-fork" : "folder-tree";
});

const currentTone = computed<"warning" | "secondary">(() => {
  return isWorktreeTarget.value ? "secondary" : "warning";
});

const nextTargetButtonText = computed(() => {
  return isWorktreeTarget.value ? t("chat.homePanel.workspace") : t("chat.homePanel.worktree");
});

const switchTooltip = computed(() => {
  return isWorktreeTarget.value
    ? t("chat.homePanel.switchToWorkspace", { name: workspaceName.value })
    : t("chat.homePanel.switchToWorktree", { name: worktreeName.value });
});

const changeCount = computed(() => Number(props.changeCount || 0));
const changeText = computed(() =>
  changeCount.value > 0 ? t("chat.homePanel.changeCount", { n: changeCount.value }) : t("chat.homePanel.cleanWorktree"),
);
const changeTitle = computed(() => t("chat.homePanel.openChangesTitle"));

const branchDisplay = computed(() => String(props.branch || "").trim() || t("gitPanel.detachedHead"));
const branchTitle = computed(() => t("chat.homePanel.switchBranchTitle", { name: branchDisplay.value }));

const latestCommit = computed(() => props.commits[0] || null);
const latestCommitSubject = computed(() => {
  const message = String(latestCommit.value?.message || "");
  return (message.split(/\r?\n/)[0] || "").trim();
});
const latestCommitTitle = computed(() => (latestCommit.value ? String(latestCommit.value.message || "") : ""));

function onBranchSwitched() {
  branchPickerOpen.value = false;
  emit("branchSwitched");
}

const {
  localFileSystemAvailable,
  directoryOpenTargetsLoading,
  selectedDirectoryOpenTargetKind,
  directoryOpenTargets,
  currentDirectoryOpenTarget,
  selectedDirectoryOpenTargetTitle,
  loadDirectoryOpenTargets,
  selectDirectoryOpenTarget,
  openDirectoryWithTarget,
} = useDirectoryOpenTargets();

/** 仅在具有本地文件系统支持、非手机移动端、且当前目录存在时显示外部应用打开操作 */
const showOpenActions = computed(() => {
  return localFileSystemAvailable && !isMobile.value && Boolean(currentPath.value);
});

function handleCardSelect() {
  if (!currentPath.value) return;
  emit("open", currentPath.value);
}

async function handleDirectOpen() {
  if (!currentPath.value) return;
  try {
    await openDirectoryWithTarget(currentPath.value);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    console.error("[工作目录卡] 打开目录失败", { path: currentPath.value, error });
    emit("error", message);
  }
}

async function handleSelectTarget(kind: string, close?: () => void) {
  selectDirectoryOpenTarget(kind);
  close?.();
  if (!currentPath.value) return;
  try {
    await openDirectoryWithTarget(currentPath.value, kind);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    console.error("[工作目录卡] 打开目录失败", { path: currentPath.value, error });
    emit("error", message);
  }
}

function handleContextMenu() {
  if (!showOpenActions.value) return;
  dropdownOpen.value = true;
}

onMounted(() => {
  if (typeof window !== "undefined") {
    window.addEventListener("resize", updateViewportState);
  }
  if (!isMobile.value) {
    void loadDirectoryOpenTargets();
  }
});

onBeforeUnmount(() => {
  if (typeof window !== "undefined") {
    window.removeEventListener("resize", updateViewportState);
  }
});
</script>

<style scoped>
/* 样式层兜底：移动端粗指针窄屏下隐藏外部应用打开操作 */
@media (pointer: coarse) and (max-width: 768px) {
  .ecall-home-workspace-actions {
    display: none !important;
  }
}

.ecall-workspace-rows {
  display: flex;
  flex-direction: column;
  gap: 0.125rem;
}

/* 标准列表行：固定 28px 高；负 margin 抵消 hover 内边距，
   让每行图标左缘与标题栏文字左缘笔直对齐成一条直线 */
.ecall-workspace-row {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  width: calc(100% + 0.75rem);
  height: 1.75rem;
  min-width: 0;
  margin-inline: -0.375rem;
  padding-inline: 0.375rem;
  border-radius: 0.45rem;
  font-size: 0.8125rem;
  line-height: 1.25;
  text-align: left;
  transition: background-color 120ms ease;
}

button.ecall-workspace-row:hover:not(:disabled) {
  background-color: var(--ecall-home-layer-hover, var(--color-base-200));
}

.ecall-workspace-row:disabled {
  cursor: default;
}

/* 与标题栏 .ecall-home-card-icon 同宽（1.5rem），确保上下图标中轴线与文字左缘对齐 */
.ecall-workspace-icon-slot {
  display: grid;
  place-items: center;
  width: 1.5rem;
  height: 1.25rem;
  flex-shrink: 0;
  color: color-mix(in oklab, var(--color-base-content) 45%, transparent);
}
</style>
