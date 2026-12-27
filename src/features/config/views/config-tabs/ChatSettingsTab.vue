<template>
  <div class="grid gap-4">
  <EnvNoticeBar
    :items="envNoticeItems"
    :installing-key="envInstallingKey"
    :scanning="envScanning"
    :last-checked-text="envLastCheckedText"
    @rescan="refreshEnvNotices"
    @install="onEnvNoticeInstall"
  />
  <ConfigGroup flush>
    <button
      type="button"
      class="flex w-full items-center gap-3 px-3.5 py-3 text-left transition-colors hover:bg-base-200/50"
      @click="emit('openUserProfile')"
    >
      <span class="avatar shrink-0">
        <span class="block h-10 w-10 overflow-hidden rounded-full ring-1 ring-base-200">
          <img
            v-if="props.userPersonaAvatarUrl"
            :src="props.userPersonaAvatarUrl"
            :alt="props.userPersona?.name || t('config.chatSettings.userProfileTitle')"
            class="h-full w-full object-cover"
          />
          <span
            v-else
            class="flex h-full w-full items-center justify-center rounded-full bg-primary/10 text-sm font-bold text-primary"
          >
            {{ userProfileInitial }}
          </span>
        </span>
      </span>
      <span class="min-w-0 flex-1">
        <span class="block text-sm font-medium text-base-content">{{ t("config.chatSettings.userProfileTitle") }}</span>
        <span class="mt-0.5 block text-xs leading-relaxed text-base-content/60">{{ t("config.chatSettings.userProfileHint") }}</span>
      </span>
      <AppIcon name="chevron-right" class="size-4 shrink-0 text-base-content/45" />
    </button>
  </ConfigGroup>
  <ConfigTemplate :model-value="templateValues" :groups="templateGroups">
    <template #row-vision-api>
      <ConfigRowField
        :label="t('config.chatSettings.visionApi')"
        :hint="t('config.chatSettings.visionApiHint')"
      >
        <ApiConfigPicker
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="config.visionApiConfigId ?? ''"
          :api-providers="config.apiProviders"
          capability="image"
          :placeholder="t('config.chatSettings.noVision')"
          @update:model-value="onVisionSelect"
        />
      </ConfigRowField>
    </template>

    <template #row-tool-review-api>
      <ConfigRowField
        :label="t('config.chatSettings.toolReviewApi')"
        :hint="t('config.chatSettings.toolReviewApiHint')"
      >
        <ApiConfigPicker
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="config.toolReviewApiConfigId ?? ''"
          :api-providers="config.apiProviders"
          :placeholder="t('config.chatSettings.toolReviewNoModel')"
          @update:model-value="onToolReviewSelect"
        />
      </ConfigRowField>
    </template>

    <template #row-image-generation-model>
      <ConfigRowField
        :label="t('config.imageGeneration.defaultModel')"
        :hint="t('config.imageGeneration.defaultModelHint')"
      >
        <ConfigValueSelect
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="config.imageGenerationModelId || ''"
          :options="imageGenerationSelectOptions"
          :placeholder="t('config.imageGeneration.noDefaultModel')"
          @update:model-value="onImageGenerationSelectChange"
        />
      </ConfigRowField>
    </template>

    <template #row-image-to-video-model>
      <ConfigRowField
        :label="t('config.imageGeneration.defaultVideoModel')"
        :hint="t('config.imageGeneration.defaultVideoModelHint')"
      >
        <ConfigValueSelect
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="config.imageToVideoModelId || ''"
          :options="imageToVideoSelectOptions"
          :placeholder="t('config.imageGeneration.noDefaultModel')"
          @update:model-value="onImageToVideoSelectChange"
        />
      </ConfigRowField>
    </template>

    <template #row-stt-api>
      <ConfigRowField
        :label="t('config.chatSettings.sttTitle')"
        :hint="t('config.chatSettings.sttHint')"
      >
        <ConfigValueSelect
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="config.sttApiConfigId ?? ''"
          :options="sttSelectOptions"
          :placeholder="t('config.chatSettings.sttLocalWebSpeech')"
          @update:model-value="onSttSelectChange"
        />
      </ConfigRowField>
    </template>

    <template #row-stt-auto-send>
      <ConfigRowField
        :label="t('config.chatSettings.sttAutoSend')"
        :hint="t('config.chatSettings.sttAutoSendHint')"
        :row-class="config.sttApiConfigId ? '' : 'opacity-50'"
      >
        <input
          :checked="!!config.sttAutoSend"
          type="checkbox"
          class="toggle toggle-sm toggle-primary shrink-0"
          :disabled="!config.sttApiConfigId"
          @change="onSttAutoSendChange"
        />
      </ConfigRowField>
    </template>

    <template #row-embedding-api>
      <ConfigRowField
        :label="t('config.chatSettings.embeddingApi')"
        :hint="t('config.chatSettings.embeddingApiHint')"
      >
        <ConfigValueSelect
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="embeddingApiConfigId"
          :options="embeddingSelectOptions"
          :placeholder="t('config.chatSettings.noEmbedding')"
          :disabled="embeddingBindingSaving"
          @update:model-value="onEmbeddingBindingChange"
        />
      </ConfigRowField>
    </template>

    <template #row-rerank-api>
      <ConfigRowField
        :label="t('config.chatSettings.rerankApi')"
        :hint="t('config.chatSettings.rerankApiHint')"
      >
        <ConfigValueSelect
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="rerankApiConfigId"
          :options="rerankSelectOptions"
          :placeholder="t('config.chatSettings.noRerank')"
          :disabled="rerankBindingSaving"
          @update:model-value="onRerankBindingChange"
        />
      </ConfigRowField>
    </template>

    <template #row-exec-terminal>
      <ConfigRowField
        v-if="isWindowsHost"
        :label="t('config.chatSettings.execTerminalTitle')"
        :hint="t('config.chatSettings.execTerminalHint')"
      >
        <ConfigValueSelect
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="terminalShellKindValue"
          :options="terminalShellSelectOptions"
          :disabled="terminalShellOptionsLoading || savingConfig"
          @update:model-value="onTerminalShellKindChange"
        />
      </ConfigRowField>
    </template>

    <template #row-python-executor>
      <ConfigRowField
        stacked
        :label="t('config.chatSettings.pythonExecutorTitle')"
        :hint="t('config.chatSettings.pythonExecutorHint')"
      >
        <input
          class="input input-bordered input-sm w-full"
          type="text"
          :value="pythonExecutorValue"
          :placeholder="pythonExecutorPlaceholder"
          @input="onPythonExecutorInput"
        />
      </ConfigRowField>
    </template>

    <template #row-assistant-space-dir>
      <ConfigRowField
        stacked
        :label="t('config.chatSettings.assistantSpaceDirTitle')"
        :hint="t('config.chatSettings.assistantSpaceDirHint')"
      >
        <PaiDirectoryPicker
          :model-value="assistantSpacePath"
          :placeholder="t('config.chatSettings.assistantSpaceDirEmpty')"
          :disabled="!localFileSystemAvailable || !assistantSpacePath || workspaceMigrationUi.mode === 'running'"
          @select="onAssistantSpacePicked"
        />
        <div v-if="assistantSpaceStatus" class="text-xs" :class="assistantSpaceStatusError ? 'text-error' : 'opacity-70'">
          {{ assistantSpaceStatus }}
        </div>
      </ConfigRowField>
    </template>

    <template #row-desktop-operate>
      <ConfigRowField
        :label="t('config.chatSettings.desktopOperateEnabled')"
        :hint="t('config.chatSettings.desktopOperateEnabledHint')"
      >
        <input
          :checked="!!props.config.desktopOperateEnabled"
          type="checkbox"
          class="toggle toggle-sm toggle-primary shrink-0"
          @change="onDesktopOperateChange"
        />
      </ConfigRowField>
    </template>

    <template #row-autostart>
      <ConfigRowField
        :label="t('config.chatSettings.autostart')"
        :hint="t('config.chatSettings.autostartHint')"
      >
        <input
          :checked="autostartEnabled"
          type="checkbox"
          class="toggle toggle-sm toggle-primary shrink-0"
          :disabled="autostartBusy"
          @change="onAutostartChange"
        />
      </ConfigRowField>
    </template>

    <template #row-send-mode>
      <ConfigRowField
        :label="t('config.hotkey.sendMode')"
        :hint="t('config.hotkey.sendModeHint')"
      >
        <PaiSelect
          class="w-56 max-w-[90vw]"
          size="sm"
          :model-value="sendMode"
          :options="sendModeSelectOptions"
          :aria-label="t('config.hotkey.sendMode')"
          @change="onSendModeChange"
        />
      </ConfigRowField>
    </template>

    <template v-if="isWindowsHost" #row-background-wake>
      <ConfigRowField :label="t('config.hotkey.backgroundWakeTitle')">
        <input
          :checked="props.config.recordBackgroundWakeEnabled"
          type="checkbox"
          class="toggle toggle-sm toggle-primary shrink-0"
          :aria-label="t('config.hotkey.backgroundWakeTitle')"
          @change="$emit('update:recordBackgroundWakeEnabled', ($event.target as HTMLInputElement).checked)"
        />
      </ConfigRowField>
    </template>

    <template #row-min-record-seconds>
      <ConfigRowField :label="t('config.hotkey.minRecordSeconds')">
        <input
          :value="config.minRecordSeconds"
          type="number"
          min="1"
          max="30"
          class="input input-bordered input-sm w-56 max-w-[90vw]"
          @input="onMinRecordSecondsInput"
        />
      </ConfigRowField>
    </template>

    <template #row-max-record-seconds>
      <ConfigRowField :label="t('config.hotkey.maxRecordSeconds')">
        <input
          :value="config.maxRecordSeconds"
          type="number"
          :min="config.minRecordSeconds"
          max="600"
          class="input input-bordered input-sm w-56 max-w-[90vw]"
          @input="onMaxRecordSecondsInput"
        />
      </ConfigRowField>
    </template>

    <template #row-record-test>
      <ConfigRowField
        :label="t('config.hotkey.recordTest')"
        :hint="`${t('config.hotkey.microphonePermissionLabel')}：${microphonePermissionLabel}`"
      >
        <div class="flex flex-wrap items-center justify-end gap-2">
          <button
            type="button"
            class="btn btn-sm bg-base-200"
            :disabled="microphonePermissionRequesting"
            @click="$emit('requestMicrophonePermission')"
          >
            <span v-if="microphonePermissionRequesting" class="loading loading-spinner loading-xs"></span>
            <span>{{ t("config.hotkey.requestMicrophonePermission") }}</span>
          </button>
          <button
            type="button"
            class="btn btn-sm bg-base-200"
            :class="{ 'btn-error text-error-content': hotkeyTestRecording }"
            :title="hotkeyTestRecording ? t('config.hotkey.releaseToStop') : t('config.hotkey.holdToRecord')"
            @mousedown.prevent="$emit('startHotkeyRecordTest')"
            @mouseup.prevent="$emit('stopHotkeyRecordTest')"
            @mouseleave.prevent="hotkeyTestRecording && $emit('stopHotkeyRecordTest')"
            @touchstart.prevent="$emit('startHotkeyRecordTest')"
            @touchend.prevent="$emit('stopHotkeyRecordTest')"
          >
            {{ hotkeyTestRecording ? t("chat.recording", { seconds: Math.max(1, Math.round(hotkeyTestRecordingMs / 1000)) }) : t("config.hotkey.holdRecordButton") }}
          </button>
          <button
            type="button"
            class="btn btn-sm bg-base-200"
            :disabled="!hotkeyTestAudioReady"
            @click="$emit('playHotkeyRecordTest')"
          >
            {{ t("config.hotkey.playRecord") }}
          </button>
        </div>
      </ConfigRowField>
    </template>

    <template #row-background-voice-keywords>
      <ConfigRowField
        stacked
        :label="t('config.chatSettings.backgroundVoiceScreenshotKeywords')"
        :hint="t('config.chatSettings.backgroundVoiceScreenshotKeywordsHint')"
      >
        <div class="flex items-center gap-2">
          <input
            v-model="backgroundVoiceScreenshotKeywordsDraft"
            type="text"
            class="input input-bordered input-sm min-w-0 flex-1"
            :placeholder="t('config.chatSettings.backgroundVoiceScreenshotKeywordsPlaceholder')"
          />
          <button type="button" class="btn btn-sm btn-primary shrink-0" :disabled="!backgroundVoiceScreenshotDirty" @click="saveBackgroundVoiceScreenshotSettings">
            {{ t("common.save") }}
          </button>
        </div>
      </ConfigRowField>
    </template>

    <template #row-background-voice-mode>
      <ConfigRowField
        stacked
        :label="t('config.chatSettings.backgroundVoiceScreenshotMode')"
        :hint="t('config.chatSettings.backgroundVoiceScreenshotModeHint')"
      >
        <PaiSegmentedControl
          :model-value="backgroundVoiceScreenshotMode"
          :options="backgroundVoiceScreenshotModeOptions"
          size="sm"
          @change="onBackgroundVoiceScreenshotModeChange"
        />
      </ConfigRowField>
    </template>

  </ConfigTemplate>
  </div>
  <dialog ref="migrateWorkspaceDialog" class="modal">
    <div class="modal-box max-w-lg p-4">
      <h3 class="text-sm font-semibold">{{ t("config.tools.migrateWorkspaceTitle") }}</h3>
      <p v-if="workspaceMigrationUi.mode === 'confirm'" class="mt-3 text-sm whitespace-pre-wrap">
        {{ t("config.tools.migrateWorkspaceConfirm", { oldPath: pendingWorkspaceMigration.oldPath, newPath: pendingWorkspaceMigration.newPath }) }}
      </p>
      <div v-else class="mt-3 grid gap-3">
        <div class="text-sm">{{ workspaceMigrationUi.message || t("config.tools.migrateWorkspacePreparing") }}</div>
        <progress class="progress progress-primary w-full" :value="workspaceMigrationProgressValue" max="100"></progress>
        <div class="flex items-center justify-between text-xs opacity-70">
          <span>{{ workspaceMigrationStageLabel }}</span>
          <span>{{ workspaceMigrationUi.processed }}/{{ workspaceMigrationUi.total }}</span>
        </div>
        <div v-if="workspaceMigrationUi.currentPath" class="text-xs font-mono break-all opacity-70">
          {{ workspaceMigrationUi.currentPath }}
        </div>
        <div v-if="workspaceMigrationUi.error" class="rounded bg-error/10 px-3 py-2 text-sm text-error whitespace-pre-wrap break-all">
          {{ workspaceMigrationUi.error }}
        </div>
      </div>
      <div class="modal-action mt-4">
        <button
          class="btn btn-md btn-ghost"
          type="button"
          :disabled="workspaceMigrationUi.mode === 'running'"
          @click="cancelWorkspaceMigration"
        >
          {{ workspaceMigrationUi.mode === 'error' ? t("common.close") : t("common.cancel") }}
        </button>
        <button
          v-if="workspaceMigrationUi.mode === 'confirm'"
          class="btn btn-md btn-outline"
          type="button"
          @click="skipWorkspaceMigration"
        >
          {{ t("config.tools.migrateWorkspaceSkip") }}
        </button>
        <button
          v-if="workspaceMigrationUi.mode === 'confirm'"
          class="btn btn-md btn-primary"
          type="button"
          @click="confirmWorkspaceMigration"
        >
          {{ t("common.confirm") }}
        </button>
      </div>
    </div>
    <form method="dialog" class="modal-backdrop">
      <button aria-label="close" @click="cancelWorkspaceMigration">close</button>
    </form>
  </dialog>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import ConfigTemplate from "../../components/ConfigTemplate.vue";
