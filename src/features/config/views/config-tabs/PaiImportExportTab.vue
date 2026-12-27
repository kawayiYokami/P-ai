<template>
  <div class="space-y-5">
    <div class="flex flex-col gap-3 md:flex-row md:items-start md:justify-between">
      <div class="flex min-w-0 items-start gap-3">
        <div class="flex shrink-0 items-center justify-center rounded-box bg-info/15 p-3 text-info">
          <AppIcon name="arrow-left-right" class="h-6 w-6" />
        </div>
        <div class="min-w-0">
          <div class="text-sm font-semibold">{{ t("config.migration.pageTitle") }}</div>
        </div>
      </div>
    </div>

    <div class="grid grid-cols-1 gap-5">
      <ConfigGroup :title="t('config.migration.exportTitle')">
        <div class="flex flex-col gap-5 py-3">
          <div class="flex items-start gap-4">
            <div class="flex items-center justify-center rounded-box bg-info/15 p-3 text-info">
              <AppIcon name="download" class="h-6 w-6" />
            </div>
          </div>

          <div class="rounded-box border border-info/25 bg-info/10 px-4 py-3 text-sm text-base-content">
            <div class="flex items-center gap-3">
              <div class="flex items-center justify-center rounded-full bg-info/20 px-2 py-1 text-sm font-bold text-info">i</div>
              <span>{{ t("config.migration.exportNotice") }}</span>
            </div>
          </div>

          <label class="grid w-full gap-2">
            <span class="text-sm font-medium">{{ t("config.migration.password") }}</span>
            <label class="input input-bordered flex w-full items-center gap-3">
              <input
                v-model.trim="exportPassword"
                :type="showExportPassword ? 'text' : 'password'"
                class="min-w-0 grow"
                :placeholder="t('config.migration.passwordPlaceholder')"
              />
              <button type="button" class="btn btn-ghost btn-md btn-square" @click="showExportPassword = !showExportPassword">
                <AppIcon name="eye-off" v-if="showExportPassword" class="size-4" />
                <AppIcon name="eye" v-else class="size-4" />
              </button>
            </label>
          </label>

          <button
            class="btn btn-primary w-full"
            :disabled="busy || !canExport"
            @click="handleExport"
          >
            {{ t("config.migration.exportAction") }}
          </button>

          <div v-if="exportMessage" class="alert" :class="exportMessageIsError ? 'alert-error' : 'alert-success'">
            <span>{{ exportMessage }}</span>
          </div>
        </div>
      </ConfigGroup>

      <ConfigGroup :title="t('config.migration.importTitle')">
        <div class="flex flex-col gap-5 py-3">
          <div class="flex items-start gap-4">
            <div class="flex items-center justify-center rounded-box bg-success/15 p-3 text-success">
              <AppIcon name="upload" class="h-6 w-6" />
            </div>
          </div>

          <div class="rounded-box border border-info/25 bg-info/10 px-4 py-3 text-sm text-base-content">
            <div class="flex items-center gap-3">
              <div class="flex items-center justify-center rounded-full bg-info/20 px-2 py-1 text-sm font-bold text-info">i</div>
              <span>{{ t("config.migration.importNotice") }}</span>
            </div>
          </div>

          <button
            type="button"
            class="flex w-full flex-col items-center justify-center rounded-box border-2 border-dashed border-base-300 bg-base-100 px-6 py-8 text-center transition hover:border-primary/50 hover:bg-primary/5 disabled:cursor-not-allowed disabled:opacity-60"
            :disabled="busy"
            @click="handleSelectImportPackage"
          >
            <AppIcon name="upload" class="mb-4 h-12 w-12 text-base-content/45" />
            <div class="text-base font-semibold">{{ t("config.migration.importUploadTitle") }}</div>
            <div class="mt-2 whitespace-pre-line text-sm opacity-70">{{ t("config.migration.importUploadHint") }}</div>
          </button>

          <label v-if="needImportPassword" class="grid w-full gap-2">
            <span class="text-sm font-medium">{{ t("config.migration.decryptPassword") }}</span>
            <label class="input input-bordered flex w-full items-center gap-3">
              <input
                v-model.trim="importPassword"
                :type="showImportPassword ? 'text' : 'password'"
                class="min-w-0 grow"
                :placeholder="t('config.migration.decryptPasswordPlaceholder')"
              />
              <button type="button" class="btn btn-ghost btn-md btn-square" @click="showImportPassword = !showImportPassword">
                <AppIcon name="eye-off" v-if="showImportPassword" class="size-4" />
                <AppIcon name="eye" v-else class="size-4" />
              </button>
            </label>
          </label>

          <button
            v-if="needImportPassword"
            class="btn btn-primary w-full"
            :disabled="busy || importPassword.length === 0"
            @click="handlePreviewImport"
          >
            {{ t("config.migration.previewWithPasswordAction") }}
          </button>

          <div v-if="previewResult" class="rounded-box border border-base-300 bg-base-100 p-5">
            <div class="mb-4 text-base font-semibold">{{ t("config.migration.previewTitle") }}</div>
            <div class="grid grid-cols-1 gap-3 text-sm md:grid-cols-2">
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.packageVersion", { version: previewResult.packageVersion }) }}</div>
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.memoryAdded", { count: previewResult.memoryAddedCount }) }}</div>
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.memoryMerged", { count: previewResult.memoryMergedCount }) }}</div>
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.providerAdded", { count: previewResult.providerAddedCount }) }}</div>
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.providerUpdated", { count: previewResult.providerUpdatedCount }) }}</div>
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.apiConfigAdded", { count: previewResult.apiConfigAddedCount }) }}</div>
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.apiConfigUpdated", { count: previewResult.apiConfigUpdatedCount }) }}</div>
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.oauthFileCount", { count: previewResult.oauthFileCount }) }}</div>
              <div class="rounded-box bg-base-200/60 p-4">{{ t("config.migration.avatarFileCount", { count: previewResult.avatarFileCount }) }}</div>
            </div>

            <div class="alert alert-warning mt-4">
              <span>{{ t("config.migration.importWarning") }}</span>
            </div>

            <div class="mt-4 flex justify-end">
              <button class="btn btn-primary" :disabled="busy" @click="handleApplyImport">
                {{ t("config.migration.applyAction") }}
              </button>
            </div>
          </div>

          <div v-if="importMessage" class="alert" :class="importMessageIsError ? 'alert-error' : 'alert-success'">
            <span>{{ importMessage }}</span>
          </div>
        </div>
      </ConfigGroup>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import ConfigGroup from "../../components/ConfigGroup.vue";
