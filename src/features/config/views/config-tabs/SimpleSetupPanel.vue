<template>
  <SettingsStickyLayout>
    <template #header>
      <div class="grid w-full gap-2">
        <div class="flex items-center justify-between gap-3">
          <div class="w-44 shrink-0"></div>
          <div class="min-w-0 flex-1 text-center">
            <h2 class="text-sm font-semibold text-base-content truncate">{{ t("simpleSetup.welcomeTitle") }}</h2>
          </div>
          <div class="w-44 shrink-0 flex justify-end">
            <button
              class="btn btn-primary btn-sm shrink-0"
              type="button"
              :disabled="saving || loading"
              @click="handleSave"
            >
              <span v-if="saving" class="loading loading-spinner loading-xs"></span>
              {{ t("simpleSetup.saveAndStart") }}
            </button>
          </div>
        </div>
      </div>
    </template>

    <div v-if="loading" class="flex min-h-48 items-center justify-center">
      <span class="loading loading-spinner loading-md"></span>
    </div>

    <div v-else class="grid gap-4 pb-6">
      <!-- 界面语言 -->
      <section class="card bg-base-100 border border-base-300">
        <div class="card-body gap-3 p-4">
          <h3 class="text-sm font-semibold">{{ t("simpleSetup.appearance") }}</h3>
          <div class="grid gap-1.5">
            <span class="text-xs font-medium opacity-70">{{ t("appearance.language") }}</span>
            <div class="grid grid-cols-3 gap-2">
              <button
                v-for="option in languageOptions"
                :key="option.value"
                class="btn btn-sm"
                :class="draft.uiLanguage === option.value ? 'btn-primary' : 'bg-base-200'"
                type="button"
                @click="setUiLanguage(option.value)"
              >
                {{ option.label }}
              </button>
            </div>
          </div>
        </div>
      </section>

      <!-- 模型供应商 -->
      <section class="card bg-base-100 border border-base-300">
        <div class="card-body gap-3 p-4">
          <div class="flex items-center justify-between gap-2">
            <h3 class="text-sm font-semibold">{{ t("simpleSetup.provider") }}</h3>
            <span class="text-xs text-base-content/50">{{ t("simpleSetup.firstProviderHint") }}</span>
          </div>
          <!-- 供应商网格：2 列对称布局 -->
          <div class="grid grid-cols-2 gap-2">
            <button
              v-for="option in providerOptions"
              :key="option.id"
              class="btn btn-sm"
              :class="draft.providerId === option.id ? 'btn-primary' : 'bg-base-200'"
              type="button"
              @click="selectProvider(option.id)"
            >
              {{ option.label }}
            </button>
          </div>

          <!-- 自定义协议与 Base URL -->
          <template v-if="draft.providerId === 'custom'">
            <label class="grid gap-1.5">
              <span class="text-xs font-medium opacity-70">{{ t("simpleSetup.apiProtocol") }}</span>
              <select v-model="draft.customRequestFormat" class="select select-bordered select-sm font-mono">
                <option v-for="option in simpleSetupProtocolOptions" :key="option.value" :value="option.value">
                  {{ option.label }}
                </option>
              </select>
            </label>
            <label class="grid gap-1.5">
              <span class="text-xs font-medium opacity-70">base_url</span>
              <input v-model.trim="draft.customBaseUrl" class="input input-bordered input-sm font-mono" />
            </label>
          </template>

          <div class="divider divider-sm my-0"></div>

          <!-- API Key 与连通性测试 -->
          <div class="grid gap-1.5">
            <div class="flex items-center justify-between">
              <span class="text-xs font-medium opacity-70">{{ t("quickSetup.fields.apiKey") }}</span>
              <button
                v-if="providerApiKeyUrl"
                class="text-xs text-primary hover:underline"
                type="button"
                @click="openProviderKeyUrl"
              >
                {{ t("quickSetup.actions.getKey") }} ↗
              </button>
            </div>
            <div class="flex items-center gap-2">
              <input
                v-model.trim="draft.apiKey"
                :type="showApiKey ? 'text' : 'password'"
                class="input input-bordered input-sm min-w-0 flex-1 font-mono"
                placeholder="sk-..."
              />
              <button
                class="btn btn-sm btn-square bg-base-200 shrink-0"
                type="button"
                :aria-label="showApiKey ? t('quickSetup.actions.hideKey') : t('quickSetup.actions.showKey')"
                @click="showApiKey = !showApiKey"
              >
                <AppIcon name="eye-off" v-if="showApiKey" class="h-3.5 w-3.5" />
                <AppIcon name="eye" v-else class="h-3.5 w-3.5" />
              </button>
              <button
                class="btn btn-sm bg-base-200 shrink-0"
                type="button"
                :disabled="testingConnection || !draft.apiKey.trim()"
                @click="testConnection"
              >
                <span v-if="testingConnection" class="loading loading-spinner loading-xs"></span>
                <AppIcon name="check-circle" v-else class="h-3.5 w-3.5" />
                {{ testingConnection ? t("simpleSetup.testingConnection") : t("simpleSetup.testConnection") }}
              </button>
            </div>

            <!-- 连通性测试反馈 -->
            <div v-if="connectionTestResult" class="mt-1">
              <div
                class="text-xs flex items-center gap-1.5 rounded px-2.5 py-1.5"
                :class="connectionTestResult.ok ? 'bg-success/15 text-success' : 'bg-error/15 text-error'"
              >
                <AppIcon name="check-circle" v-if="connectionTestResult.ok" class="h-3.5 w-3.5 shrink-0" />
                <AppIcon name="alert-circle" v-else class="h-3.5 w-3.5 shrink-0" />
                <span class="min-w-0 break-all">{{ connectionTestResult.message }}</span>
              </div>
            </div>
          </div>
        </div>
      </section>

      <!-- 模型配置（极简三合一卡片） -->
      <section class="card bg-base-100 border border-base-300">
        <fieldset class="fieldset gap-3 p-4">
          <legend class="fieldset-legend w-full text-sm">
            <span>{{ t("simpleSetup.models") }}</span>
            <button
              v-if="draft.providerId === 'custom'"
              class="btn btn-sm bg-base-200"
              type="button"
              :class="{ loading: refreshingCustomModels }"
              :disabled="refreshingCustomModels"
              @click="refreshCustomModels"
            >
              <AppIcon name="refresh-cw" class="h-3.5 w-3.5" />
              {{ t("config.api.refreshModels") }}
            </button>
          </legend>

          <div class="divide-y divide-base-200/60">
            <ApiModelCard
              v-for="card in modelCards"
              :key="card.id"
              :card="draft.models[card.id]"
              :title="card.label"
              :hint="card.hint"
              :model-options="draft.customModelOptions"
              :show-delete="false"
              :show-capability-toggles="false"
              :show-context-window="false"
              :show-reasoning="false"
              :show-temperature="false"
              :show-max-output-tokens="false"
              embedded
            />
          </div>
        </fieldset>
      </section>

      <!-- 快捷键配置 -->
      <section class="card bg-base-100 border border-base-300">
        <div class="card-body gap-3 p-4">
          <h3 class="text-sm font-semibold">{{ t("simpleSetup.hotkeys") }}</h3>
          <div class="grid gap-3">
            <label class="grid gap-1.5">
              <div class="flex items-center justify-between">
                <span class="text-xs font-medium opacity-70">{{ t("quickSetup.fields.summonHotkey") }}</span>
                <button
                  v-if="draft.hotkey !== 'Alt+·'"
                  class="text-caption text-base-content/60 hover:text-primary transition-colors"
                  type="button"
                  @click="resetHotkeyDefault('summon')"
                >
                  {{ t("simpleSetup.resetDefault") }}
                </button>
              </div>
              <div class="grid grid-cols-[minmax(0,1fr)_auto] gap-2">
                <input :value="draft.hotkey" class="input input-bordered input-sm font-mono" readonly />
                <button
                  class="btn btn-sm"
                  :class="hotkeyCaptureTarget === 'summon' ? 'btn-primary animate-pulse' : 'bg-base-200'"
                  type="button"
                  @click="startHotkeyCapture('summon')"
                >
                  {{ hotkeyCaptureTarget === 'summon' ? t("quickSetup.hotkeyHints.recording") : t("quickSetup.actions.record") }}
                </button>
              </div>
            </label>
            <label class="grid gap-1.5">
              <div class="flex items-center justify-between">
                <span class="text-xs font-medium opacity-70">{{ t("quickSetup.fields.recordHotkey") }}</span>
                <button
                  v-if="draft.recordHotkey !== 'CapsLock'"
                  class="text-caption text-base-content/60 hover:text-primary transition-colors"
                  type="button"
                  @click="resetHotkeyDefault('record')"
                >
                  {{ t("simpleSetup.resetDefault") }}
                </button>
              </div>
              <div class="grid grid-cols-[minmax(0,1fr)_auto] gap-2">
                <input :value="draft.recordHotkey" class="input input-bordered input-sm font-mono" readonly />
                <button
                  class="btn btn-sm"
                  :class="hotkeyCaptureTarget === 'record' ? 'btn-primary animate-pulse' : 'bg-base-200'"
                  type="button"
                  @click="startHotkeyCapture('record')"
                >
                  {{ hotkeyCaptureTarget === 'record' ? t("quickSetup.hotkeyHints.recording") : t("quickSetup.actions.record") }}
                </button>
              </div>
            </label>
            <div v-if="hotkeyCaptureTarget" class="text-xs text-primary font-medium">
              {{ hotkeyCaptureHint }}
            </div>
          </div>
        </div>
      </section>

      <!-- 语音与记忆加速（可选推荐） -->
      <section class="card bg-base-100 border border-base-300">
        <div class="card-body gap-3 p-4">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <AppIcon name="sparkles" class="h-4 w-4 shrink-0 opacity-70" />
              <h3 class="text-sm font-semibold">{{ t("simpleSetup.accelerationTitle") }}</h3>
            </div>
            <button
              class="text-xs text-primary hover:underline"
              type="button"
              @click="openSiliconFlowKeyUrl"
            >
              {{ t("quickSetup.actions.getKey") }} ↗
            </button>
          </div>
          <div class="text-xs opacity-60 leading-relaxed">
            {{ t("simpleSetup.accelerationDesc") }}
          </div>
          <div class="grid gap-1.5 mt-1">
            <div class="flex items-center gap-2">
              <input
                v-model.trim="draft.siliconFlowKey"
                :type="showSiliconFlowKey ? 'text' : 'password'"
                class="input input-bordered input-sm min-w-0 flex-1 font-mono"
                placeholder="sk-..."
              />
              <button
                class="btn btn-sm btn-square bg-base-200 shrink-0"
                type="button"
                :aria-label="showSiliconFlowKey ? t('quickSetup.actions.hideKey') : t('quickSetup.actions.showKey')"
                @click="showSiliconFlowKey = !showSiliconFlowKey"
              >
                <AppIcon name="eye-off" v-if="showSiliconFlowKey" class="h-3.5 w-3.5" />
                <AppIcon name="eye" v-else class="h-3.5 w-3.5" />
              </button>
            </div>
          </div>
        </div>
      </section>
    </div>
  </SettingsStickyLayout>
