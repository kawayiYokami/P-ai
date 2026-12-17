<template>
  <ConfigTemplate :model-value="templateValues" :groups="templateGroups">
    <template #row-network-enabled>
      <div class="flex min-w-0 items-center justify-between gap-4">
        <div class="min-w-0">
          <div class="text-sm">{{ t("config.networkAccess.enabled") }}</div>
          <div class="mt-1 text-xs" :class="statusLineTone">{{ statusLineText }}</div>
        </div>
        <div class="flex shrink-0 items-center gap-2">
          <button
            v-if="settingsDirty"
            class="btn btn-md btn-primary shrink-0"
            :disabled="props.savingConfig"
            @click="saveSettings"
          >
            <AppIcon name="save" class="h-4 w-4" />
            {{ props.savingConfig ? t("common.saving") : t("common.save") }}
          </button>
          <input
            type="checkbox"
            class="toggle toggle-sm toggle-primary shrink-0"
            :checked="networkAccessEnabled"
            :disabled="props.savingConfig"
            @change="updateEnabled"
          />
        </div>
      </div>
    </template>

    <template #row-network-credentials>
      <div class="grid min-w-0 gap-3">
        <ConfigRowField :label="t('config.networkAccess.port')">
          <input
            class="input input-bordered input-sm w-40 font-mono"
            type="number"
            min="1024"
            max="65535"
            :disabled="props.savingConfig"
            :value="portInput"
            @input="updatePort"
          />
        </ConfigRowField>

        <ConfigRowField :label="t('config.networkAccess.remotePassword')">
          <button
            class="btn btn-md btn-ghost shrink-0"
            :disabled="!networkAccessEnabled"
            :title="t('config.networkAccess.regeneratePassword')"
            @click="regeneratePassword"
          >
            <AppIcon name="key-round" class="h-4 w-4" />
          </button>
          <button
            class="btn btn-md btn-ghost shrink-0"
            :disabled="!passwordInput || !webInfo?.enabled"
            :title="t('common.copy')"
            @click="copyText(passwordInput)"
          >
            <AppIcon name="copy" class="h-4 w-4" />
          </button>
          <input
            class="input input-bordered input-sm w-48 font-mono"
            :disabled="!networkAccessEnabled"
            :value="passwordInput"
            :placeholder="webInfo?.remotePassword || ''"
            @input="updatePassword"
          />
        </ConfigRowField>
      </div>
    </template>

    <template #row-network-addresses>
      <div class="grid min-w-0 gap-2">
        <div class="flex min-w-0 items-center justify-between gap-4">
          <div class="text-sm">{{ t("config.networkAccess.addressesTitle") }}</div>
          <button
            class="btn btn-md btn-ghost shrink-0"
            :disabled="allAddresses.length === 0"
            @click="copyText(allAddresses.join('\n'))"
          >
            <AppIcon name="copy" class="h-4 w-4" />
            <span class="text-xs">{{ t("config.networkAccess.copyAll") }}</span>
          </button>
        </div>
        <div v-if="webInfo?.enabled === false" class="text-xs text-base-content/60">
          {{ t("config.networkAccess.disabled") }}
        </div>
        <div v-else class="grid gap-2">
          <div class="flex min-w-0 items-start gap-3">
            <div class="w-16 shrink-0 pt-1 text-xs text-base-content/60">{{ t("config.networkAccess.localGroup") }}</div>
            <div v-if="localUrls.length > 0" class="grid min-w-0 flex-1 gap-1">
              <div v-for="(url, index) in localUrls" :key="url" class="flex min-w-0 items-center justify-between gap-2">
                <div class="min-w-0 break-all font-mono text-xs text-base-content/70">{{ url }}</div>
                <div class="flex shrink-0 items-center gap-1">
                  <button
                    v-if="index === 0"
                    class="btn btn-sm btn-ghost"
                    :title="t('config.networkAccess.open')"
                    @click="openUrl(url)"
                  >
                    <AppIcon name="external-link" class="h-4 w-4" />
                    <span class="text-xs">{{ t("config.networkAccess.open") }}</span>
                  </button>
                  <button class="btn btn-sm btn-ghost" :title="t('common.copy')" @click="copyText(url)">
                    <AppIcon name="copy" class="h-4 w-4" />
                  </button>
                </div>
              </div>
            </div>
            <div v-else class="min-w-0 flex-1 pt-1 text-xs text-base-content/60">{{ t("config.networkAccess.waiting") }}</div>
          </div>
          <div class="flex min-w-0 items-start gap-3">
            <div class="w-16 shrink-0 pt-1 text-xs text-base-content/60">{{ t("config.networkAccess.remoteGroup") }}</div>
            <div v-if="remoteUrls.length > 0" class="grid min-w-0 flex-1 gap-1">
              <div v-for="url in remoteUrls" :key="url" class="flex min-w-0 items-center justify-between gap-2">
                <div class="min-w-0 break-all font-mono text-xs text-base-content/70">{{ url }}</div>
                <button class="btn btn-sm btn-ghost shrink-0" :title="t('common.copy')" @click="copyText(url)">
                  <AppIcon name="copy" class="h-4 w-4" />
                </button>
              </div>
            </div>
            <div v-else class="min-w-0 flex-1 pt-1 text-xs text-base-content/60">{{ t("config.networkAccess.noRemoteLink") }}</div>
          </div>
        </div>
      </div>
    </template>

    <template #row-network-open-mcp>
      <div class="grid min-w-0 gap-2">
        <div class="flex min-w-0 items-center justify-between gap-4">
          <div class="min-w-0">
            <div class="text-sm">{{ t("config.networkAccess.openMcpTitle") }}</div>
            <div class="mt-1 text-xs text-base-content/60">{{ t("config.networkAccess.openMcpHint") }}</div>
          </div>
          <input
            type="checkbox"
            class="toggle toggle-sm toggle-primary shrink-0"
            :checked="!!openMcpStatus?.enabled"
            :disabled="openMcpBusy"
            @change="onOpenMcpToggle"
          />
        </div>
        <div v-if="openMcpConfigJson" class="relative">
          <pre class="overflow-x-auto whitespace-pre rounded-box border border-base-300 bg-base-200/50 p-3 pr-11 font-mono text-xs leading-relaxed text-base-content/80 select-text">{{ openMcpConfigJson }}</pre>
          <button
            class="btn btn-sm btn-ghost absolute right-1 top-1"
            :title="t('common.copy')"
            @click="copyText(openMcpConfigJson)"
          >
            <AppIcon name="copy" class="h-4 w-4" />
          </button>
        </div>
        <div v-else class="text-xs text-base-content/60">{{ openMcpStatusText }}</div>
      </div>
    </template>
  </ConfigTemplate>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import ConfigRowField from "../../components/ConfigRowField.vue";
