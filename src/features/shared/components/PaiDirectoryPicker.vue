<template>
  <div class="min-w-0">
    <PopoverRoot v-model:open="open">
      <PopoverTrigger v-if="$slots.trigger" as-child>
        <slot name="trigger" :open="open" />
      </PopoverTrigger>
      <PopoverTrigger v-else as-child>
        <button
          type="button"
          class="input input-bordered input-sm w-full min-w-0 cursor-pointer justify-between gap-2 text-left"
          :class="{ 'text-base-content/50': !displayPath }"
          :disabled="disabled"
          :title="modelValue || placeholder"
        >
          <span class="flex min-w-0 flex-1 items-center gap-2">
            <AppIcon name="folder" class="h-4 w-4 shrink-0 text-base-content/65" />
            <span class="min-w-0 flex-1 truncate font-mono text-xs" :class="{ 'font-sans': !displayPath }">
              {{ displayPath || placeholder }}
            </span>
          </span>
          <AppIcon name="chevron-down" class="h-4 w-4 shrink-0 text-base-content/60 transition-transform" :class="{ 'rotate-180': open }" />
        </button>
      </PopoverTrigger>
      <PopoverPortal>
        <PopoverContent
          side="bottom"
          align="start"
          :side-offset="6"
          :collision-padding="12"
          :avoid-collisions="true"
          class="z-[1300] flex flex-col overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl outline-none"
          :style="panelStyle"
          :data-theme="teleportTheme"
          data-pai-floating-layer
          @open-auto-focus.prevent
          @close-auto-focus.prevent
        >
          <div class="flex shrink-0 items-center gap-1 border-b border-base-300/60 px-3 py-2.5">
            <button
              type="button"
              class="btn btn-md btn-ghost btn-square shrink-0"
              :disabled="loading || !parentPath"
              :title="t('chat.directoryPicker.up')"
              :aria-label="t('chat.directoryPicker.up')"
              @click="goUp"
            >
              <AppIcon name="arrow-up" class="h-4 w-4" />
            </button>
            <button
              type="button"
              class="btn btn-md btn-ghost btn-square shrink-0"
              :disabled="loading"
              :title="t('chat.directoryPicker.refresh')"
              :aria-label="t('chat.directoryPicker.refresh')"
              @click="refresh"
            >
              <AppIcon name="refresh-cw" class="h-4 w-4" :class="{ 'animate-spin': loading }" />
            </button>
            <BreadcrumbAddressBar
              class="min-w-0 flex-1"
              :path="currentPath"
              :disabled="loading"
              @navigate="navigateTo"
              @submit="navigateTo"
            />
            <button
              v-if="localFileSystemAvailable"
              type="button"
              class="btn btn-md btn-ghost btn-square shrink-0"
              :disabled="loading || creatingFolder || !currentPath"
              :title="t('chat.directoryPicker.newFolder')"
              :aria-label="t('chat.directoryPicker.newFolder')"
              @click="openNewFolder"
            >
              <AppIcon name="folder-plus" class="h-4 w-4" />
              <span class="sr-only">{{ t("chat.directoryPicker.newFolder") }}</span>
            </button>
          </div>

          <div v-if="showNewFolder" class="flex shrink-0 flex-col gap-1 border-b border-base-300/60 bg-base-200/30 px-3 py-2">
            <div class="flex items-center gap-2">
              <input
                ref="newFolderInput"
                v-model="newFolderName"
                type="text"
                class="input input-bordered input-sm min-w-0 flex-1"
                :placeholder="t('chat.directoryPicker.newFolderPlaceholder')"
                :disabled="creatingFolder"
                @keydown.enter.prevent="confirmNewFolder"
                @keydown.esc.prevent="cancelNewFolder"
              />
              <button
                type="button"
                class="btn btn-md btn-primary shrink-0"
                :disabled="creatingFolder || !newFolderName.trim() || !currentPath"
                @click="confirmNewFolder"
              >
                {{ creatingFolder ? t("chat.directoryPicker.newFolderCreating") : t("chat.directoryPicker.newFolderConfirm") }}
              </button>
              <button
                type="button"
                class="btn btn-md btn-ghost shrink-0"
                :disabled="creatingFolder"
                @click="cancelNewFolder"
              >
                {{ t("common.cancel") }}
              </button>
            </div>
            <div v-if="newFolderError" class="px-1 text-xs text-error">{{ newFolderError }}</div>
          </div>

          <OverlayScrollArea class="h-56 min-h-0 shrink overflow-hidden" scroller-class="h-full">
            <div class="p-1">
              <div v-if="loading" class="flex items-center gap-2 px-2.5 py-2.5 text-sm text-base-content/65">
                <span class="loading loading-spinner loading-xs"></span>
                {{ t("chat.directoryPicker.loading") }}
              </div>
              <div v-else-if="errorText" class="px-2.5 py-2.5 text-sm text-error">{{ errorText }}</div>
              <div
                v-else-if="directories.length === 0"
                class="flex min-h-52 flex-col items-center justify-center gap-1.5 px-6 py-8 text-center"
              >
                <span class="mb-1 flex size-9 items-center justify-center rounded-field border border-base-300 bg-base-200/40 text-base-content/65">
                  <AppIcon name="folder" class="h-4 w-4" />
                </span>
                <span class="text-sm font-medium text-base-content/85">
                  {{ currentPath ? t("chat.directoryPicker.emptyNoSubDirs") : t("chat.directoryPicker.emptyNoDrives") }}
                </span>
                <span class="text-xs text-base-content/55">
                  {{
                    currentPath
                      ? localFileSystemAvailable
                        ? t("chat.directoryPicker.emptyNoSubDirsHint")
                        : t("chat.directoryPicker.emptySelectCurrentHint")
                      : t("chat.directoryPicker.emptyNoDrivesHint")
                  }}
                </span>
              </div>
              <template v-else>
                <button
                  v-for="item in directories"
                  :key="item.path"
                  type="button"
                  class="group flex min-h-8 w-full items-center gap-2 rounded-field px-2.5 py-1 text-left text-sm transition-colors hover:bg-base-200 focus-visible:bg-base-200"
                  :title="item.path"
                  @click="enterDirectory(item.path)"
                >
                  <AppIcon name="folder" class="h-4 w-4 shrink-0 text-base-content/65 group-hover:text-base-content/85" />
                  <span class="min-w-0 flex-1 truncate">{{ item.name }}</span>
                  <AppIcon
                    name="chevron-right"
                    class="size-3 shrink-0 text-base-content/45 opacity-0 transition-all group-hover:translate-x-0.5 group-hover:opacity-100 group-focus-visible:opacity-100"
                  />
                </button>
              </template>
            </div>
          </OverlayScrollArea>

          <div class="flex shrink-0 items-center justify-between gap-2 border-t border-base-300/60 px-3 py-2.5">
            <div class="flex min-w-0 items-center gap-1">
              <button
                v-if="localPathPickerAvailable"
                type="button"
                class="btn btn-md btn-ghost text-base-content/80 hover:text-base-content"
                :disabled="loading || creatingFolder"
                @click="useSystemPicker"
              >
                <AppIcon name="folder-open" class="h-4 w-4" />
                {{ t("chat.directoryPicker.useSystemPicker") }}
              </button>
            </div>
            <div class="flex shrink-0 items-center gap-1">
              <button type="button" class="btn btn-md btn-ghost" @click="open = false">
                {{ t("common.cancel") }}
              </button>
              <button
                type="button"
                class="btn btn-md btn-primary"
                :disabled="!currentPath || loading || creatingFolder || !!errorText"
                @click="confirmSelection"
              >
                {{ t("chat.directoryPicker.confirm") }}
              </button>
            </div>
          </div>
        </PopoverContent>
      </PopoverPortal>
    </PopoverRoot>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { PopoverContent, PopoverPortal, PopoverRoot, PopoverTrigger } from "reka-ui";
