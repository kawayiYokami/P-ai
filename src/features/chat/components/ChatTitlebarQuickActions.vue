<template>
  <!--
    窗口标题栏右侧的快捷入口：文件夹管理器、队伍、以及最右边的「按外部目标打开工作目录」。
    前两者都是右面板自己的视图，Web 端照常可用；最后那颗依赖本地文件系统能力，桌面端才出现——
    Web 端不在自己的电脑前，那个动作没有意义。
    整组不收缩：标题栏放不下时不压缩按钮，交给外层右对齐截断，避免两组压到一起。
  -->
  <div
    class="flex shrink-0 flex-nowrap items-center gap-0.5"
    data-titlebar-quick-actions
    @mousedown.stop
    @dblclick.stop
  >
    <!-- 文件夹管理器：右面板的文件视图，不是系统资源管理器 -->
    <button
      type="button"
      class="btn btn-ghost btn-sm h-8 w-8 min-h-8 px-0"
      :class="filesPanelActive ? 'bg-base-300 text-primary' : ''"
      :title="t('chat.titlebarQuickActions.fileManager')"
      @click.stop="emit('openFiles')"
    >
      <AppIcon name="folders" class="size-4" />
    </button>

    <!-- 浏览器视图：和文件夹管理器一样，是右面板自己的视图入口 -->
    <button
      type="button"
      class="btn btn-ghost btn-sm h-8 w-8 min-h-8 px-0"
      :class="browserPanelActive ? 'bg-base-300 text-primary' : ''"
      :title="t('chat.browserPreview.title')"
      @click.stop="emit('openBrowser')"
    >
      <AppIcon name="browser" class="size-4" />
    </button>

    <button
      v-if="showTeam"
      type="button"
      class="btn btn-ghost btn-sm h-8 w-8 min-h-8 px-0"
      :class="teamPanelActive ? 'bg-base-300 text-primary' : ''"
      :title="t('chat.teamMember.blockTitle')"
      @click.stop="emit('openTeam')"
    >
      <AppIcon name="users" class="size-4" />
    </button>

    <!-- 最右：左半颗按当前目标打开，右半颗下拉换目标。只出图标，目标名走 title 与下拉项 -->
    <EcallDropdown
      v-if="appHost"
      v-model="targetMenuOpen"
      teleport
      :match-trigger-width="false"
      panel-class="w-52 p-0"
      placement="bottom"
    >
      <template #trigger="{ toggle }">
        <div class="inline-flex items-center">
          <button
            type="button"
            class="btn btn-ghost btn-sm h-8 w-8 min-h-8 rounded-r-none px-0"
            :title="t('chat.titlebarQuickActions.openTarget', { target: currentDirectoryOpenTarget.label })"
            :disabled="!canOpen"
            @click.stop="openWithTarget"
          >
            <img
              v-if="currentDirectoryOpenTarget.iconDataUrl"
              :src="currentDirectoryOpenTarget.iconDataUrl"
              alt=""
              class="size-4 shrink-0 object-contain"
            />
            <AppIcon
              v-else-if="currentDirectoryOpenTarget.type === 'shell'"
              name="square-terminal"
              class="shrink-0 size-4"
            />
            <AppIcon
              v-else-if="currentDirectoryOpenTarget.type === 'vscode'"
              name="code"
              class="shrink-0 size-4"
            />
            <AppIcon v-else name="folders" class="shrink-0 size-4" />
          </button>
          <button
            type="button"
            class="btn btn-ghost btn-sm h-8 min-h-8 w-5 min-w-5 rounded-l-none px-0"
            :title="t('chat.titlebarQuickActions.switchTarget')"
            :disabled="directoryOpenTargetsLoading"
            @click.stop="toggle"
          >
            <AppIcon name="chevron-down" class="h-3 w-3 shrink-0 opacity-60" />
          </button>
        </div>
      </template>
      <template #default="{ close }">
        <ul class="menu menu-sm w-full p-1">
          <li v-for="option in directoryOpenTargets" :key="option.kind">
            <button
              type="button"
              :class="option.kind === currentDirectoryOpenTarget.kind ? 'menu-active font-medium' : ''"
              @click="chooseTarget(option.kind, close)"
            >
              <img
                v-if="option.iconDataUrl"
                :src="option.iconDataUrl"
                alt=""
                class="size-4 shrink-0 object-contain"
              />
              <AppIcon v-else-if="option.type === 'shell'" name="square-terminal" class="size-4 shrink-0" aria-hidden="true" />
              <AppIcon v-else-if="option.type === 'vscode'" name="code" class="size-4 shrink-0" aria-hidden="true" />
              <AppIcon v-else name="folders" class="size-4 shrink-0" aria-hidden="true" />
              <span class="truncate">{{ option.label }}</span>
              <AppIcon
                v-if="option.kind === currentDirectoryOpenTarget.kind"
                name="check"
                class="ml-auto size-4 shrink-0"
                aria-hidden="true"
              />
            </button>
          </li>
        </ul>
      </template>
    </EcallDropdown>
  </div>
</template>

<script setup lang="ts">
/**
 * 标题栏快捷入口。三件事：打开右面板文件视图、打开队伍视图、按当前目标打开工作目录（桌面端）。
 * 打开目标的能力、选项与选择记忆都复用 useDirectoryOpenTargets，不在标题栏另起一套。
 */
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import EcallDropdown from "../../shared/components/EcallDropdown.vue";
import { useDirectoryOpenTargets } from "../../file-reader/composables/use-directory-open-targets";
import { isMobileTouchViewport } from "../../shared/utils/mobile-viewport";
import { normalizePath } from "../../file-reader/utils";

const props = withDefaults(defineProps<{
  /** 要打开的工作目录；空值表示当前会话还没绑定工作区，外部打开按钮禁用 */
  workspaceRootPath?: string;
  /** 是否显示队伍入口：与右面板队伍页的显隐口径一致 */
  showTeam?: boolean;
  /** 右面板当前是否停在文件视图，用来点亮这颗按钮 */
  filesPanelActive?: boolean;
  /** 右面板当前是否停在队伍视图 */
  teamPanelActive?: boolean;
  /** 右面板当前是否停在浏览器视图 */
  browserPanelActive?: boolean;
}>(), {
  workspaceRootPath: "",
  showTeam: false,
  filesPanelActive: false,
  teamPanelActive: false,
  browserPanelActive: false,
});

const emit = defineEmits<{
  (e: "openFiles"): void;
  (e: "openTeam"): void;
  (e: "openBrowser"): void;
}>();

const { t } = useI18n();
const {
  localFileSystemAvailable,
  directoryOpenTargetsLoading,
  directoryOpenTargets,
  currentDirectoryOpenTarget,
  loadDirectoryOpenTargets,
  selectDirectoryOpenTarget,
  openDirectoryWithTarget,
} = useDirectoryOpenTargets();

const targetMenuOpen = ref(false);
const isMobile = ref(isMobileTouchViewport());

/** 桌面端才有本地文件系统能力；Web 端只保留两个面板视图入口 */
const appHost = computed(() => localFileSystemAvailable && !isMobile.value);
const canOpen = computed(() => appHost.value && Boolean(normalizePath(props.workspaceRootPath)));

onMounted(() => {
  if (!appHost.value) return;
  void loadDirectoryOpenTargets();
});

async function openWithTarget() {
  if (!canOpen.value) return;
  await openDirectoryWithTarget(normalizePath(props.workspaceRootPath));
}

function chooseTarget(kind: string, close: () => void) {
  selectDirectoryOpenTarget(kind);
  targetMenuOpen.value = false;
  close();
}
</script>