import ConfigGroup from "../../components/ConfigGroup.vue";
import type { ConfigTemplateGroup } from "../../components/config-template";
import EnvNoticeBar, { type EnvNoticeBarItem } from "../../components/EnvNoticeBar.vue";
import ApiConfigPicker from "../../components/ApiConfigPicker.vue";
import ConfigRowField from "../../components/ConfigRowField.vue";
import ConfigValueSelect from "../../components/ConfigValueSelect.vue";
import PaiDirectoryPicker from "../../../shared/components/PaiDirectoryPicker.vue";
import PaiSegmentedControl from "../../../shared/components/PaiSegmentedControl.vue";
import PaiSelect from "../../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../../shared/components/PaiSelect.vue";
import type { AppConfig, ApiConfigItem, ChatSettingsPatch, ConversationApiSettingsPatch, PersonaProfile, ToolLoadStatus } from "../../../../types/app";
import {
  canUseTransportAutostart,
  canUseTransportHostRuntimeCheck,
  getTransportAutostartEnabled,
  getTransportCapabilities,
  getTransportHostRuntimePrerequisites,
  installTransportHostRuntimePrerequisite,
  invokeTauri,
  migrateTransportShellWorkspaceDirectory,
  onTransportNotification,
  openTransportExternalUrl,
  openTransportFileDialog,
  setTransportAutostartEnabled,
} from "../../../../services/tauri-api";
import { toErrorMessage } from "../../../../utils/error";
import { deriveImageGenerationModelOptions } from "../../utils/image-generation-config";

