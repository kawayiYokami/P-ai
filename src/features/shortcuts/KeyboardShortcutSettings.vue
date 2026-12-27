<template>
  <div class="flex min-w-0 flex-col gap-7">
    <ConfigGroup :title="t('shortcuts.settings.appTitle')" flush>
      <template #actions>
        <div class="flex flex-wrap items-center justify-end gap-x-3 gap-y-1">
          <span class="text-xs text-base-content/60">{{ t("shortcuts.settings.hint") }}</span>
          <button
            type="button"
            class="btn btn-ghost btn-xs"
            :disabled="!hasCustomized"
            @click="resetAll"
          >
            {{ t("shortcuts.settings.resetAll") }}
          </button>
        </div>
      </template>

      <div
        v-if="captureError"
        class="border-b border-error/20 bg-error/10 px-3.5 py-2 text-xs text-error"
      >
        {{ captureError }}
      </div>
      <div class="divide-y divide-base-300/60">
        <div
          v-for="action in SHORTCUT_ACTIONS"
          :key="action.id"
          class="flex min-w-0 items-center justify-between gap-4 px-3.5 py-3"
        >
          <div class="min-w-0">
            <div class="text-sm font-medium">{{ t(action.labelKey) }}</div>
            <p class="mt-0.5 text-xs text-base-content/60">{{ t(action.descriptionKey) }}</p>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              class="btn btn-sm min-w-36 justify-center font-mono"
              :class="capturingActionId === action.id ? 'btn-primary' : 'bg-base-200'"
              @click="startCapture(action.id)"
            >
              {{ displayBinding(action) }}
            </button>
            <button
              v-if="isShortcutCustomized(action.id)"
              type="button"
              class="btn btn-ghost btn-xs"
              :title="t('shortcuts.settings.resetOne')"
              @click="resetOne(action.id)"
            >
              {{ t("shortcuts.settings.reset") }}
            </button>
          </div>
        </div>
      </div>
    </ConfigGroup>

    <ConfigGroup :title="t('shortcuts.settings.fixedTitle')" flush>
      <div class="divide-y divide-base-300/60">
        <div
          v-for="item in BUILTIN_SHORTCUTS"
          :key="item.id"
          class="flex min-w-0 items-center justify-between gap-4 px-3.5 py-3"
        >
          <div class="min-w-0">
            <div class="text-sm font-medium">{{ t(item.labelKey) }}</div>
            <p class="mt-0.5 text-xs text-base-content/60">{{ t(item.descriptionKey) }}</p>
          </div>
          <span class="shrink-0 rounded-lg border border-base-300 bg-base-200/60 px-2.5 py-1 font-mono text-xs">
            {{ item.binding }}
          </span>
        </div>
      </div>
    </ConfigGroup>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { useI18n } from "vue-i18n";
import ConfigGroup from "../config/components/ConfigGroup.vue";
import {
  BUILTIN_SHORTCUTS,
  SHORTCUT_ACTIONS,
  type ShortcutActionDefinition,
} from "./shortcut-definitions";
import {
  bindingFromKeyboardEvent,
  isAcceptableShortcutBinding,
} from "./shortcut-keyboard";
import {
  findShortcutConflict,
  getShortcutBinding,
  isShortcutCustomized,
  resetAllShortcutBindings,
  resetShortcutBinding,
  setShortcutBinding,
  setShortcutDispatchSuspended,
  type ShortcutReservedBinding,
} from "./shortcut-store";

const props = defineProps<{
  /** 全局快速唤出键（OS 级），与内置键一样属于保留组合，不允许被应用内动作占用。 */
  summonHotkey?: string;
  /** 全局录音键（OS 级）。 */
  recordHotkey?: string;
}>();

const { t } = useI18n();

const reservedBindings = computed<ShortcutReservedBinding[]>(() => {
  const list: ShortcutReservedBinding[] = [];
  if (String(props.summonHotkey || "").trim()) {
    list.push({
      binding: String(props.summonHotkey || "").trim(),
      label: t("config.hotkey.label"),
    });
  }
  if (String(props.recordHotkey || "").trim()) {
    list.push({
      binding: String(props.recordHotkey || "").trim(),
      label: t("config.hotkey.recordKey"),
    });
  }
  return list;
});

const hasCustomized = computed(() => SHORTCUT_ACTIONS.some((action) => isShortcutCustomized(action.id)));

const capturingActionId = ref<string | null>(null);
const captureError = ref("");
let captureHandler: ((event: KeyboardEvent) => void) | null = null;

function displayBinding(action: ShortcutActionDefinition): string {
  if (capturingActionId.value === action.id) return t("shortcuts.settings.recording");
  return getShortcutBinding(action.id) || t("shortcuts.unassigned");
}

function stopCapture() {
  if (captureHandler) {
    window.removeEventListener("keydown", captureHandler, true);
    captureHandler = null;
  }
  capturingActionId.value = null;
  setShortcutDispatchSuspended(false);
}

function startCapture(actionId: string) {
  if (capturingActionId.value === actionId) {
    captureError.value = "";
    stopCapture();
    return;
  }
  stopCapture();
  captureError.value = "";
  capturingActionId.value = actionId;
  setShortcutDispatchSuspended(true);
  captureHandler = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      captureError.value = "";
      stopCapture();
      return;
    }
    // Backspace / Delete：清空绑定，动作不再响应快捷键
    if (
      (event.key === "Backspace" || event.key === "Delete")
      && !event.ctrlKey
      && !event.altKey
      && !event.metaKey
      && !event.shiftKey
    ) {
      event.preventDefault();
      event.stopPropagation();
      setShortcutBinding(actionId, "");
      captureError.value = "";
      stopCapture();
      return;
    }
    const combo = bindingFromKeyboardEvent(event);
    if (!combo) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.isComposing) return;
    if (!isAcceptableShortcutBinding(combo)) {
      captureError.value = t("shortcuts.settings.needModifier");
      return;
    }
    const conflict = findShortcutConflict(combo, actionId, reservedBindings.value);
    if (conflict) {
      captureError.value = conflict.kind === "action"
        ? t("shortcuts.settings.conflictAction", { name: t(conflict.action.labelKey) })
        : conflict.kind === "builtin"
          ? t("shortcuts.settings.conflictBuiltin", { name: t(conflict.labelKey) })
          : t("shortcuts.settings.conflictReserved", { name: conflict.label });
      return;
    }
    setShortcutBinding(actionId, combo);
    captureError.value = "";
    stopCapture();
  };
  window.addEventListener("keydown", captureHandler, true);
}

function resetOne(actionId: string) {
  resetShortcutBinding(actionId);
}

function resetAll() {
  resetAllShortcutBindings();
  captureError.value = "";
  stopCapture();
}

onBeforeUnmount(() => {
  stopCapture();
});
</script>
