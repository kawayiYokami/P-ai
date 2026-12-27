<template>
  <div class="grid gap-7">
    <ConfigTemplate :model-value="templateValues" :groups="hotkeyTemplateGroups">
      <template #row-hotkey>
        <div class="flex min-w-0 items-center justify-between gap-4">
          <div class="min-w-0">
            <div class="text-sm font-medium">{{ t("config.hotkey.label") }}</div>
            <p class="mt-1 text-xs text-base-content/60">{{ hotkeyCaptureHint }}</p>
          </div>
          <div class="flex min-w-0 shrink-0 items-center gap-2">
            <input :value="config.hotkey" class="input input-bordered input-sm w-40 max-w-full" placeholder="Alt+·" readonly />
            <button
              class="btn btn-md bg-base-200"
              :class="{ 'btn-primary': hotkeyCapturing }"
              @click="toggleHotkeyCapture"
            >
              {{ hotkeyCapturing ? t("config.hotkey.recording") : t("config.hotkey.recordButton") }}
            </button>
          </div>
        </div>
      </template>

      <template #row-record-hotkey>
        <div class="flex min-w-0 items-center justify-between gap-4">
          <div class="text-sm font-medium">{{ t("config.hotkey.recordKey") }}</div>
          <div class="flex min-w-0 shrink-0 items-center gap-2">
            <input :value="config.recordHotkey" class="input input-bordered input-sm w-40 max-w-full" readonly />
            <button
              class="btn btn-md bg-base-200"
              :class="{ 'btn-primary': recordHotkeyCapturing }"
              @click="toggleRecordHotkeyCapture"
            >
              {{ recordHotkeyCapturing ? t("config.hotkey.recording") : t("config.hotkey.recordButton") }}
            </button>
          </div>
        </div>
      </template>
    </ConfigTemplate>

    <KeyboardShortcutSettings :summon-hotkey="config.hotkey" :record-hotkey="config.recordHotkey" />
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { useI18n } from "vue-i18n";
import KeyboardShortcutSettings from "../../../../features/shortcuts/KeyboardShortcutSettings.vue";
import ConfigTemplate from "../../components/ConfigTemplate.vue";
import type { ConfigTemplateGroup } from "../../components/config-template";
import type { AppConfig } from "../../../../types/app";

defineProps<{
  config: AppConfig;
}>();

const emit = defineEmits<{
  (e: "captureHotkey", value: string): void;
  (e: "update:recordHotkey", value: string): void;
}>();

const { t } = useI18n();
const templateValues = {};
const hotkeyTemplateGroups = computed<ConfigTemplateGroup[]>(() => [
  {
    key: "global-hotkey",
    title: t("config.hotkey.globalTitle"),
    rows: [
      { key: "hotkey", items: [] },
      { key: "record-hotkey", items: [] },
    ],
  },
]);

const hotkeyCapturing = ref(false);
const hotkeyCaptureHint = ref(t("config.hotkey.captureDefaultHint"));
let hotkeyCaptureHandler: ((event: KeyboardEvent) => void) | null = null;
const recordHotkeyCapturing = ref(false);
let recordHotkeyCaptureHandler: ((event: KeyboardEvent) => void) | null = null;

function isModifierKey(code: string): boolean {
  return code === "AltLeft"
    || code === "AltRight"
    || code === "ControlLeft"
    || code === "ControlRight"
    || code === "ShiftLeft"
    || code === "ShiftRight"
    || code === "MetaLeft"
    || code === "MetaRight";
}

function mainKeyFromEvent(event: KeyboardEvent): string {
  const code = event.code || "";
  if (code === "Backquote") return "·";
  if (code.startsWith("Key") && code.length === 4) return code.slice(3).toUpperCase();
  if (code.startsWith("Digit") && code.length === 6) return code.slice(5);
  if (/^F\d{1,2}$/.test(code)) return code;
  if (code === "Minus") return "-";
  if (code === "Equal") return "=";
  if (code === "BracketLeft") return "[";
  if (code === "BracketRight") return "]";
  if (code === "Backslash") return "\\";
  if (code === "Semicolon") return ";";
  if (code === "Quote") return "'";
  if (code === "Comma") return ",";
  if (code === "Period") return ".";
  if (code === "Slash") return "/";
  if (code === "Space") return "Space";
  const key = event.key || "";
  if (key.length === 1) return key.toUpperCase();
  return key;
}

