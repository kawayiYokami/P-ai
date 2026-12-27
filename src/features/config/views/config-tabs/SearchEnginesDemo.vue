<template>
  <div class="flex flex-col gap-2">
    <GalleryControls>
      <label class="flex items-center gap-1">
        <span class="opacity-70">宽度</span>
        <PaiSelect :model-value="demoWidth" :options="WIDTH_OPTIONS" size="xs" @update:model-value="onDemoWidthChange" />
      </label>
      <label class="flex items-center gap-1">
        <span class="opacity-70">数据档位</span>
        <PaiSelect :model-value="demoState" :options="STATE_OPTIONS" size="xs" @update:model-value="onDemoStateChange" />
      </label>
      <span class="opacity-60">脏态：{{ dirty ? "有改动" : "干净" }}</span>
    </GalleryControls>

    <div
      class="overflow-hidden rounded-box border border-base-300"
      :style="{ width: `min(${demoWidth}px, 100%)` }"
    >
      <SettingsPageShell
        v-model:tab="activeTab"
        :tabs="demoTabs"
        :breadcrumb="demoBreadcrumb"
      >
        <template #actions>
          <div class="flex flex-wrap items-center gap-2">
            <button
              v-if="dirty"
              class="btn btn-md btn-ghost gap-1.5 text-base-content/70 hover:text-base-content"
              type="button"
              @click="restoreDraft"
            >
              <AppIcon name="rotate-ccw" class="h-4 w-4" />
              <span>{{ t("config.api.restoreProviderDraft") }}</span>
            </button>
            <button
              class="btn btn-md btn-ghost gap-1.5"
              :class="dirty ? 'btn-primary' : 'bg-base-100'"
              type="button"
              :disabled="!dirty"
              @click="mockSave"
            >
              <AppIcon name="save" class="h-4 w-4" />
              <span>{{ t("common.save") }}</span>
            </button>
          </div>
        </template>

        <SearchEnginesPanel
          ref="panelRef"
          :config="config"
          :last-saved-config-json="savedJson"
        />
      </SettingsPageShell>
    </div>

    <p class="text-xs opacity-60" data-demo-chrome>
      渲染的是真实的 SettingsPageShell + SearchEnginesPanel：配置为 mock（五个引擎、多把密钥、含掩码），
      保存按钮只把当前值写成新的基准快照，不落库。
    </p>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import GalleryControls from "../../../dev-gallery/GalleryControls.vue";
import PaiSelect from "../../../shared/components/PaiSelect.vue";
import type { PaiSelectOption } from "../../../shared/components/PaiSelect.vue";
import type { AppConfig, SearchEngineConfigItem, SearchMode } from "../../../../types/app";
import SettingsPageShell from "../../components/SettingsPageShell.vue";
import type { SettingsBreadcrumbItem } from "../../components/settings-breadcrumb-types";
import type { UnderlineTabItem } from "../../../shared/components/underline-tabs-types";
import SearchEnginesPanel from "./SearchEnginesPanel.vue";

const { t } = useI18n();

const WIDTH_OPTIONS: PaiSelectOption[] = [
  { value: 640, label: "640" },
  { value: 760, label: "760" },
  { value: 900, label: "900" },
];
const STATE_OPTIONS: PaiSelectOption[] = [
  { value: "auto", label: "自动模式（未改动）" },
  { value: "fixed", label: "指定 DeepSeek" },
  { value: "dirty", label: "改过两项（脏草稿）" },
];

const demoWidth = ref(760);
const demoState = ref<"auto" | "fixed" | "dirty">("auto");
const activeTab = ref("searchEngines");

function onDemoWidthChange(value: string | number) {
  demoWidth.value = Number(value);
}

function onDemoStateChange(value: string | number) {
  demoState.value = value as "auto" | "fixed" | "dirty";
}

const demoTabs: UnderlineTabItem[] = [
  { key: "text", label: t("config.api.capabilityText") },
  { key: "voice", label: t("config.api.capabilityVoice") },
  { key: "embedding", label: t("config.api.capabilityEmbedding") },
  { key: "rerank", label: t("config.api.capabilityRerank") },
  { key: "imageGeneration", label: t("config.tabs.imageGeneration") },
  { key: "searchEngines", label: t("config.tabs.searchEngines") },
];

const demoBreadcrumb: SettingsBreadcrumbItem[] = [{ label: t("config.tabs.api") }];

function baseEngines(): SearchEngineConfigItem[] {
  return [
    { id: "exa", apiKeys: [] },
    { id: "parallel", apiKeys: ["pl-demo-1", "pl-demo-2"] },
    { id: "firecrawl", apiKeys: [] },
    { id: "tavily", apiKeys: ["tvly***ey"] },
    { id: "deepseek", apiKeys: [] },
  ];
}

function buildConfig(state: "auto" | "fixed" | "dirty"): AppConfig {
  const engines = baseEngines();
  let mode: SearchMode = { mode: "auto" };
  if (state === "fixed") {
    const deepseek = engines.find((entry) => entry.id === "deepseek");
    if (deepseek) {
      deepseek.apiKeys = ["sk-demo-deepseek"];
    }
    mode = { mode: "fixed", engineId: "deepseek" };
  }
  if (state === "dirty") {
    const tavily = engines.find((entry) => entry.id === "tavily");
    if (tavily) tavily.apiKeys = [];
    const exa = engines.find((entry) => entry.id === "exa");
    if (exa) exa.apiKeys = ["sk-demo-exa"];
  }
  return { searchEngines: engines, searchMode: mode } as unknown as AppConfig;
}

const config = ref<AppConfig>(buildConfig("auto"));
const savedJson = ref(JSON.stringify({ searchEngines: buildConfig("auto").searchEngines, searchMode: { mode: "auto" } }));
const panelRef = ref<{ dirty: boolean; restoreDraft: () => void } | null>(null);
const dirty = computed(() => panelRef.value?.dirty === true);

watch(demoState, (state) => {
  const next = buildConfig(state);
  config.value = next;
  const baseline = state === "dirty" ? buildConfig("auto") : next;
  savedJson.value = JSON.stringify({
    searchEngines: baseline.searchEngines,
    searchMode: baseline.searchMode,
  });
});

function mockSave() {
  savedJson.value = JSON.stringify({
    searchEngines: config.value.searchEngines,
    searchMode: config.value.searchMode,
  });
}

function restoreDraft() {
  panelRef.value?.restoreDraft();
}
</script>