import AppIcon from "./AppIcon.vue";
import BreadcrumbAddressBar from "./BreadcrumbAddressBar.vue";
import OverlayScrollArea from "./OverlayScrollArea.vue";
import { getTransportCapabilities, invokeTauri, openTransportFileDialog } from "../../../services/tauri-api";
import { useTeleportTheme } from "../../../themes/use-teleport-theme";

type DirectoryItem = {
  path: string;
  name: string;
};

const props = withDefaults(defineProps<{
  modelValue: string;
  placeholder?: string;
  disabled?: boolean;
  theme?: string;
}>(), {
  placeholder: "",
  disabled: false,
  theme: "",
});

const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
  (e: "select", value: string): void;
}>();

const { t } = useI18n();
const open = ref(false);
const currentPath = ref("");
const directories = ref<DirectoryItem[]>([]);
const loading = ref(false);
const errorText = ref("");
const showNewFolder = ref(false);
const newFolderName = ref("");
const newFolderError = ref("");
const creatingFolder = ref(false);
const newFolderInput = ref<HTMLInputElement | null>(null);
let requestSeq = 0;

const transportCapabilities = getTransportCapabilities();
const localFileSystemAvailable = transportCapabilities.localFileSystem;
const localPathPickerAvailable = transportCapabilities.localPathPicker;
const teleportTheme = useTeleportTheme(() => props.theme);

const displayPath = computed(() => String(props.modelValue || "").trim());

const panelStyle = computed(() => ({
  width: "min(30rem, var(--reka-popover-content-available-width))",
  maxWidth: "var(--reka-popover-content-available-width)",
  maxHeight: "min(28rem, var(--reka-popover-content-available-height))",
}));

