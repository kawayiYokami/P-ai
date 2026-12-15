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
              class="btn btn-primary btn-md shrink-0"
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

    <div v-else class="grid gap-3 pb-6">
      <!-- 界面语言 -->
      <ConfigCard :title="t('simpleSetup.appearance')">
        <div class="grid gap-1.5 py-3">
          <span class="text-xs font-medium opacity-70">{{ t("appearance.language") }}</span>
          <div class="grid grid-cols-3 gap-2">
            <button
              v-for="option in languageOptions"
              :key="option.value"
              class="btn btn-md"
              :class="draft.uiLanguage === option.value ? 'btn-primary' : 'bg-base-200'"
              type="button"
              @click="setUiLanguage(option.value)"
            >
              {{ option.label }}
            </button>
          </div>
        </div>
      </ConfigCard>

      <!-- 模型供应商：固定自定义供应商，用户自己填写协议与 base_url -->
      <ConfigCard :title="t('simpleSetup.provider')">
        <template #actions>
          <span class="text-xs text-base-content/50">{{ t("simpleSetup.firstProviderHint") }}</span>
        </template>

        <div class="grid gap-3 py-3">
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
            <input
              v-model.trim="draft.customBaseUrl"
              class="input input-bordered input-sm font-mono"
              placeholder="https://api.example.com/v1"
            />
          </label>

          <div class="grid gap-1.5">
            <span class="text-xs font-medium opacity-70">{{ t("quickSetup.fields.apiKey") }}</span>
            <div class="flex items-center gap-2">
              <input
                v-model.trim="draft.apiKey"
                :type="showApiKey ? 'text' : 'password'"
                class="input input-bordered input-sm min-w-0 flex-1 font-mono"
                placeholder="sk-..."
              />
              <button
                class="btn btn-md btn-square bg-base-200 shrink-0"
                type="button"
                :aria-label="showApiKey ? t('quickSetup.actions.hideKey') : t('quickSetup.actions.showKey')"
                @click="showApiKey = !showApiKey"
              >
                <AppIcon name="eye-off" v-if="showApiKey" class="size-4" />
                <AppIcon name="eye" v-else class="size-4" />
              </button>
            </div>
          </div>
        </div>
      </ConfigCard>

      <!-- 模型配置（极简二合一卡片） -->
      <ConfigCard :title="t('simpleSetup.models')">
        <template #actions>
          <button
            class="btn btn-md bg-base-200"
            type="button"
            :class="{ loading: refreshingCustomModels }"
            :disabled="refreshingCustomModels"
            @click="refreshCustomModels"
          >
            <AppIcon name="refresh-cw" class="size-4" />
            {{ t("config.api.refreshModels") }}
          </button>
        </template>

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
            :collapsible="false"
            :editable-title="false"
            :show-connection-test="true"
            :connection-testing="modelConnectionTesting[card.id]"
            :connection-result="modelConnectionResult[card.id]"
            embedded
            @test="testModelConnection(card.id)"
          />
        </div>
      </ConfigCard>

      <!-- 快捷键配置 -->
      <ConfigCard :title="t('simpleSetup.hotkeys')">
        <div class="grid gap-3 py-3">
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
                  class="btn btn-md"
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
                  class="btn btn-md"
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
      </ConfigCard>

    </div>
  </SettingsStickyLayout>
</template>

<script setup lang="ts">
import { computed, onMounted, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import SettingsStickyLayout from "../../components/SettingsStickyLayout.vue";
import ConfigCard from "../../components/ConfigCard.vue";
import ApiModelCard from "../../components/ApiModelCard.vue";
import { openTransportWindow, hideCurrentTransportWindow } from "../../../../services/tauri-api";
import {
  clearSimpleSetupDraft,
  saveSimpleSetupDraft,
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
  hotkeyCaptureTarget,
  hotkeyCaptureHint,
  refreshingCustomModels,
  modelConnectionTesting,
  modelConnectionResult,
  draft,
  languageOptions,
  loadSnapshot,
  testModelConnection,
  resetHotkeyDefault,
  refreshCustomModels,
  setUiLanguage,
  startHotkeyCapture,
  saveAll,
} = useSimpleSetup();

const modelCards = computed(() => [
  { id: "quick" as SimpleModelCard, label: t("simpleSetup.modelQuick"), hint: t("simpleSetup.modelQuickHint") },
  { id: "expert" as SimpleModelCard, label: t("simpleSetup.modelExpert"), hint: t("simpleSetup.modelExpertHint") },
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