import {
  applyTransportConfigMigrationPackage,
  exportTransportConfigMigrationPackage,
  pickTransportConfigMigrationPackage,
  previewTransportConfigMigrationPackage,
  type TransportConfigMigrationPackageSelection,
} from "../../../../services/tauri-api";
import { toErrorMessage } from "../../../../utils/error";

type MigrationPreviewResult = {
  previewId: string;
  packageVersion: string;
  memoryAddedCount: number;
  memoryMergedCount: number;
  providerAddedCount: number;
  providerUpdatedCount: number;
  apiConfigAddedCount: number;
  apiConfigUpdatedCount: number;
  oauthFileCount: number;
  avatarFileCount: number;
};

const { t } = useI18n();

const busy = ref(false);
const exportPassword = ref("");
const importPassword = ref("");
const previewResult = ref<MigrationPreviewResult | null>(null);
const exportMessage = ref("");
const exportMessageIsError = ref(false);
const importMessage = ref("");
const importMessageIsError = ref(false);
const showExportPassword = ref(false);
const showImportPassword = ref(false);
const needImportPassword = ref(false);
const selectedImportPackage = ref<TransportConfigMigrationPackageSelection | null>(null);
const PASSWORD_REQUIRED_CODE = "MIGRATION_PASSWORD_REQUIRED";

const canExport = computed(() => exportPassword.value.length >= 6);

function setExportMessage(text: string, isError = false) {
  exportMessage.value = text;
  exportMessageIsError.value = isError;
}

function setImportMessage(text: string, isError = false) {
  importMessage.value = text;
  importMessageIsError.value = isError;
}

async function handleExport() {
  busy.value = true;
  previewResult.value = null;
  exportMessage.value = "";
  try {
    const result = await exportTransportConfigMigrationPackage({
      password: exportPassword.value,
    });
    setExportMessage(t("config.migration.exportSuccess", { path: result.path }));
  } catch (error) {
    setExportMessage(toErrorMessage(error), true);
  } finally {
    busy.value = false;
  }
}

async function handleSelectImportPackage() {
  selectedImportPackage.value = null;
  importPassword.value = "";
  needImportPassword.value = false;
  previewResult.value = null;
  const selected = await pickTransportConfigMigrationPackage();
  if (!selected) {
    setImportMessage(t("config.migration.importCancelled"));
    return;
  }
  selectedImportPackage.value = selected;
  await handlePreviewImport();
}

async function handlePreviewImport() {
  if (!selectedImportPackage.value) {
    setImportMessage(t("config.migration.importCancelled"));
    return;
  }
  busy.value = true;
  importMessage.value = "";
  try {
    const input = {
      ...selectedImportPackage.value,
      password: importPassword.value,
    };
    previewResult.value = await previewTransportConfigMigrationPackage<MigrationPreviewResult>(input);
    needImportPassword.value = false;
    setImportMessage(t("config.migration.previewSuccess"));
  } catch (error) {
    previewResult.value = null;
    const raw = error as { code?: string; type?: string } | undefined;
    const text = toErrorMessage(error);
    if (
      raw?.code === PASSWORD_REQUIRED_CODE
      || raw?.type === PASSWORD_REQUIRED_CODE
      || text.includes(PASSWORD_REQUIRED_CODE)
      || text.includes("需要密码")
    ) {
      needImportPassword.value = true;
    }
    setImportMessage(text, true);
  } finally {
    busy.value = false;
  }
}

async function handleApplyImport() {
  if (!previewResult.value) return;
  busy.value = true;
  try {
    await applyTransportConfigMigrationPackage(previewResult.value.previewId);
    setImportMessage(t("config.migration.applySuccess"));
  } catch (error) {
    setImportMessage(toErrorMessage(error), true);
  } finally {
    busy.value = false;
  }
}
</script>