</template>

<script setup lang="ts">
import { computed, onMounted, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import SettingsStickyLayout from "../../components/SettingsStickyLayout.vue";
import ApiModelCard from "../../components/ApiModelCard.vue";
import { openTransportWindow, hideCurrentTransportWindow } from "../../../../services/tauri-api";
import {
  clearSimpleSetupDraft,
  saveSimpleSetupDraft,
  simpleProviderOptions,
  simpleSetupProtocolOptions,
  useSimpleSetup,
} from "../../quick-setup/use-simple-setup";
import type { SimpleModelCard } from "../../quick-setup/use-simple-setup";

const props = defineProps<{
  /** 状态反馈统一交给配置窗口的全局 toast（ConfigStatusToast），页面里不再堆状态行 */
  setStatusAction?: (text: string, tone?: "default" | "success" | "error", sticky?: boolean) => void;
}>();

const emit = defineEmits<{
  (e: "switch-to-advanced"): void;
}>();

const { t } = useI18n();

const {
  loading,
  saving,
  errorText,
  statusText,
  showApiKey,
  showSiliconFlowKey,
  hotkeyCaptureTarget,
  hotkeyCaptureHint,
  refreshingCustomModels,
  testingConnection,
  connectionTestResult,
  draft,
  languageOptions,
  providerApiKeyUrl,
  loadSnapshot,
  selectProvider,
  testConnection,
  resetHotkeyDefault,
  refreshCustomModels,
  openProviderKeyUrl,
  openSiliconFlowKeyUrl,
  setUiLanguage,
  startHotkeyCapture,
  saveAll,
} = useSimpleSetup();

const providerOptions = simpleProviderOptions.filter((option) => option.id !== "opencode");

const modelCards = computed(() => [
  { id: "quick" as SimpleModelCard, label: t("simpleSetup.modelQuick"), hint: t("simpleSetup.modelQuickHint") },
  { id: "expert" as SimpleModelCard, label: t("simpleSetup.modelExpert"), hint: t("simpleSetup.modelExpertHint") },
  { id: "vision" as SimpleModelCard, label: t("simpleSetup.modelVision"), hint: t("simpleSetup.modelVisionHint") },
]);

// 页面里不再摆状态行：错误与成功都推给窗口级 toast，底部浮层不挤压 header 的单行高度
watch(errorText, (text) => {
  if (!text) return;
  props.setStatusAction?.(text, "error", true);
});
watch(statusText, (text) => {
  if (!text) return;
  props.setStatusAction?.(text, "success");
});

onMounted(async () => {
  await loadSnapshot();
});

async function handleSave() {
  saveSimpleSetupDraft({ ...draft });
  await saveAll();
  if (!errorText.value) {
    clearSimpleSetupDraft();
    emit("switch-to-advanced");
    await openTransportWindow("chat");
    await hideCurrentTransportWindow();
  }
}
</script>