type TerminalShellCandidate = {
  kind: string;
  label: string;
  available: boolean;
  path?: string;
};

type TerminalShellCandidatesResult = {
  preferredKind?: string;
  currentKind?: string;
  currentPath?: string;
  options?: TerminalShellCandidate[];
};

const props = defineProps<{
  config: AppConfig;
  sttCapableApiConfigs: ApiConfigItem[];
  pdfReadMode: "text" | "image";
  toolStatuses: ToolLoadStatus[];
  savingConfig: boolean;
  saveConfigAction: () => Promise<boolean> | boolean;
  setStatusAction?: (text: string, tone?: "default" | "success" | "error") => void;
  userPersona?: PersonaProfile | null;
  userPersonaAvatarUrl?: string;
  hotkeyTestRecording: boolean;
  hotkeyTestRecordingMs: number;
  hotkeyTestAudioReady: boolean;
  microphonePermissionState: "granted" | "denied" | "prompt" | "unsupported" | "unknown";
  microphonePermissionRequesting: boolean;
  backgroundVoiceScreenshotKeywords: string;
  backgroundVoiceScreenshotMode: "desktop" | "focused_window";
}>();

const userProfileInitial = computed(() => {
  const text = String(props.userPersona?.name ?? "").trim();
  return text ? text[0].toUpperCase() : "?";
});

