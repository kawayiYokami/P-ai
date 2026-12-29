<template>
  <ConfigGroup :title="t('simpleSetup.provider')">
    <template #title>
      <h3 class="shrink-0 text-sm font-semibold text-base-content/75">{{ t("simpleSetup.provider") }}</h3>
    </template>
    <template #actions>
      <span class="text-right text-xs leading-snug text-base-content/50">{{ t("simpleSetup.firstProviderHint") }}</span>
    </template>

    <div class="grid gap-3 py-3">
      <label class="grid gap-1.5">
        <span class="text-xs font-medium opacity-70">{{ t("simpleSetup.apiProtocol") }}</span>
        <PaiSelect
          :model-value="draft.customRequestFormat"
          :options="simpleSetupProtocolOptions"
          size="sm"
          class="font-mono"
          @update:model-value="onRequestFormatChange"
        />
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
  </ConfigGroup>

  <!-- 模型配置（极简二合一卡片） -->
  <ConfigGroup :title="t('simpleSetup.models')" flush>
    <template #actions>
      <button
        class="btn btn-md bg-base-200"
        type="button"
        :class="{ loading: refreshingModels }"
        :disabled="refreshingModels"
        @click="emit('refresh-models')"
      >
        <AppIcon v-if="!refreshingModels" name="download" class="size-4" />
        {{
          refreshingModels
            ? t("config.api.fetchingModels")
            : t("config.api.fetchAndSetAllModels")
        }}
      </button>
    </template>

    <div class="divide-y divide-base-300/60">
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
        :model-select-only="draft.customModelOptions.length > 0"
        embedded
        @test="emit('test-model', card.id)"
      />
    </div>
  </ConfigGroup>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import ConfigGroup from "../components/ConfigGroup.vue";
import ApiModelCard from "../components/ApiModelCard.vue";
import PaiSelect from "../../shared/components/PaiSelect.vue";
import { simpleSetupProtocolOptions, type SimpleModelCard, type SimpleSetupDraft } from "./quick-setup-provider";
import type { QuickModelConnectionResult } from "./use-quick-model-setup";

const props = defineProps<{
  draft: SimpleSetupDraft;
  refreshingModels: boolean;
  modelConnectionTesting: Record<SimpleModelCard, boolean>;
  modelConnectionResult: Record<SimpleModelCard, QuickModelConnectionResult | null>;
}>();

const emit = defineEmits<{
  (e: "refresh-models"): void;
  (e: "test-model", card: SimpleModelCard): void;
}>();

const { t } = useI18n();
const showApiKey = ref(false);

const modelCards = computed(() => [
  { id: "quick" as SimpleModelCard, label: t("simpleSetup.modelQuick"), hint: t("simpleSetup.modelQuickHint") },
  { id: "expert" as SimpleModelCard, label: t("simpleSetup.modelExpert"), hint: t("simpleSetup.modelExpertHint") },
]);

function onRequestFormatChange(value: string | number) {
  props.draft.customRequestFormat = String(value) as SimpleSetupDraft["customRequestFormat"];
}

</script>