import ConfigTemplate from "../../components/ConfigTemplate.vue";
import type { ConfigTemplateGroup } from "../../components/config-template";
import { invokeTauri, openTransportExternalUrl, writeTransportClipboardText } from "../../../../services/tauri-api";
import type { AppConfig } from "../../../../types/app";

type WebAccessInfo = {
  running: boolean;
  enabled: boolean;
  configuredPort: number;
  port: number;
  listenAddr?: string;
  statusText?: string;
  lastError?: string;
  localUrls: string[];
  remoteUrls: string[];
  remotePassword: string;
};

type OpenMcpStatus = {
  enabled: boolean;
  url: string;
  statusKind: string;
  statusText: string;
};

const props = defineProps<{
  config: AppConfig;
  savingConfig: boolean;
  saveConfigAction: () => Promise<boolean> | boolean;
  lastSavedConfigJson: string;
}>();

const { t } = useI18n();
const templateValues = {};
const templateGroups = computed<ConfigTemplateGroup[]>(() => [
  {
    key: "network-access",
    title: t("config.networkAccess.title"),
    rows: [
      { key: "network-enabled", items: [] },
      { key: "network-credentials", items: [] },
      { key: "network-addresses", items: [] },
      { key: "network-open-mcp", items: [] },
    ],
  },
]);
const webInfo = ref<WebAccessInfo | null>(null);
const openMcpStatus = ref<OpenMcpStatus | null>(null);
const openMcpBusy = ref(false);
const statusText = ref("");
const statusError = ref(false);
const portInput = ref("");
const passwordInput = ref("");
const networkAccessEnabled = computed(() => props.config.webAccessEnabled !== false);