const { t } = useI18n();
// 反馈统一走配置窗口的全局 toast（ConfigStatusToast），不在页面里堆状态行
function notify(text: string, tone: "default" | "success" | "error" = "default") {
  props.setStatusAction?.(text, tone);
}
const templateValues = {};
const terminalShellOptionsLoading = ref(false);
const terminalShellOptions = ref<TerminalShellCandidate[]>([]);
const GIT_DOWNLOAD_URL = "https://git-scm.com/downloads";
const NODE_DOWNLOAD_URL = "https://nodejs.org/en/download";
const RG_DOWNLOAD_URL = "https://github.com/BurntSushi/ripgrep/releases";
const hostUserAgent = typeof navigator !== "undefined" ? String(navigator.userAgent || "") : "";
const isWindowsHost = /windows/i.test(hostUserAgent);
const isMacHost = /macintosh|mac os x/i.test(hostUserAgent);
const terminalShellKindValue = computed(() => String(props.config.terminalShellKind || "auto"));
const terminalShellSelectOptions = computed(() =>
  terminalShellOptions.value.map((item) => ({ value: item.kind, label: item.label })),
);

// ========== 助理空间目录（shellWorkspaces system 级条目） ==========

const localFileSystemAvailable = getTransportCapabilities().localFileSystem;
const assistantSpaceStatus = ref("");
const assistantSpaceStatusError = ref(false);

type WorkspaceMigrationDecision = "migrate" | "skip" | "cancel";
const migrateWorkspaceDialog = ref<HTMLDialogElement | null>(null);
const pendingWorkspaceMigration = ref({ oldPath: "", newPath: "" });
const workspaceMigrationUi = ref({
  taskId: "",
  mode: "confirm" as "confirm" | "running" | "error",
  stage: "idle",
  message: "",
  processed: 0,
  total: 0,
  currentPath: "",
  error: "",
});
let resolveWorkspaceMigrationConfirm: ((value: WorkspaceMigrationDecision) => void) | null = null;
let workspaceMigrationProgressUnlisten: (() => void) | null = null;

const assistantSpacePath = computed(() => String(props.config.shellWorkspaces?.[0]?.path || "").trim());

const workspaceMigrationProgressValue = computed(() => {
  if (workspaceMigrationUi.value.total <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((workspaceMigrationUi.value.processed / workspaceMigrationUi.value.total) * 100)));
});
const workspaceMigrationStageLabel = computed(() => {
  const stage = workspaceMigrationUi.value.stage;
  if (stage === "scanning") return t("config.tools.migrateWorkspaceStageScanning");
  if (stage === "copying") return t("config.tools.migrateWorkspaceStageCopying");
  if (stage === "deleting") return t("config.tools.migrateWorkspaceStageDeleting");
  if (stage === "completed") return t("config.tools.migrateWorkspaceStageCompleted");
  if (stage === "failed") return t("config.tools.migrateWorkspaceStageFailed");
  return t("config.tools.migrateWorkspacePreparing");
});

function setAssistantSpaceStatus(text: string, isError = false) {
  assistantSpaceStatus.value = text;
  assistantSpaceStatusError.value = isError;
}

function requestWorkspaceMigrationConfirm(oldPath: string, newPath: string): Promise<WorkspaceMigrationDecision> {
  const dialog = migrateWorkspaceDialog.value;
  if (!dialog) return Promise.resolve("cancel");
  pendingWorkspaceMigration.value = { oldPath, newPath };
  workspaceMigrationUi.value = {
    taskId: "",
    mode: "confirm",
    stage: "idle",
    message: "",
    processed: 0,
    total: 0,
    currentPath: "",
    error: "",
  };
  return new Promise<WorkspaceMigrationDecision>((resolve) => {
    resolveWorkspaceMigrationConfirm = resolve;
    dialog.showModal();
  });
}

function finishWorkspaceMigrationConfirm(value: WorkspaceMigrationDecision) {
  const dialog = migrateWorkspaceDialog.value;
  if (dialog?.open && value !== "migrate") {
    dialog.close();
  }
  resolveWorkspaceMigrationConfirm?.(value);
  resolveWorkspaceMigrationConfirm = null;
}

function confirmWorkspaceMigration() {
  workspaceMigrationUi.value.mode = "running";
  workspaceMigrationUi.value.stage = "scanning";
  workspaceMigrationUi.value.message = t("config.tools.migrateWorkspacePreparing");
  finishWorkspaceMigrationConfirm("migrate");
}

function skipWorkspaceMigration() {
  finishWorkspaceMigrationConfirm("skip");
}

function cancelWorkspaceMigration() {
  if (workspaceMigrationUi.value.mode === "running") return;
  finishWorkspaceMigrationConfirm("cancel");
}

async function ensureWorkspaceMigrationListener() {
  if (workspaceMigrationProgressUnlisten) return;
  workspaceMigrationProgressUnlisten = onTransportNotification<{
    taskId: string;
    stage: string;
    processed: number;
    total: number;
    currentPath?: string | null;
    message: string;
    done: boolean;
    error?: string | null;
  }>("workspace.migrationProgress", (payload) => {
    if (!payload || payload.taskId !== workspaceMigrationUi.value.taskId) return;
    workspaceMigrationUi.value.stage = String(payload.stage || "");
    workspaceMigrationUi.value.message = String(payload.message || "");
    workspaceMigrationUi.value.processed = Number(payload.processed || 0);
    workspaceMigrationUi.value.total = Number(payload.total || 0);
    workspaceMigrationUi.value.currentPath = String(payload.currentPath || "");
    workspaceMigrationUi.value.error = String(payload.error || "");
    if (payload.error) {
      workspaceMigrationUi.value.mode = "error";
    }
  });
}

