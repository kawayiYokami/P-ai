<template>
  <ul
    ref="rootRef"
    class="menu menu-sm w-full p-1"
    @contextmenu.prevent="collapseAllProviders"
  >
    <li v-if="placeholder">
      <button
        type="button"
        class="text-sm"
        :class="!selectedId ? 'menu-active' : ''"
        @click="emitSelect('')"
      >
        <span class="min-w-0 flex-1 truncate">{{ placeholder }}</span>
      </button>
    </li>
    <li v-if="extraOptions.length > 0" class="menu-title px-2 pt-2">
      <div class="flex flex-wrap gap-1">
        <button
          v-for="option in extraOptions"
          :key="option.id"
          type="button"
          class="badge badge-outline rounded-full px-3 py-1.5 text-sm transition-colors hover:bg-base-200"
          :class="option.id === selectedId ? 'badge-primary bg-primary/10' : ''"
          @click="emitSelect(option.id)"
        >
          {{ option.label }}
        </button>
      </div>
    </li>
    <li v-if="tree.length === 0 && extraOptions.length === 0 && !placeholder" class="px-3 py-4 text-center text-xs text-base-content/50">
      {{ t("config.api.noModelFound") }}
    </li>
    <!-- 供应商层始终保留；非搜索态每一级一次只展开一项 -->
    <template v-for="provider in tree" :key="provider.id">
      <li>
        <details :open="expandAll || expandedProviderId === provider.id">
          <summary class="font-semibold text-sm" @click.prevent="toggleProvider(provider.id)">
            <span class="min-w-0 flex-1 truncate">{{ provider.name }}</span>
            <span class="badge badge-ghost badge-xs shrink-0">{{ modelCount(provider) }}</span>
          </summary>
          <ul>
            <template v-for="model in provider.models" :key="model.key">
              <li v-if="model.leaves.length > 0">
                <button
                  type="button"
                  class="text-sm"
                  :class="isModelSelected(model) ? 'menu-active' : ''"
                  @click.stop="emitSelect(selectedOrFirstLeafId(model))"
                >
                  <span class="min-w-0 flex-1 truncate">{{ model.name }}</span>
                  <template v-if="model.summaryFields.length > 0">
                    <span
                      v-for="field in model.summaryFields"
                      :key="field"
                      class="badge badge-outline badge-xs font-mono shrink-0"
                    >
                      {{ summaryValue(model.representative, field) }}
                    </span>
                  </template>
                  <span v-if="isModelSelected(model)" class="badge badge-xs badge-primary shrink-0">✓</span>
                  <AppIcon
                    v-if="model.hasMultipleEfforts || model.leaves.length > 1"
                    name="chevron-right"
                    class="size-3 shrink-0 text-base-content/45"
                  />
                </button>
              </li>
            </template>
          </ul>
        </details>
      </li>
    </template>
  </ul>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import type { ApiConfigItem } from "../../../types/app";
import {
  apiConfigSelectionSummary,
  type ApiConfigSelectionModel,
  type ApiConfigSelectionProvider,
  type ApiConfigSelectionSummaryField,
} from "../utils/api-config-selection-tree";

export type ApiConfigSelectionMenuProvider = Omit<ApiConfigSelectionProvider, "models"> & {
  models: Array<ApiConfigSelectionModel & { hasMultipleEfforts?: boolean }>;
};

const props = withDefaults(defineProps<{
  tree: ApiConfigSelectionMenuProvider[];
  selectedId?: string;
  extraOptions?: Array<{ id: string; label: string }>;
  placeholder?: string;
  expandAll?: boolean;
}>(), {
  selectedId: "",
  extraOptions: () => [],
  placeholder: "",
  expandAll: false,
});

const emit = defineEmits<{
  (event: "select", value: string): void;
}>();

const { t } = useI18n();
const rootRef = ref<HTMLElement | null>(null);

const summaryFieldLabels = computed<Record<ApiConfigSelectionSummaryField, string>>(() => ({
  contextWindowTokens: t("config.api.contextWindow"),
  maxOutputTokens: t("config.api.maxOutputTokens"),
  temperature: t("config.api.temperature"),
  enableTools: t("config.api.capTools"),
  enableImage: t("config.api.capImage"),
  enableAudio: t("config.api.capAudio"),
  enableVideo: t("config.api.capVideo"),
}));

function isModelSelected(model: { leaves: Array<{ id: string }> }): boolean {
  if (!props.selectedId) return false;
  return model.leaves.some((leaf) => leaf.id === props.selectedId);
}

function summaryValue(item: ApiConfigItem, field: ApiConfigSelectionSummaryField): string {
  return apiConfigSelectionSummary(item, [field], summaryFieldLabels.value);
}

function modelCount(provider: ApiConfigSelectionMenuProvider): number {
  return provider.models.length;
}

const expandedProviderId = ref("");

function selectedOrFirstLeafId(model: { leaves: Array<{ id: string }> }): string {
  const found = model.leaves.find((leaf) => leaf.id === props.selectedId);
  return found?.id ?? model.leaves[0]?.id ?? "";
}

watch(
  () => [props.selectedId, props.tree] as const,
  ([selectedId, tree]) => {
    if (!selectedId) return;
    for (const provider of tree) {
      const matchedModel = provider.models.find((model) => model.leaves.some((leaf) => leaf.id === selectedId));
      if (matchedModel) {
        expandedProviderId.value = provider.id;
        return;
      }
    }
  },
  { immediate: true },
);

function toggleProvider(providerId: string) {
  expandedProviderId.value = expandedProviderId.value === providerId ? "" : providerId;
}

function collapseAllProviders() {
  expandedProviderId.value = "";
}

function emitSelect(value: string) {
  emit("select", value);
}
</script>