const savedPort = computed(() => {
  try {
    const parsed = JSON.parse(String(props.lastSavedConfigJson || "{}")) as Partial<AppConfig>;
    return normalizePort(parsed.webAccessPort);
  } catch {
    return 8429;
  }
});
const savedPassword = computed(() => {
  try {
    const parsed = JSON.parse(String(props.lastSavedConfigJson || "{}")) as Partial<AppConfig>;
    return String(parsed.webAccessPassword || "").trim();
  } catch {
    return "";
  }
});
const savedEnabled = computed(() => {
  try {
    const parsed = JSON.parse(String(props.lastSavedConfigJson || "{}")) as Partial<AppConfig>;
    return parsed.webAccessEnabled !== false;
  } catch {
    return true;
  }
});
const enabledDirty = computed(() => networkAccessEnabled.value !== savedEnabled.value);
const portDirty = computed(() => normalizePort(portInput.value) !== savedPort.value);
const passwordDirty = computed(() => passwordInput.value.trim() !== savedPassword.value);
const settingsDirty = computed(() => enabledDirty.value || portDirty.value || passwordDirty.value);
const localUrls = computed(() => webInfo.value?.localUrls || []);
const remoteUrls = computed(() => webInfo.value?.remoteUrls || []);
const allAddresses = computed(() => [...localUrls.value, ...remoteUrls.value]);

const backendStatus = computed(() => {
  const info = webInfo.value;
  if (!info) return { text: t("config.networkAccess.waiting"), error: false };
  if (info.enabled === false) return { text: t("config.networkAccess.disabled"), error: false };
  const errorText = String(info.lastError || "").trim();
  if (info.statusText === "bind_failed" || errorText) {
    return {
      text: errorText || t("config.networkAccess.statusBindFailed", { port: info.configuredPort }),
      error: true,
    };
  }
  if (info.running) {
    return { text: t("config.networkAccess.statusListening", { port: info.port }), error: false };
  }
  if (info.statusText === "binding") {
    return { text: t("config.networkAccess.statusBinding", { port: info.configuredPort }), error: false };
  }
  if (info.statusText === "stopped") return { text: t("config.networkAccess.statusStopped"), error: false };
  if (info.statusText === "error") return { text: t("config.networkAccess.statusError"), error: false };
  return { text: t("config.networkAccess.statusUnavailable"), error: false };
});
const statusLineText = computed(() => statusText.value || backendStatus.value.text);
const statusLineTone = computed(() => {
  if (statusText.value) return statusError.value ? "text-error" : "text-success";
  return backendStatus.value.error ? "text-error" : "text-base-content/60";
});

const openMcpUrl = computed(() => String(openMcpStatus.value?.url || "").trim());
const openMcpStatusText = computed(() => String(openMcpStatus.value?.statusText || "").trim() || t("config.networkAccess.waiting"));
const openMcpConfigJson = computed(() => {
  if (!openMcpStatus.value?.enabled) return "";
  const url = openMcpUrl.value;
  if (!url) return "";
  return JSON.stringify({
    mcpServers: {
      pai: {
        type: "streamable-http",
        url,
      },
    },
  }, null, 2);
});

function normalizePort(value: unknown): number {
  const parsed = Math.round(Number(value));
  if (Number.isFinite(parsed) && parsed >= 1024 && parsed <= 65535) {
    return parsed;
  }
  return 8429;
}

function updateEnabled(event: Event) {
  props.config.webAccessEnabled = (event.target as HTMLInputElement).checked;
}