async function migrateWorkspaceWithProgress(oldPath: string, newPath: string): Promise<string> {
  await ensureWorkspaceMigrationListener();
  const taskId = `workspace-migration-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  workspaceMigrationUi.value.taskId = taskId;
  workspaceMigrationUi.value.mode = "running";
  workspaceMigrationUi.value.stage = "scanning";
  workspaceMigrationUi.value.message = t("config.tools.migrateWorkspacePreparing");
  workspaceMigrationUi.value.processed = 0;
  workspaceMigrationUi.value.total = 0;
  workspaceMigrationUi.value.currentPath = oldPath;
  workspaceMigrationUi.value.error = "";
  try {
    const migratedPath = await migrateTransportShellWorkspaceDirectory({ oldPath, newPath, taskId });
    const dialog = migrateWorkspaceDialog.value;
    if (dialog?.open) {
      dialog.close();
    }
    return migratedPath;
  } catch (error) {
    workspaceMigrationUi.value.mode = "error";
    workspaceMigrationUi.value.stage = "failed";
    workspaceMigrationUi.value.message = t("config.tools.migrateWorkspaceFailed");
    workspaceMigrationUi.value.error = toErrorMessage(error);
    throw error;
  }
}

// 修改助理空间目录：选目录 → 与已保存路径不同则弹窗（迁移/跳过/取消），语义与原工具页保存流程一致
function normalizeComparableDirectoryPath(path: string) {
  return String(path || "").trim().replace(/\\/g, "/").replace(/\/+$/g, "");
}

async function onAssistantSpacePicked(nextPathRaw: string) {
  const workspace = props.config.shellWorkspaces?.[0];
  const previousSavedPath = String(workspace?.path || "").trim();
  if (!workspace || !previousSavedPath) return;
  const nextPath = String(nextPathRaw || "").trim();
  const normalizedPreviousSavedPath = normalizeComparableDirectoryPath(previousSavedPath);
  const normalizedNextPath = normalizeComparableDirectoryPath(nextPath);
  if (!normalizedNextPath || normalizedPreviousSavedPath === normalizedNextPath) return;
  const decision = await requestWorkspaceMigrationConfirm(previousSavedPath, nextPath);
  if (decision === "cancel") return;
  if (decision === "migrate") {
    try {
      const migratedPath = await migrateWorkspaceWithProgress(previousSavedPath, nextPath);
      workspace.path = migratedPath;
      setAssistantSpaceStatus(t("config.tools.migrateWorkspaceDone", { path: migratedPath }));
    } catch {
      return;
    }
  } else {
    workspace.path = nextPath;
  }
  const saved = await Promise.resolve(props.saveConfigAction());
  if (!saved) {
    workspace.path = previousSavedPath;
    setAssistantSpaceStatus(t("config.chatSettings.assistantSpaceDirSaveFailed"), true);
  }
}

async function loadTerminalShellCandidates() {
  if (!isWindowsHost) return;
  terminalShellOptionsLoading.value = true;
  try {
    const payload = await invokeTauri<TerminalShellCandidatesResult>("list_terminal_shell_candidates");
    const options = Array.isArray(payload.options) ? payload.options : [];
    terminalShellOptions.value =
      options.length > 0
        ? options
        : [{ kind: "auto", label: "Auto", available: true }];
    const preferred = String(payload.preferredKind || "").trim();
    if (preferred) {
      props.config.terminalShellKind = preferred;
    } else if (!String(props.config.terminalShellKind || "").trim()) {
      props.config.terminalShellKind = "auto";
    }
  } catch {
    terminalShellOptions.value = [{ kind: "auto", label: "Auto", available: true }];
    if (!String(props.config.terminalShellKind || "").trim()) {
      props.config.terminalShellKind = "auto";
    }
  } finally {
    terminalShellOptionsLoading.value = false;
  }
}

// 终端 shell 类型没有独立保存按钮，改动后立即持久化，避免重启后配置丢失。
async function onTerminalShellKindChange(value: string) {
  const next = String(value || "auto").trim() || "auto";
  const previous = String(props.config.terminalShellKind || "auto").trim() || "auto";
  props.config.terminalShellKind = next;
  try {
    const saved = await Promise.resolve(props.saveConfigAction());
    if (!saved) {
      props.config.terminalShellKind = previous;
      console.warn("terminal shell kind save rejected");
    }
  } catch {
    props.config.terminalShellKind = previous;
    console.warn("terminal shell kind save failed");
  }
}

function onPythonExecutorInput(event: Event) {
  const target = event.target as HTMLInputElement | null;
  props.config.pythonExecutorPath = String(target?.value ?? "");
}

// 自动探测的 Python 路径由后端只探一次并写进配置；手填框未填时直接显示探测结果占位
const detectedPythonExecutorPath = ref("");
const pythonExecutorValue = computed(
  () => String(props.config.pythonExecutorPath || "") || detectedPythonExecutorPath.value,
);
const pythonExecutorPlaceholder = computed(() =>
  t("config.chatSettings.pythonExecutorPlaceholder"),
);

type ConfigWithDetectedPython = {
  pythonExecutorDetected?: {
    path?: string;
  };
};

async function loadPythonExecutorDetectedPath() {
  try {
    // 探测结果随配置读取返回；直接取已有配置字段，不依赖额外的宿主探测命令。
    const config = await invokeTauri<ConfigWithDetectedPython>("load_config");
    detectedPythonExecutorPath.value = String(config?.pythonExecutorDetected?.path || "").trim();
  } catch {
    detectedPythonExecutorPath.value = "";
  }
}

watch(
  () => props.savingConfig,
  (now, before) => {
    if (before && !now) void loadPythonExecutorDetectedPath();
  },
);

// 开机自启：桌面宿主专属能力，状态以系统注册项为准，不落配置
const canAutostart = canUseTransportAutostart();
const autostartEnabled = ref(false);
const autostartBusy = ref(false);

async function loadAutostart() {
  if (!canAutostart) return;
  try {
    autostartEnabled.value = await getTransportAutostartEnabled();
  } catch (error) {
    console.warn("读取开机自启状态失败", error);
  }
}

async function onAutostartChange(event: Event) {
  const target = event.target as HTMLInputElement | null;
  const next = target?.checked ?? false;
  const previous = autostartEnabled.value;
  autostartEnabled.value = next;
  autostartBusy.value = true;
  try {
    // 以系统返回的实际状态为准，避免界面与注册项不一致
    autostartEnabled.value = await setTransportAutostartEnabled(next);
  } catch (error) {
    autostartEnabled.value = previous;
    console.warn("设置开机自启失败", error);
  } finally {
    autostartBusy.value = false;
  }
}

// 桌面操作开关没有独立保存按钮，改动后立即持久化，避免重启后配置丢失。
async function onDesktopOperateChange(event: Event) {
  const target = event.target as HTMLInputElement | null;
  const next = target?.checked ?? false;
  props.config.desktopOperateEnabled = next;
  try {
    const saved = await Promise.resolve(props.saveConfigAction());
    if (!saved) {
      // 保存被拒绝时回滚开关状态，避免界面与实际配置不一致
      props.config.desktopOperateEnabled = !next;
      console.warn("desktop operate toggle save rejected");
    }
  } catch {
    props.config.desktopOperateEnabled = !next;
    console.warn("desktop operate toggle save failed");
  }
}

// ========== 环境提示条（常用设置页顶部汇总） ==========

type HostRuntimePrerequisites = {
  gitInstalled?: boolean;
  nodeInstalled?: boolean;
  rgInstalled?: boolean;
};

const hostRuntimePrerequisites = ref<HostRuntimePrerequisites>({});
const envScanning = ref(false);
const envInstallingKey = ref<string | null>(null);
const envLastCheckedText = ref("");
const canCheckHostEnvironment = canUseTransportHostRuntimeCheck();

const envNoticeItems = computed<EnvNoticeBarItem[]>(() => {
  if (!canCheckHostEnvironment) return [];
  const prereq = hostRuntimePrerequisites.value;
  const pythonReady = Boolean(
    String(props.config.pythonExecutorPath || "").trim() || detectedPythonExecutorPath.value.trim(),
  );
  return [
    {
      key: "git",
      label: t("config.envNotice.items.git.label"),
      hint: t("config.envNotice.items.git.hint"),
      action: t("config.envNotice.items.git.action"),
      installed: prereq.gitInstalled !== false,
    },
    {
      key: "node",
      label: t("config.envNotice.items.node.label"),
      hint: t("config.envNotice.items.node.hint"),
      action: t("config.envNotice.items.node.action"),
      installed: prereq.nodeInstalled !== false,
    },
    {
      key: "rg",
      label: t("config.envNotice.items.rg.label"),
      hint: t("config.envNotice.items.rg.hint"),
      action: t("config.envNotice.items.rg.action"),
      installed: prereq.rgInstalled !== false,
    },
    {
      key: "python",
      label: t("config.envNotice.items.python.label"),
      hint: t("config.envNotice.items.python.hint"),
      action: t("config.envNotice.items.python.action"),
      installed: pythonReady,
    },
  ];
});

async function refreshEnvNotices() {
  if (envScanning.value) return;
  envScanning.value = true;
  try {
    // 探测路径来自后端配置状态；Web / 侧边栏同样要显示，不随本机环境探测一起禁用。
    const prereqPromise = canCheckHostEnvironment
      ? getTransportHostRuntimePrerequisites<HostRuntimePrerequisites>().catch(() => null)
      : Promise.resolve(null);
    const [prereq] = await Promise.all([prereqPromise, loadPythonExecutorDetectedPath()]);
    if (canCheckHostEnvironment) {
      hostRuntimePrerequisites.value = prereq ?? {};
      envLastCheckedText.value = t("config.envNotice.checkedJustNow");
    }
  } finally {
    envScanning.value = false;
  }
}

function envDownloadUrl(kind: string): string {
  if (kind === "git") return GIT_DOWNLOAD_URL;
  if (kind === "node") return NODE_DOWNLOAD_URL;
  return RG_DOWNLOAD_URL;
}

async function choosePythonExecutorPath() {
  const selected = await openTransportFileDialog({
    multiple: false,
    directory: false,
    title: t("config.envNotice.items.python.dialogTitle"),
  });
  const path = typeof selected === "string" ? selected.trim() : "";
  if (path) {
    props.config.pythonExecutorPath = path;
    envLastCheckedText.value = t("config.envNotice.checkedJustNow");
  }
}

async function onEnvNoticeInstall(kind: string) {
  if (envInstallingKey.value) return;
  if (kind === "python") {
    await choosePythonExecutorPath();
    return;
  }
  const fallbackUrl = envDownloadUrl(kind);
  if (!isWindowsHost && !isMacHost) {
    void openTransportExternalUrl(fallbackUrl);
    return;
  }
  envInstallingKey.value = kind;
  try {
    await installTransportHostRuntimePrerequisite(kind);
    await refreshEnvNotices();
  } catch (error) {
    // 安装链路不可用时安静降级到官方下载页，不向用户显示失败文案。
    console.warn("[env-notice] 自动安装未完成，打开官方下载页", error);
    void openTransportExternalUrl(fallbackUrl);
  } finally {
    envInstallingKey.value = null;
  }
}

onMounted(() => {
  void loadTerminalShellCandidates();
  void loadAutostart();
  void loadMemoryProviderBindings();
  void refreshEnvNotices();
});
const templateGroups = computed<ConfigTemplateGroup[]>(() => [
  {
    key: "chat-input",
    title: t("config.chatSettings.chatGroupTitle"),
    rows: [{ key: "send-mode", items: [] }],
  },
  {
    key: "desktop-operate",
    title: t("config.chatSettings.desktopOperateTitle"),
    rows: [
      { key: "desktop-operate", items: [] },
    ],
  },
  {
    key: "default-models",
    title: t("config.chatSettings.defaultModelsTitle"),
    rows: [
      { key: "vision-api", items: [] },
      { key: "tool-review-api", items: [] },
      { key: "image-generation-model", items: [] },
      { key: "image-to-video-model", items: [] },
      { key: "stt-api", items: [] },
      { key: "stt-auto-send", items: [] },
      { key: "embedding-api", items: [] },
      { key: "rerank-api", items: [] },
    ],
  },
  {
    key: "voice",
    title: t("config.hotkey.voiceTitle"),
    rows: [
      ...(isWindowsHost ? [{ key: "background-wake", items: [] }] : []),
      { key: "min-record-seconds", items: [] },
      { key: "max-record-seconds", items: [] },
      { key: "record-test", items: [] },
      { key: "background-voice-keywords", items: [] },
      { key: "background-voice-mode", items: [] },
    ],
  },
  {
    key: "exec-terminal",
    title: t("config.chatSettings.workGroupTitle"),
    rows: [
      { key: "exec-terminal", items: [] },
      { key: "python-executor", items: [] },
      { key: "assistant-space-dir", items: [] },
    ],
  },
  // 开机自启仅桌面宿主可设，Web / VS Code 宿主整组隐藏
  ...(canAutostart
    ? [{
        key: "startup",
        title: t("config.chatSettings.startupTitle"),
        rows: [{ key: "autostart", items: [] }],
      }]
    : []),
]);
const imageGenerationModelOptions = computed(() =>
  deriveImageGenerationModelOptions(props.config.imageProviders || []),
);
const imageToVideoModelOptions = computed(() =>
  deriveImageGenerationModelOptions(props.config.imageProviders || []),
);
const imageGenerationSelectOptions = computed(() =>
  imageGenerationModelOptions.value.map((option) => ({ value: option.id, label: option.label })),
);
const imageToVideoSelectOptions = computed(() =>
  imageToVideoModelOptions.value.map((option) => ({ value: option.id, label: option.label })),
);
const sttSelectOptions = computed(() =>
  props.sttCapableApiConfigs.map((item) => ({ value: item.id, label: item.name })),
);

// ========== 记忆相关模型（嵌入 / 重排） ==========
const embeddingApiConfigId = ref("");
const rerankApiConfigId = ref("");
const embeddingBindingSaving = ref(false);
const rerankBindingSaving = ref(false);
const embeddingSelectOptions = computed(() =>
  props.config.apiConfigs
    .filter((api) => api.requestFormat === "openai_embedding" || api.requestFormat === "gemini_embedding")
    .map((api) => ({ value: api.id, label: api.name })),
);
const rerankSelectOptions = computed(() =>
  props.config.apiConfigs
    .filter((api) => api.requestFormat === "openai_rerank")
    .map((api) => ({ value: api.id, label: api.name })),
);

async function loadMemoryProviderBindings() {
  try {
    const result = await invokeTauri<{
      embeddingApiConfigId?: string | null;
      rerankApiConfigId?: string | null;
    }>("get_memory_provider_bindings");
    embeddingApiConfigId.value = result?.embeddingApiConfigId || "";
    rerankApiConfigId.value = result?.rerankApiConfigId || "";
  } catch (error) {
    console.warn("读取记忆模型绑定失败", error);
  }
}

async function onEmbeddingBindingChange(value: string) {
  const nextId = String(value || "").trim();
  if (embeddingBindingSaving.value || nextId === embeddingApiConfigId.value) return;
  const previous = embeddingApiConfigId.value;
  const api = props.config.apiConfigs.find((item) => item.id === nextId);
  if (nextId && !api) {
    notify(t("config.chatSettings.embeddingBindingSaveFailed", { error: nextId }), "error");
    return;
  }
  embeddingApiConfigId.value = nextId;
  embeddingBindingSaving.value = true;
  try {
    // 保存嵌入模型会同步重建记忆向量索引，耗时可能较长：期间禁用选择并显示全局提示
    const result = await invokeTauri<{ added: number; deleted: number; batchCount: number }>(
      "save_memory_embedding_binding",
      {
        input: {
          apiConfigId: nextId,
          modelName: api?.model || undefined,
          batchSize: 64,
        },
      },
    );
    if (nextId) {
      notify(
        t("config.memory.embeddingSyncSuccess", {
          added: result.added,
          deleted: result.deleted,
          batchCount: result.batchCount,
        }),
        "success",
      );
    } else {
      notify(t("config.memory.embeddingClosed"));
    }
  } catch (error) {
    embeddingApiConfigId.value = previous;
    notify(t("config.chatSettings.embeddingBindingSaveFailed", { error: toErrorMessage(error) }), "error");
  } finally {
    embeddingBindingSaving.value = false;
  }
}

async function onRerankBindingChange(value: string) {
  const nextId = String(value || "").trim();
  if (rerankBindingSaving.value || nextId === rerankApiConfigId.value) return;
  const previous = rerankApiConfigId.value;
  const api = props.config.apiConfigs.find((item) => item.id === nextId);
  if (nextId && !api) {
    notify(t("config.chatSettings.rerankBindingSaveFailed", { error: nextId }), "error");
    return;
  }
  rerankApiConfigId.value = nextId;
  rerankBindingSaving.value = true;
  try {
    await invokeTauri<{ status: string }>("save_memory_rerank_binding", {
      input: {
        apiConfigId: nextId,
        modelName: api?.model || undefined,
      },
    });
    notify(nextId ? t("config.memory.rerankSaved") : t("config.memory.rerankClosed"), nextId ? "success" : "default");
  } catch (error) {
    rerankApiConfigId.value = previous;
    notify(t("config.chatSettings.rerankBindingSaveFailed", { error: toErrorMessage(error) }), "error");
  } finally {
    rerankBindingSaving.value = false;
  }
}
const emit = defineEmits<{
  (e: "update:pdfReadMode", value: "text" | "image"): void;
  (e: "patchConversationApiSettings", value: ConversationApiSettingsPatch): void;
  (e: "patchChatSettings", value: ChatSettingsPatch): void;
  (e: "openUserProfile"): void;
  (e: "startHotkeyRecordTest"): void;
  (e: "stopHotkeyRecordTest"): void;
  (e: "playHotkeyRecordTest"): void;
  (e: "requestMicrophonePermission"): void;
  (e: "update:recordBackgroundWakeEnabled", value: boolean): void;
  (e: "update:minRecordSeconds", value: number): void;
  (e: "update:maxRecordSeconds", value: number): void;
  (e: "update:backgroundVoiceScreenshotKeywords", value: string): void;
  (e: "update:backgroundVoiceScreenshotMode", value: "desktop" | "focused_window"): void;
}>();

function onMinRecordSecondsInput(event: Event) {
  const raw = Number((event.target as HTMLInputElement).value);
  emit("update:minRecordSeconds", raw);
}

function onMaxRecordSecondsInput(event: Event) {
  const raw = Number((event.target as HTMLInputElement).value);
  emit("update:maxRecordSeconds", raw);
}

const microphonePermissionLabel = computed(() => {
  if (props.microphonePermissionState === "granted") return t("config.hotkey.microphonePermissionGranted");
  if (props.microphonePermissionState === "denied") return t("config.hotkey.microphonePermissionDenied");
  if (props.microphonePermissionState === "prompt") return t("config.hotkey.microphonePermissionPrompt");
  if (props.microphonePermissionState === "unsupported") return t("config.hotkey.microphonePermissionUnsupported");
  return t("config.hotkey.microphonePermissionUnknown");
});

const SEND_MODE_STORAGE_KEY = "easy_call.send_mode.v1";
const sendMode = ref<"enter" | "ctrl_enter">("enter");
try {
  if (window.localStorage.getItem(SEND_MODE_STORAGE_KEY) === "ctrl_enter") {
    sendMode.value = "ctrl_enter";
  }
} catch {
  // localStorage 不可用时沿用默认发送方式
}

const sendModeSelectOptions = computed<PaiSelectOption[]>(() => [
  { value: "enter", label: t("chat.sendModeEnter") },
  { value: "ctrl_enter", label: t("chat.sendModeCtrlEnter") },
]);

function onSendModeChange(value: unknown) {
  const next = String(value || "");
  if (next !== "enter" && next !== "ctrl_enter") return;
  sendMode.value = next;
  try {
    window.localStorage.setItem(SEND_MODE_STORAGE_KEY, next);
  } catch {
    // localStorage 不可用时仅保留内存态
  }
}

const backgroundVoiceScreenshotKeywordsDraft = ref(String(props.backgroundVoiceScreenshotKeywords || ""));

watch(
  () => props.backgroundVoiceScreenshotKeywords,
  (value) => {
    backgroundVoiceScreenshotKeywordsDraft.value = String(value || "");
  },
);

const backgroundVoiceScreenshotDirty = computed(
  () => backgroundVoiceScreenshotKeywordsDraft.value !== String(props.backgroundVoiceScreenshotKeywords || ""),
);

const backgroundVoiceScreenshotModeOptions = computed(() => [
  { value: "desktop" as const, label: t("config.chatSettings.backgroundVoiceScreenshotModeDesktop") },
  { value: "focused_window" as const, label: t("config.chatSettings.backgroundVoiceScreenshotModeFocusedWindow") },
]);

function saveBackgroundVoiceScreenshotSettings() {
  const keywords = backgroundVoiceScreenshotKeywordsDraft.value.replace(/，/g, ",");
  backgroundVoiceScreenshotKeywordsDraft.value = keywords;
  emit("update:backgroundVoiceScreenshotKeywords", keywords);
  emit("patchChatSettings", {
    backgroundVoiceScreenshotKeywords: keywords,
  });
}

function onBackgroundVoiceScreenshotModeChange(value: "desktop" | "focused_window") {
  emit("update:backgroundVoiceScreenshotMode", value);
  emit("patchChatSettings", {
    backgroundVoiceScreenshotMode: value,
  });
}

function onVisionSelect(value: string) {
  props.config.visionApiConfigId = value || undefined;
  emit("patchConversationApiSettings", {
    visionApiConfigId: props.config.visionApiConfigId ?? null,
  });
}

function onToolReviewSelect(value: string) {
  props.config.toolReviewApiConfigId = value || undefined;
  emit("patchConversationApiSettings", {
    toolReviewApiConfigId: props.config.toolReviewApiConfigId ?? null,
  });
}

// 图片生成模型没有独立保存按钮，改动后立即持久化，避免重启后配置丢失。
async function onImageGenerationSelectChange(value: string) {
  const next = value || undefined;
  const previous = props.config.imageGenerationModelId;
  props.config.imageGenerationModelId = next;
  try {
    const saved = await Promise.resolve(props.saveConfigAction());
    if (!saved) {
      props.config.imageGenerationModelId = previous;
      console.warn("image generation model save rejected");
    }
  } catch {
    props.config.imageGenerationModelId = previous;
    console.warn("image generation model save failed");
  }
}

async function onImageToVideoSelectChange(value: string) {
  const next = value || undefined;
  const previous = props.config.imageToVideoModelId;
  props.config.imageToVideoModelId = next;
  try {
    const saved = await Promise.resolve(props.saveConfigAction());
    if (!saved) {
      props.config.imageToVideoModelId = previous;
      console.warn("image to video model save rejected");
    }
  } catch {
    props.config.imageToVideoModelId = previous;
    console.warn("image to video model save failed");
  }
}

function onSttSelectChange(value: string) {
  const selected = value || undefined;
  props.config.sttApiConfigId = selected;
  if (!selected) {
    props.config.sttAutoSend = false;
  }
  emit("patchConversationApiSettings", {
    sttApiConfigId: props.config.sttApiConfigId ?? null,
    sttAutoSend: !!props.config.sttAutoSend,
  });
}

function onSttAutoSendChange(event: Event) {
  if (!props.config.sttApiConfigId) {
    props.config.sttAutoSend = false;
    emit("patchConversationApiSettings", {
      sttApiConfigId: null,
      sttAutoSend: false,
    });
    return;
  }
  props.config.sttAutoSend = (event.target as HTMLInputElement).checked;
  emit("patchConversationApiSettings", {
    sttAutoSend: !!props.config.sttAutoSend,
  });
}
</script>
