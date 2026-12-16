<template>
  <!-- 工作区：拆成两个独立控件。左段权限点开上拉三档（审查 / 工作区内 / 无限制），
       右段工作区名点开上拉面板（工作区条 + 额外工作区），不再弹独立对话框。 -->
  <Transition
    enter-active-class="transition duration-200 ease-out"
    enter-from-class="opacity-0 translate-y-1"
    leave-active-class="transition duration-200 ease-out"
    leave-to-class="opacity-0 translate-y-1"
  >
    <div
      v-if="showWorkspaceButton"
      class="flex min-w-0 shrink items-center"
    >
      <!-- 单按钮胶囊：点开向上展开工作区面板（替代独立弹窗） -->
      <PaiDropdown
        v-model="workspacePanelOpen"
        teleport
        placement="top"
        :match-trigger-width="false"
        :disabled="workspaceButtonDisabled"
        root-class="min-w-0"
        panel-class="p-0"
      >
        <template #trigger="{ toggle, open }">
          <button
            type="button"
            :class="[SESSION_GHOST_PILL, 'relative max-w-[min(24rem,100%)]']"
            :disabled="workspaceButtonDisabled"
            :title="workspaceTitle"
            :aria-expanded="open ? 'true' : 'false'"
            data-session-workspace-trigger
            @click="toggle"
          >
            <span
              v-if="workspaceWorkMode === 'worktree'"
              class="absolute -right-1 -top-1.5 shrink-0 rounded-full border border-primary/30 bg-primary/15 px-1.5 py-0.5 text-caption font-medium leading-none text-primary backdrop-blur-md"
            >
              {{ t("chat.workspaceStatusModeWorktree") }}
            </span>
            <AppIcon :name="workspacePermissionIcon" class="h-3.5 w-3.5 shrink-0 opacity-70" />
            <span class="shrink-0 text-base-content">{{ workspacePermissionText }}</span>
            <span class="h-4 w-px shrink-0 bg-base-300"></span>
            <span class="min-w-0 truncate max-w-[min(14rem,40vw)]">{{ workspaceButtonName || workspaceButtonLabel }}</span>
            <AppIcon
              name="chevron-up"
              class="h-3 w-3 shrink-0 opacity-50 transition-transform"
              :class="open ? 'rotate-180' : ''"
            />
          </button>
        </template>
        <template #default="{ close }">
          <slot name="workspace-panel" :close="close" />
        </template>
      </PaiDropdown>
    </div>
  </Transition>

  <!-- 自动推送：状态标签，不是操作 -->
  <Transition
    enter-active-class="transition duration-200 ease-out"
    enter-from-class="opacity-0 translate-y-1"
    leave-active-class="transition duration-200 ease-out"
    leave-to-class="opacity-0 translate-y-1"
  >
    <span
      v-if="autoPushActive"
      class="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-info/30 bg-info/15 text-info backdrop-blur-md"
      :title="autoPushTitle"
    >
      <AppIcon name="send" class="size-[1.125rem]" />
    </span>
  </Transition>

</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import PaiDropdown from "../../shared/components/PaiDropdown.vue";
import type { ShellWorkMode } from "../../../types/app";
import { SESSION_GHOST_PILL } from "./session-float-styles";

defineOptions({
  inheritAttrs: false,
});

type WorkspacePermissionKind = "approval" | "read_only" | "full_access" | "autonomous";

const props = defineProps<{
  workspaceButtonLabel: string;
  workspaceButtonName: string;
  showWorkspaceButton?: boolean;
  workspaceButtonDisabled?: boolean;
  workspaceWorkMode?: ShellWorkMode;
  workspacePermissionKind?: WorkspacePermissionKind;
  autoPushActive?: boolean;
}>();

const { t } = useI18n();

const workspacePanelOpen = ref(false);

const PERMISSION_LABEL_KEYS: Record<WorkspacePermissionKind, string> = {
  read_only: "chat.workspaceStatusPermissionReadOnly",
  approval: "chat.workspaceStatusPermissionApproval",
  full_access: "chat.workspaceStatusPermissionWorkspace",
  autonomous: "chat.workspaceStatusPermissionAutonomous",
};

const PERMISSION_ICONS: Record<WorkspacePermissionKind, "eye" | "shield-question" | "shield-check" | "shield-off"> = {
  read_only: "eye",
  approval: "shield-question",
  full_access: "shield-check",
  autonomous: "shield-off",
};

const workspaceTitle = computed(() => {
  if (!props.workspaceButtonName) return props.workspaceButtonLabel;
  return `${workspaceModeText.value} · ${workspacePermissionText.value} · ${props.workspaceButtonName}`;
});
const workspaceModeText = computed(() =>
  props.workspaceWorkMode === "worktree"
    ? t("chat.workspaceStatusModeWorktree")
    : t("chat.workspaceStatusModeDirectory"),
);
const workspacePermissionText = computed(() =>
  t(PERMISSION_LABEL_KEYS[props.workspacePermissionKind || "approval"]),
);
const workspacePermissionIcon = computed(() =>
  PERMISSION_ICONS[props.workspacePermissionKind || "approval"],
);
const autoPushTitle = computed(() => t("chat.autoPush.activeHint"));
</script>