const parentPath = computed(() => {
  const normalized = String(currentPath.value || "").trim().replace(/[\\/]+$/, "");
  if (!normalized) return "";
  if (/^[A-Za-z]:$/.test(normalized) || normalized === "/") return "";
  const lastSlash = Math.max(normalized.lastIndexOf("/"), normalized.lastIndexOf("\\"));
  if (lastSlash < 0) return "";
  if (lastSlash === 0) return normalized.slice(0, 1);
  const candidate = normalized.slice(0, lastSlash);
  if (/^[A-Za-z]:$/.test(candidate)) return `${candidate}/`;
  if (/^[A-Za-z]:[\\/]/.test(normalized) && lastSlash === 2) {
    return normalized.slice(0, lastSlash + 1);
  }
  return candidate || "/";
});

function normalizeDirectoryItem(entry: unknown): DirectoryItem | null {
  const raw = entry as Partial<DirectoryItem> | null;
  const path = String(raw?.path || "").trim();
  const name = String(raw?.name || "").trim();
  if (!path || !name) return null;
  return { path, name };
}

async function loadDirectory(target: string) {
  const nextSeq = ++requestSeq;
  const raw = String(target || "").trim();
  loading.value = true;
  errorText.value = "";
  try {
    const payload = await invokeTauri<{ path?: string; name?: string; directories?: unknown[]; entries?: unknown[] }>(
      "workspace.directory.list",
      { path: raw },
    );
    if (nextSeq !== requestSeq) return;
    const rawList = Array.isArray(payload?.directories)
      ? payload.directories
      : Array.isArray(payload?.entries)
        ? payload.entries
        : [];
    directories.value = rawList
      .map(normalizeDirectoryItem)
      .filter((item): item is DirectoryItem => item !== null);
    currentPath.value = String(payload?.path || raw || "").trim();
  } catch (error) {
    if (nextSeq !== requestSeq) return;
    directories.value = [];
    errorText.value = error instanceof Error ? error.message : String(error);
  } finally {
    if (nextSeq === requestSeq) loading.value = false;
  }
}

function navigateTo(path: string) {
  const normalized = String(path || "").trim();
  if (!normalized) return;
  void loadDirectory(normalized);
}

function enterDirectory(path: string) {
  navigateTo(path);
}

function goUp() {
  const target = parentPath.value;
  if (!target) return;
  void loadDirectory(target);
}

function refresh() {
  void loadDirectory(currentPath.value);
}

async function cancelNewFolder() {
  if (creatingFolder.value) return;
  showNewFolder.value = false;
  newFolderName.value = "";
  newFolderError.value = "";
}

function openNewFolder() {
  if (!localFileSystemAvailable || !currentPath.value || creatingFolder.value) return;
  showNewFolder.value = true;
  newFolderName.value = "";
  newFolderError.value = "";
  void nextTick(() => newFolderInput.value?.focus());
}

async function confirmNewFolder() {
  const name = newFolderName.value.trim();
  if (!name || !currentPath.value || creatingFolder.value) return;
  creatingFolder.value = true;
  newFolderError.value = "";
  try {
    const payload = await invokeTauri<{ path?: string; name?: string }>("workspace.directory.create", {
      parentPath: currentPath.value,
      name,
    });
    const createdPath = String(payload?.path || "").trim();
    showNewFolder.value = false;
    newFolderName.value = "";
    if (createdPath) {
      currentPath.value = createdPath;
      await loadDirectory(createdPath);
    } else {
      await loadDirectory(currentPath.value);
    }
  } catch (error) {
    newFolderError.value = error instanceof Error ? error.message : String(error);
  } finally {
    creatingFolder.value = false;
  }
}

async function useSystemPicker() {
  if (loading.value || creatingFolder.value) return;
  try {
    const picked = await openTransportFileDialog({
      directory: true,
      title: t("chat.directoryPicker.title"),
      defaultPath: String(currentPath.value || props.modelValue || "").trim() || undefined,
    });
    const raw = Array.isArray(picked) ? String(picked[0] || "").trim() : String(picked || "").trim();
    if (!raw) return;
    emitSelection(raw);
  } catch (error) {
    errorText.value = error instanceof Error ? error.message : t("chat.directoryPicker.systemPickerFailed");
  }
}

function emitSelection(path: string) {
  const normalized = String(path || "").trim();
  if (!normalized) return;
  open.value = false;
  emit("update:modelValue", normalized);
  emit("select", normalized);
}

function confirmSelection() {
  emitSelection(currentPath.value);
}

watch(open, (isOpen) => {
  if (!isOpen) {
    requestSeq += 1;
    loading.value = false;
    showNewFolder.value = false;
    newFolderName.value = "";
    newFolderError.value = "";
    creatingFolder.value = false;
    return;
  }
  currentPath.value = displayPath.value;
  directories.value = [];
  errorText.value = "";
  showNewFolder.value = false;
  newFolderName.value = "";
  newFolderError.value = "";
  void loadDirectory(currentPath.value);
});
</script>