function stopHotkeyCapture() {
  hotkeyCapturing.value = false;
  if (hotkeyCaptureHandler) {
    window.removeEventListener("keydown", hotkeyCaptureHandler, true);
    hotkeyCaptureHandler = null;
  }
}

function stopRecordHotkeyCapture() {
  recordHotkeyCapturing.value = false;
  if (recordHotkeyCaptureHandler) {
    window.removeEventListener("keydown", recordHotkeyCaptureHandler, true);
    recordHotkeyCaptureHandler = null;
  }
}

function startHotkeyCapture() {
  if (hotkeyCapturing.value) return;
  hotkeyCapturing.value = true;
  hotkeyCaptureHint.value = t("config.hotkey.captureListeningHint");
  hotkeyCaptureHandler = (event: KeyboardEvent) => {
    event.preventDefault();
    event.stopPropagation();

    if (event.key === "Escape") {
      hotkeyCaptureHint.value = t("config.hotkey.captureCancelledHint");
      stopHotkeyCapture();
      return;
    }
    if (event.metaKey) {
      hotkeyCaptureHint.value = t("config.hotkey.captureMetaNotSupportedHint");
      return;
    }

    const modifiers: string[] = [];
    if (event.ctrlKey) modifiers.push("Ctrl");
    if (event.altKey) modifiers.push("Alt");
    if (event.shiftKey) modifiers.push("Shift");

    if (isModifierKey(event.code)) {
      hotkeyCaptureHint.value = t("config.hotkey.captureNeedMainKeyHint");
      return;
    }
    if (modifiers.length === 0) {
      hotkeyCaptureHint.value = t("config.hotkey.captureNeedModifierHint");
      return;
    }

    const main = mainKeyFromEvent(event).trim();
    if (!main) {
      hotkeyCaptureHint.value = t("config.hotkey.captureUnrecognizedHint");
      return;
    }
    const combo = `${modifiers.join("+")}+${main}`;
    emit("captureHotkey", combo);
    hotkeyCaptureHint.value = t("config.hotkey.captureCapturedHint", { combo });
    stopHotkeyCapture();
  };
  window.addEventListener("keydown", hotkeyCaptureHandler, true);
}

function startRecordHotkeyCapture() {
  if (recordHotkeyCapturing.value) return;
  recordHotkeyCapturing.value = true;
  recordHotkeyCaptureHandler = (event: KeyboardEvent) => {
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      emit("update:recordHotkey", "");
      stopRecordHotkeyCapture();
      return;
    }
    if (event.metaKey) return;

    const modifiers: string[] = [];
    if (event.ctrlKey) modifiers.push("Ctrl");
    if (event.altKey) modifiers.push("Alt");
    if (event.shiftKey) modifiers.push("Shift");

    if (isModifierKey(event.code)) {
      const modifierOnly = modifiers[0];
      if (modifiers.length === 1 && modifierOnly) {
        emit("update:recordHotkey", modifierOnly);
        stopRecordHotkeyCapture();
      }
      return;
    }

    const main = mainKeyFromEvent(event).trim();
    if (!main) return;
    emit("update:recordHotkey", modifiers.length > 0 ? `${modifiers.join("+")}+${main}` : main);
    stopRecordHotkeyCapture();
  };
  window.addEventListener("keydown", recordHotkeyCaptureHandler, true);
}

function toggleHotkeyCapture() {
  if (hotkeyCapturing.value) {
    hotkeyCaptureHint.value = t("config.hotkey.captureCancelledHint");
    stopHotkeyCapture();
    return;
  }
  startHotkeyCapture();
}

function toggleRecordHotkeyCapture() {
  if (recordHotkeyCapturing.value) {
    stopRecordHotkeyCapture();
    return;
  }
  startRecordHotkeyCapture();
}

onBeforeUnmount(() => {
  stopHotkeyCapture();
  stopRecordHotkeyCapture();
});
</script>
