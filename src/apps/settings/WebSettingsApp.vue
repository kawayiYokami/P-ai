<template>
  <ConfigWindowApp v-if="ready" />
  <div v-else class="flex min-h-screen items-center justify-center bg-base-200 px-4 text-base-content">
    <div class="w-full max-w-sm rounded-box border border-base-300 bg-base-100 p-5 shadow-xl">
      <div class="text-base font-semibold">{{ t("config.webShell.title") }}</div>
      <div class="mt-2 text-sm text-base-content/70">{{ statusText }}</div>
      <button class="btn btn-md btn-primary mt-4 w-full" type="button" :disabled="connecting" @click="initialize">
        <span v-if="connecting" class="loading loading-spinner loading-xs"></span>
        {{ t("config.webShell.retry") }}
      </button>
      <div v-if="errorText" class="mt-3 text-xs text-error">{{ errorText }}</div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import ConfigWindowApp from "../../ConfigWindowApp.vue";
import { ensureTransportReady, getTransportConnectionState } from "../../services/tauri-api";

const { t } = useI18n();
const ready = ref(false);
const connecting = ref(false);
const errorText = ref("");
const statusText = ref(t("config.webShell.connecting"));

function applyTransportState() {
  const state = getTransportConnectionState();
  if (state.errorText) {
    statusText.value = state.errorText;
  } else if (state.connected) {
    statusText.value = t("config.webShell.connected");
  } else {
    statusText.value = t("config.webShell.notRunning");
  }
}

async function initialize() {
  if (ready.value) return;
  connecting.value = true;
  errorText.value = "";
  statusText.value = t("config.webShell.connecting");
  try {
    const state = await ensureTransportReady();
    applyTransportState();
    ready.value = state.ready;
  } catch (error) {
    applyTransportState();
    errorText.value = String(error || t("config.webShell.failed"));
  } finally {
    connecting.value = false;
  }
}

onMounted(() => {
  void initialize();
});
</script>