function updatePassword(event: Event) {
  const value = (event.target as HTMLInputElement).value.trim();
  passwordInput.value = value;
  props.config.webAccessPassword = value;
}

function updatePort(event: Event) {
  const value = (event.target as HTMLInputElement).value;
  portInput.value = value;
  props.config.webAccessPort = normalizePort(value);
}

function regeneratePassword() {
  const chars = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  let raw = "";
  for (let index = 0; index < 8; index += 1) {
    raw += chars[Math.floor(Math.random() * chars.length)] || "A";
  }
  passwordInput.value = `${raw.slice(0, 4)}-${raw.slice(4)}`;
  props.config.webAccessPassword = passwordInput.value;
}

function schedulePostSaveRefresh() {
  window.setTimeout(() => {
    void refreshInfoInternal(true);
    void loadOpenMcpStatus();
  }, 500);
}

async function refreshInfoInternal(forceRefresh = false) {
  statusText.value = "";
  statusError.value = false;
  try {
    webInfo.value = await invokeTauri<WebAccessInfo>("get_web_access_info", {
      input: { forceRefresh },
    });
    if (!passwordInput.value.trim() && webInfo.value?.remotePassword) {
      passwordInput.value = webInfo.value.remotePassword;
      props.config.webAccessPassword = webInfo.value.remotePassword;
    }
  } catch (error) {
    statusError.value = true;
    statusText.value = String(error || t("config.networkAccess.refreshFailed"));
  }
}

async function saveSettings() {
  if (!settingsDirty.value) return;
  props.config.webAccessPort = normalizePort(portInput.value);
  portInput.value = String(props.config.webAccessPort);
  props.config.webAccessPassword = passwordInput.value.trim();
  try {
    const saved = await Promise.resolve(props.saveConfigAction());
    if (saved === false) {
      statusError.value = true;
      statusText.value = t("config.networkAccess.saveFailed");
      return;
    }
    statusError.value = false;
    statusText.value = "";
    schedulePostSaveRefresh();
  } catch (error) {
    statusError.value = true;
    statusText.value = String(error || t("config.networkAccess.saveFailed"));
  }
}

async function openUrl(url: string) {
  const target = String(url || "").trim();
  if (!target) return;
  try {
    await openTransportExternalUrl(target);
  } catch (error) {
    statusError.value = true;
    statusText.value = String(error || t("config.networkAccess.openFailed"));
  }
}

async function copyText(text: string) {
  const value = text.trim();
  if (!value) return;
  try {
    await writeTransportClipboardText(value);
    statusError.value = false;
    statusText.value = t("config.networkAccess.copied");
  } catch (error) {
    statusError.value = true;
    statusText.value = String(error || t("config.networkAccess.copyFailed"));
  }
}

async function loadOpenMcpStatus() {
  openMcpBusy.value = true;
  try {
    openMcpStatus.value = await invokeTauri<OpenMcpStatus>("open_mcp_get_status");
  } catch (error) {
    statusError.value = true;
    statusText.value = String(error || t("config.networkAccess.openMcpFailed"));
  } finally {
    openMcpBusy.value = false;
  }
}

async function onOpenMcpToggle(event: Event) {
  const target = event.target as HTMLInputElement;
  const enabled = target.checked;
  openMcpBusy.value = true;
  try {
    openMcpStatus.value = await invokeTauri<OpenMcpStatus>("open_mcp_set_enabled", { enabled });
    statusError.value = false;
    statusText.value = "";
  } catch (error) {
    target.checked = !!openMcpStatus.value?.enabled;
    statusError.value = true;
    statusText.value = String(error || t("config.networkAccess.openMcpFailed"));
  } finally {
    openMcpBusy.value = false;
  }
}

onMounted(() => {
  portInput.value = String(normalizePort(props.config.webAccessPort));
  passwordInput.value = String(props.config.webAccessPassword || "").trim();
  void refreshInfoInternal(false);
  void loadOpenMcpStatus();
});
</script>
