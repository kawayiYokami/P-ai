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

      <!-- 模型供应商与模型配置（与首次启动向导共用同一份表单） -->
      <QuickModelSetupFields
        :draft="draft"
        :refreshing-models="refreshingCustomModels"
        :model-connection-testing="modelConnectionTesting"
        :model-connection-result="modelConnectionResult"
        @refresh-models="refreshCustomModels"
        @test-model="testModelConnection"
      />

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
import { onMounted, watch } from "vue";
import { useI18n } from "vue-i18n";
import SettingsStickyLayout from "../../components/SettingsStickyLayout.vue";
import ConfigCard from "../../components/ConfigCard.vue";
import QuickModelSetupFields from "../../quick-setup/QuickModelSetupFields.vue";
import { openTransportWindow, hideCurrentTransportWindow } from "../../../../services/tauri-api";
import {
  clearSimpleSetupDraft,
  saveSimpleSetupDraft,
  useSimpleSetup,
} from "../../quick-setup/use-simple-setup";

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
