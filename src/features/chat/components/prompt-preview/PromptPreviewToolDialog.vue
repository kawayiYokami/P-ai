<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import { formatTokenCount, type PreviewTool } from "./prompt-preview";

const props = defineProps<{
  open: boolean;
  tools: PreviewTool[];
  /** 工具 schema 占的 token，来自后端账单里的 toolsTokens（可能没有）。 */
  toolsTokens?: number;
}>();

const emit = defineEmits<{ (event: "close"): void }>();
const { t } = useI18n();

const expanded = ref<Record<string, boolean>>({});

const totalParams = computed(() =>
  props.tools.reduce((sum, tool) => sum + tool.paramCount, 0),
);

function toggle(name: string) {
  expanded.value = { ...expanded.value, [name]: !expanded.value[name] };
}
</script>

<template>
  <dialog class="modal" :open="open" @cancel.prevent="emit('close')">
    <div
      class="modal-box pai-preview-tool-dialog flex max-h-[80vh] w-[min(46rem,92vw)] max-w-none flex-col gap-0 overflow-hidden rounded-2xl border border-base-300 bg-base-100 p-0"
    >
      <header class="flex items-center gap-2 border-b border-base-300/70 px-4 py-3">
        <h3 class="min-w-0 flex-1 truncate text-sm font-semibold">{{ t("chat.promptPreview.mountedTools") }}</h3>
        <span class="text-caption tabular-nums text-base-content/40">
          {{ t("chat.promptPreview.toolsSummary", { tools: tools.length, params: totalParams }) }}
          <template v-if="toolsTokens"> · ~{{ formatTokenCount(toolsTokens) }} tok</template>
        </span>
        <button type="button" class="pai-preview-tool-dialog__close" :aria-label="t('common.close')" @click="emit('close')">
          <AppIcon name="close" class="size-3.5" aria-hidden="true" />
        </button>
      </header>

      <div class="min-h-0 flex-1 overflow-y-auto px-4 py-1">
        <p v-if="!tools.length" class="px-2 py-6 text-center text-xs text-base-content/45">
          {{ t("chat.promptPreview.noTools") }}
        </p>
        <div v-for="tool in tools" :key="tool.name" class="pai-preview-tool-dialog__row">
          <button type="button" class="flex w-full items-baseline gap-2 py-2 text-left" @click="toggle(tool.name)">
            <span class="min-w-0 flex-1">
              <span class="block truncate font-mono text-xs font-medium text-base-content/85">{{ tool.name }}</span>
              <span class="mt-0.5 block text-caption leading-relaxed text-base-content/45">
                {{ tool.description || t("chat.promptPreview.noDescription") }}
              </span>
            </span>
            <span class="shrink-0 text-caption tabular-nums text-base-content/35">{{ t("chat.promptPreview.paramCount", { count: tool.paramCount }) }}</span>
            <AppIcon
              :name="expanded[tool.name] ? 'chevron-down' : 'chevron-right'"
              class="size-3 shrink-0 self-center text-base-content/30"
              aria-hidden="true"
            />
          </button>
          <pre v-if="expanded[tool.name]" class="pai-preview-tool-dialog__json">{{ tool.parametersJson || t("chat.promptPreview.noSchema") }}</pre>
        </div>
      </div>
    </div>
    <form method="dialog" class="modal-backdrop" @click="emit('close')"><button>close</button></form>
  </dialog>
</template>

<style scoped>
.pai-preview-tool-dialog__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 1.5rem;
  height: 1.5rem;
  border-radius: 0.4rem;
  color: color-mix(in srgb, var(--color-base-content) 45%, transparent);
}

.pai-preview-tool-dialog__close:hover {
  background: var(--color-base-200);
  color: var(--color-base-content);
}

.pai-preview-tool-dialog__row + .pai-preview-tool-dialog__row {
  border-top: 1px solid color-mix(in srgb, var(--color-base-content) 8%, transparent);
}

.pai-preview-tool-dialog__json {
  margin: 0 0 0.5rem;
  max-height: 14rem;
  overflow: auto;
  border-radius: 0.35rem;
  background: color-mix(in srgb, var(--color-base-content) 5%, transparent);
  padding: 0.4rem 0.55rem;
  font-family: var(--app-code-font-family);
  font-size: var(--app-text-caption-size, 0.6875rem);
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-word;
}
</style>
