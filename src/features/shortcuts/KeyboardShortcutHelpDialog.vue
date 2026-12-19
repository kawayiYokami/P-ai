<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="fixed inset-0 z-[9999] flex items-center justify-center bg-base-300/70 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      :aria-label="t('shortcuts.help.title')"
      @click.self="emit('close')"
    >
      <div class="flex max-h-[85vh] w-full max-w-3xl flex-col overflow-hidden rounded-box border border-base-content/10 bg-base-100 shadow-2xl">
        <div class="flex items-center justify-between gap-4 border-b border-base-300 px-5 py-3">
          <div class="min-w-0">
            <div class="text-base font-semibold">{{ t("shortcuts.help.title") }}</div>
            <p class="mt-0.5 text-xs text-base-content/60">{{ t("shortcuts.help.subtitle") }}</p>
          </div>
          <button type="button" class="btn btn-ghost btn-sm btn-square" :aria-label="t('common.close')" @click="emit('close')">
            <span class="text-lg leading-none">✕</span>
          </button>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto px-5 py-4">
          <section v-for="group in groups" :key="group.id" class="mb-5 last:mb-0">
            <div class="mb-2 text-xs font-semibold tracking-wide text-base-content/50">
              {{ t(`shortcuts.groups.${group.id}`) }}
            </div>
            <div class="grid gap-2 sm:grid-cols-2">
              <div
                v-for="action in group.actions"
                :key="action.id"
                class="flex min-w-0 items-center justify-between gap-3 rounded-box bg-base-200/60 px-3 py-2"
              >
                <div class="min-w-0">
                  <div class="truncate text-sm">{{ t(action.labelKey) }}</div>
                  <div class="mt-0.5 text-xs text-base-content/55">{{ t(action.descriptionKey) }}</div>
                </div>
                <span class="shrink-0 rounded border border-base-300 bg-base-100 px-2 py-0.5 font-mono text-xs">
                  {{ bindingOf(action.id) || t("shortcuts.unassigned") }}
                </span>
              </div>
            </div>
          </section>

          <section>
            <div class="mb-2 text-xs font-semibold tracking-wide text-base-content/50">
              {{ t("shortcuts.groups.builtin") }}
            </div>
            <div class="grid gap-2 sm:grid-cols-2">
              <div
                v-for="item in BUILTIN_SHORTCUTS"
                :key="item.id"
                class="flex min-w-0 items-center justify-between gap-3 rounded-box bg-base-200/40 px-3 py-2"
              >
                <div class="min-w-0">
                  <div class="truncate text-sm">{{ t(item.labelKey) }}</div>
                  <div class="mt-0.5 text-xs text-base-content/55">{{ t(item.descriptionKey) }}</div>
                </div>
                <span class="shrink-0 rounded border border-base-300 bg-base-100 px-2 py-0.5 font-mono text-xs">
                  {{ item.binding }}
                </span>
              </div>
            </div>
          </section>
        </div>

        <div class="border-t border-base-300 px-5 py-2.5 text-xs text-base-content/55">
          {{ t("shortcuts.help.footer") }}
        </div>
      </div>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  BUILTIN_SHORTCUTS,
  SHORTCUT_ACTIONS,
  SHORTCUT_GROUP_ORDER,
  type ShortcutActionDefinition,
  type ShortcutGroupId,
} from "./shortcut-definitions";
import { getShortcutBinding, setShortcutDispatchSuspended } from "./shortcut-store";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ (e: "close"): void }>();
const { t } = useI18n();

const groups = computed(() => {
  const result: Array<{ id: ShortcutGroupId; actions: ShortcutActionDefinition[] }> = [];
  for (const groupId of SHORTCUT_GROUP_ORDER) {
    const actions = SHORTCUT_ACTIONS.filter((action) => action.group === groupId);
    if (actions.length > 0) result.push({ id: groupId, actions });
  }
  return result;
});

function bindingOf(actionId: string): string {
  return getShortcutBinding(actionId);
}

function handleKeydown(event: KeyboardEvent) {
  if (!props.open) return;
  if (event.key !== "Escape") return;
  event.preventDefault();
  event.stopPropagation();
  emit("close");
}

watch(
  () => props.open,
  (open) => {
    setShortcutDispatchSuspended(open);
    if (open) window.addEventListener("keydown", handleKeydown, true);
    else window.removeEventListener("keydown", handleKeydown, true);
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeydown, true);
  setShortcutDispatchSuspended(false);
});
</script>
