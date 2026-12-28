<template>
  <SettingsPageShell area="models"
    :breadcrumb="apiBreadcrumb"
    :tab="headerTab"
    :tabs="headerTabs"
    :hide-tabs="inDetailMode"
    @update:tab="onHeaderTabChange"
  >
    <template #actions>
      <div
        v-if="activeTopTab === 'searchEngines'"
        class="flex flex-wrap items-center gap-2"
      >
        <button
          v-if="searchEnginesDirty"
          class="btn btn-md btn-ghost gap-1.5 text-base-content/70 hover:text-base-content"
          type="button"
          :disabled="props.savingConfig"
          :title="t('config.api.restoreProviderDraft')"
          @click="restoreSearchEnginesDraft"
        >
          <AppIcon name="rotate-ccw" class="h-4 w-4" />
          <span>{{ t("config.api.restoreProviderDraft") }}</span>
        </button>
        <button
          class="btn btn-md btn-ghost gap-1.5"
          :class="searchEnginesDirty ? 'btn-primary' : 'bg-base-100'"
          type="button"
          :disabled="!searchEnginesDirty || props.savingConfig"
          :title="props.savingConfig ? t('config.api.saving') : t('config.api.saveConfig')"
          @click="saveSearchEngines"
        >
          <span v-if="props.savingConfig" class="loading loading-spinner loading-xs"></span>
          <AppIcon name="save" v-else class="h-4 w-4" />
          <span>{{ props.savingConfig ? t("config.api.saving") : t("common.save") }}</span>
        </button>
      </div>
      <div
        v-else-if="inDetailMode && (activeTopTab === 'imageGeneration' || selectedProvider)"
        class="flex flex-wrap items-center gap-2"
      >
        <template v-if="activeTopTab !== 'imageGeneration'">
          <button
            v-if="currentProviderDirty"
            class="btn btn-md btn-ghost gap-1.5 text-base-content/70 hover:text-base-content"
            type="button"
            :disabled="props.savingConfig"
            :title="t('config.api.restoreProviderDraft')"
            @click="handleRestoreProviderDraft"
          >
            <AppIcon name="rotate-ccw" class="h-4 w-4" />
            <span>{{ t("config.api.restoreProviderDraft") }}</span>
          </button>
          <button
            class="btn btn-md btn-ghost gap-1.5"
            :class="currentProviderDirty ? 'btn-primary' : 'bg-base-100'"
            type="button"
            :disabled="!currentProviderDirty || props.savingConfig"
            :title="props.savingConfig ? t('config.api.saving') : t('config.api.saveConfig')"
            @click="handleSaveApiConfig"
          >
            <span v-if="props.savingConfig" class="loading loading-spinner loading-xs"></span>
            <AppIcon name="save" v-else class="h-4 w-4" />
            <span>{{ props.savingConfig ? t("config.api.saving") : t("common.save") }}</span>
          </button>
        </template>
        <template v-else>
          <button
            v-if="imageToolbarDirty"
            class="btn btn-md btn-ghost gap-1.5 text-base-content/70 hover:text-base-content"
            type="button"
            :disabled="imageToolbarSaving"
            @click="restoreImageProviderConfig"
          >
            <AppIcon name="rotate-ccw" class="h-4 w-4" />
            <span>{{ t("common.reset") }}</span>
          </button>
          <button
            class="btn btn-md btn-ghost gap-1.5"
            :class="imageToolbarDirty ? 'btn-primary' : 'bg-base-100'"
            type="button"
            :disabled="!imageToolbarDirty || imageToolbarSaving"
            @click="saveImageProviderConfig"
          >
            <span v-if="imageToolbarSaving" class="loading loading-spinner loading-xs"></span>
            <AppIcon name="save" v-else class="h-4 w-4" />
            <span>{{ imageToolbarSaving ? t("config.api.saving") : t("common.save") }}</span>
          </button>
        </template>
      </div>
    </template>

    <Transition name="pai-config-content" mode="out-in">
    <div v-if="inDetailMode" key="detail">
      <div v-if="activeTopTab !== 'imageGeneration' && selectedProvider" class="grid gap-4">
      <ConfigTemplate v-model="providerTemplateValues" :groups="providerTemplateGroups">
        <template #field-baseUrl="{ field, value, update }">
          <label class="grid min-w-0 gap-2">
            <div class="text-sm">{{ field.label }}</div>
            <input
              :value="String(value ?? '')"
              :placeholder="field.placeholder"
              class="input input-bordered input-sm w-full"
              @input="update(($event.target as HTMLInputElement).value)"
            />
          </label>
        </template>
        <template #row-allow-concurrent>
          <div class="grid min-w-0 gap-2">
            <div class="flex items-center justify-between gap-3">
              <span class="text-sm">{{ t("config.api.allowConcurrentRequests") }}</span>
              <span class="text-sm tabular-nums">{{ providerConcurrentLimitLabel(selectedProvider) }}</span>
            </div>
            <input
              :value="providerConcurrentLimit(selectedProvider)"
              type="range"
              min="0"
              max="16"
              step="1"
              class="range range-sm w-full"
              @input="updateProviderConcurrentLimit(selectedProvider, ($event.target as HTMLInputElement).value)"
            />
          </div>
        </template>
      </ConfigTemplate>


      <ApiKeyListCard
        v-if="!selectedProviderIsCodex && !selectedProviderIsGrok"
        :title="t('config.imageGeneration.apiKeys')"
        :key="selectedProvider.id"
        :model-value="selectedProvider.apiKeys"
        :connection-test-key-status="connectionTestKeyStatus"
        @update:model-value="updateSelectedApiKeys"
        @click-status="handleConnectionStatusDotClick"
      />

      <CodexProviderPanel
        v-else-if="selectedProviderIsCodex"
        :provider="selectedProvider"
        :draft-groups="draftModelGroups"
        @select-model="selectModelCard"
      />
      <GrokProviderPanel
        v-if="selectedProviderIsGrok"
        :provider-id="selectedProvider.id"
      />

      <ConfigGroup v-if="!selectedProviderIsCodex" :title="t('config.api.modelCards')" flush>
        <template #actions>
          <div class="flex flex-wrap items-center justify-end gap-1.5">
            <label class="input input-bordered input-sm flex w-44 items-center gap-1.5">
              <AppIcon name="search" class="size-3.5 shrink-0 text-base-content/50" />
              <input
                v-model="modelSearchQuery"
                class="min-w-0 flex-1 bg-transparent text-xs outline-none"
                :placeholder="t('config.api.searchModel')"
              />
            </label>
            <button class="btn btn-sm" type="button" :class="{ loading: fetchingAllModels }"
              :disabled="fetchingAllModels || props.refreshingModels" @click="fetchAndSetAllModels">
              <AppIcon v-if="!fetchingAllModels" name="download" class="size-4" />
              <span>{{ fetchingAllModels ? t("config.api.fetchingModels") : t("config.api.fetchAndSetAllModels") }}</span>
            </button>
            <button
              class="btn btn-sm btn-square"
              type="button"
              :title="t('config.api.refreshModels')"
              :aria-label="t('config.api.refreshModels')"
              :class="{ loading: props.refreshingModels && !fetchingAllModels }"
              :disabled="props.refreshingModels || fetchingAllModels"
              @click="emit('refreshModels', selectedProvider)"
            >
              <AppIcon v-if="!(props.refreshingModels && !fetchingAllModels)" name="refresh-cw" class="size-4" />
            </button>
            <button class="btn btn-sm btn-primary" type="button" @click="addModelCard">
              <AppIcon name="plus" class="size-4" />
              <span>{{ t("config.api.addModel") }}</span>
            </button>
          </div>
        </template>

        <div v-if="filteredDraftModelGroups.length === 0" class="py-8 text-center text-xs text-base-content/50">
          {{ draftModelGroups.length === 0 ? t("config.api.noModelCards") : t("config.api.noMatchingModel") }}
        </div>
        <div v-else class="divide-y divide-base-300/60">
              <ApiModelCard
                v-for="group in filteredDraftModelGroups"
                :key="group.uid"
                :card="group.primary"
                :model-options="providerModelOptions"
                :open="openModelCardUids.includes(group.uid)"
                :capability="reasoningCapability(group) ?? null"
                :show-delete="true"
                :delete-disabled="false"
                :show-capability-toggles="selectedCapability === 'text'"
                :show-context-window="selectedCapability === 'text'"
                :show-temperature="selectedCapability === 'text'"
                :show-max-output-tokens="selectedCapability === 'text'"
                :protocol-hint="selectedProtocol === 'auto' ? resolvedAdapterByModel[modelNameOf(group.primary)] : ''"
                :documentation-url="modelDocumentationUrl(group)"
                :connection-result="modelConnectionResult[group.uid] ?? null"
                :show-connection-test="true"
                :connection-testing="modelConnectionTesting[group.uid] ?? false"
                :context-window-max="contextWindowMax(group)"
                embedded
                @update:open="setModelCardOpen(group.uid, $event)"
                @select="selectModelCard(group)"
                @remove="removeModelGroup(group)"
                @sync-metadata="handleModelCardSyncMetadata(group)"
                @select-option="(option: string) => selectModelOption(group, option)"
                @test="testModelConnection(group)"
                @toggle-max-output="handleCustomMaxOutputTokensToggle(group)"
                @open-documentation="openModelDocumentation(group)"
              />
        </div>
      </ConfigGroup>
      <div class="flex justify-start border-t border-base-300/60 pt-3">
        <button
          class="btn btn-sm btn-ghost gap-1.5 text-base-content/45 hover:bg-error/10 hover:text-error"
          type="button"
          :disabled="scopedProviderList.length <= 1"
          :title="t('config.api.removeProvider')"
          @click="removeProvider(selectedProviderId)"
        >
          <AppIcon name="trash" class="h-4 w-4" />
          <span>{{ t("config.api.removeProvider") }}</span>
        </button>
      </div>
    </div>

          <div v-else-if="activeTopTab === 'imageGeneration'" class="grid gap-3">
            <ImageGenerationTab
              ref="imageGenerationTabRef"
              :config="config"
              :selected-provider-id="selectedImageProviderId"
              :saving-config="savingConfig"
              :save-config-action="saveApiConfigAction"
              :last-saved-config-json="lastSavedConfigJson"
              :set-status-action="setStatusAction"
              @update:selected-provider-id="selectedImageProviderId = $event"
            />
            <div class="flex justify-start border-t border-base-300/60 pt-3">
              <button
                class="btn btn-sm btn-ghost gap-1.5 text-base-content/45 hover:bg-error/10 hover:text-error"
                type="button"
                :disabled="imageToolbarRemoveDisabled"
                @click="removeImageProvider"
              >
                <AppIcon name="trash" class="h-4 w-4" />
                <span>{{ t("config.api.removeProvider") }}</span>
              </button>
            </div>
          </div>
    </div>

    <div v-else-if="activeTopTab === 'searchEngines'" key="searchEngines">
      <SearchEnginesPanel
        ref="searchEnginesPanelRef"
        :config="config"
        :last-saved-config-json="lastSavedConfigJson"
      />
    </div>

    <div v-else key="overview" class="space-y-3">
      <!-- 图像生成分类 -->
      <template v-if="activeTopTab === 'imageGeneration'">
        <div class="config-grid-auto-md">
          <div
            v-for="provider in filteredImageProviders"
            :key="provider.id"
            role="button"
            tabindex="0"
            class="rounded-box border border-base-300 bg-base-100 p-4 hover:border-primary/50 transition-all duration-150 cursor-pointer flex flex-col justify-between gap-3 select-none active:scale-[0.99] group"
            @click="enterImageProvider(provider.id)"
            @keydown.enter.prevent="enterImageProvider(provider.id)"
            @keydown.space.prevent="enterImageProvider(provider.id)"
          >
            <!-- 头部：图标 + 供应商名称 + 类型 -->
            <div class="flex items-start justify-between gap-2.5 min-w-0">
              <div class="flex min-w-0 flex-1 items-center gap-2.5">
                <span class="flex size-8 shrink-0 items-center justify-center rounded-lg border border-base-300 bg-base-200/50">
                  <img
                    v-if="iconUrlByKey(imageProviderIconKey(provider)) && !iconIsMaskByKey(imageProviderIconKey(provider))"
                    :src="iconUrlByKey(imageProviderIconKey(provider))"
                    alt=""
                    class="size-5 object-contain"
                  />
                  <span
                    v-else-if="iconUrlByKey(imageProviderIconKey(provider))"
                    class="block size-5"
                    :style="providerPresetMaskStyle(imageProviderIconKey(provider))"
                  ></span>
                  <AppIcon v-else name="puzzle" class="size-4 text-base-content/50" />
                </span>
                <div class="min-w-0 flex-1">
                  <div class="text-sm font-semibold text-base-content truncate group-hover:text-primary transition-colors">
                    {{ provider.name || provider.id }}
                  </div>
                  <div class="text-xs opacity-50 truncate mt-0.5 font-mono">
                    {{ provider.providerType === 'xai' && provider.codexApiProviderId
                      ? t('config.imageGeneration.credentialRef')
                      : (formatEndpointDisplay(provider.baseUrl) || '-') }}
                  </div>
                </div>
              </div>

              <span class="badge badge-ghost badge-xs uppercase font-mono shrink-0">{{ provider.providerType }}</span>
            </div>

            <!-- 底栏：模型数 + Key 数 + 进入指示 -->
            <div class="flex items-center justify-between border-t border-base-300 pt-2.5 text-xs opacity-70">
              <div class="flex items-center gap-1.5">
                <span class="badge badge-sm badge-neutral">{{ t('config.api.modelCount', { count: provider.models?.length || 0 }) }}</span>
                <span v-if="provider.providerType !== 'codex'" class="badge badge-sm badge-ghost">{{ t('config.api.keyCount', { count: provider.apiKeys?.length || 0 }) }}</span>
              </div>
              <AppIcon name="chevron-right" class="size-3 shrink-0 text-base-content/45 transition-all group-hover:translate-x-0.5" />
            </div>
          </div>

          <!-- 新增供应商卡：网格末位入口 -->
          <button
            type="button"
            class="flex flex-col items-center justify-center gap-1.5 rounded-box border border-dashed border-base-300 bg-base-100 p-3.5 text-base-content/50 transition-all hover:border-primary/50 hover:text-primary sm:p-4"
            @click="onAddProviderClick"
          >
            <AppIcon name="plus" class="size-4" />
            <span class="text-sm font-medium">{{ t('config.api.addProvider') }}</span>
          </button>
        </div>
      </template>

      <!-- LLM (text, voice, embedding, rerank) 分类 -->
      <template v-else>
        <div class="config-grid-auto-md">
          <div
            v-for="provider in filteredScopedProviders"
            :key="provider.id"
            role="button"
            tabindex="0"
            class="rounded-box border border-base-300 bg-base-100 p-3.5 hover:border-primary/50 transition-all duration-150 cursor-pointer flex items-center justify-between gap-3 select-none active:scale-[0.99] group"
            @click="enterProvider(provider.id)"
            @keydown.enter.prevent="enterProvider(provider.id)"
            @keydown.space.prevent="enterProvider(provider.id)"
          >
            <!-- 左侧：图标 + 供应商名称 + 徽章 + 端点地址 -->
            <div class="flex min-w-0 flex-1 items-center gap-3">
              <span class="flex size-8 shrink-0 items-center justify-center rounded-lg border border-base-300 bg-base-200/50">
                <img
                  v-if="iconUrlByKey(providerIconKey(provider)) && !iconIsMaskByKey(providerIconKey(provider))"
                  :src="iconUrlByKey(providerIconKey(provider))"
                  alt=""
                  class="size-5 object-contain"
                />
                <span
                  v-else-if="iconUrlByKey(providerIconKey(provider))"
                  class="block size-5"
                  :style="providerPresetMaskStyle(providerIconKey(provider))"
                ></span>
                <AppIcon v-else name="puzzle" class="size-4 text-base-content/50" />
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5 min-w-0">
                  <span class="text-sm font-semibold text-base-content truncate group-hover:text-primary transition-colors">
                    {{ provider.name || provider.id }}
                  </span>
                  <span v-if="isProviderDirty(provider)" class="badge badge-warning badge-xs shrink-0">{{ t('config.api.unsaved') }}</span>
                </div>
                <div class="font-mono text-xs opacity-50 truncate mt-1">
                  {{ formatEndpointDisplay(provider.baseUrl) || '-' }}
                </div>
              </div>
            </div>

            <!-- 右侧：进入指示 -->
            <div class="shrink-0 flex items-center">
              <AppIcon name="chevron-right" class="size-3 shrink-0 text-base-content/45 transition-all group-hover:translate-x-0.5" />
            </div>
          </div>

          <!-- 新增供应商卡：网格末位入口 -->
          <button
            type="button"
            class="flex flex-col items-center justify-center gap-1.5 rounded-box border border-dashed border-base-300 bg-base-100 p-3.5 text-base-content/50 transition-all hover:border-primary/50 hover:text-primary sm:p-4"
            @click="onAddProviderClick"
          >
            <AppIcon name="plus" class="size-4" />
            <span class="text-sm font-medium">{{ t('config.api.addProvider') }}</span>
          </button>
        </div>
      </template>
    </div>
    </Transition>
    <dialog ref="providerDeleteDialogRef" class="modal" @close="closeDeleteProviderDialog" @cancel.prevent="closeDeleteProviderDialog">
      <div class="modal-box max-w-sm">
        <h3 class="text-lg font-semibold">{{ t("config.api.deleteProviderTitle") }}</h3>
        <p class="py-3 text-sm opacity-80">{{ t("config.api.deleteProviderConfirm", { name: pendingDeleteProviderName }) }}</p>
        <div class="modal-action">
          <button class="btn btn-ghost" type="button" @click="closeDeleteProviderDialog">
            {{ t("common.cancel") }}
          </button>
          <button class="btn btn-error" type="button" @click="confirmDeleteProvider">
            {{ t("common.confirm") }}
          </button>
        </div>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button @click.prevent="closeDeleteProviderDialog">close</button>
      </form>
    </dialog>
    <dialog ref="providerPresetDialogRef" class="modal" @close="closeProviderPresetDialog" @cancel.prevent="closeProviderPresetDialog">
      <div class="modal-box max-w-xl overflow-hidden p-0">
        <div class="border-b border-base-300/60 px-4 pb-3 pt-4">
          <div class="flex items-center gap-3">
            <h3 class="min-w-0 flex-1 text-base font-semibold">{{ t("config.api.providerPresetTitle") }}</h3>
            <button
              class="btn btn-sm btn-square btn-ghost"
              type="button"
              :aria-label="t('common.close')"
              @click="closeProviderPresetDialog"
            >
              <AppIcon name="close" class="size-4" />
            </button>
          </div>
          <label class="input input-bordered input-sm mt-3 flex w-full items-center gap-2">
            <AppIcon name="search" class="size-4 shrink-0 text-base-content/50" />
            <input
              ref="providerPresetSearchInput"
              v-model="providerPresetQuery"
              class="min-w-0 flex-1 bg-transparent text-sm outline-none"
              :placeholder="t('config.api.providerPresetSearch')"
            />
          </label>
        </div>
        <OverlayScrollArea scroller-class="max-h-[min(56vh,460px)] p-2">
          <button
            type="button"
            class="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left transition-colors hover:bg-base-200"
            @click="chooseProviderPreset(null)"
          >
            <span class="flex size-8 shrink-0 items-center justify-center rounded-lg border border-base-300 bg-base-200/50 text-base-content/70">
              <AppIcon name="sliders-horizontal" class="size-4" />
            </span>
            <span class="min-w-0 flex-1">
              <span class="block text-sm font-medium">{{ t("config.api.providerPresetCustom") }}</span>
              <span class="block truncate text-xs text-base-content/55">{{ t("config.api.providerPresetCustomHint") }}</span>
            </span>
          </button>
          <template v-for="group in filteredProviderPresetGroups" :key="group.kind">
            <div class="px-3 pb-1 pt-3 text-xs font-medium text-base-content/50">{{ group.label }}</div>
            <button
              v-for="preset in group.items"
              :key="preset.id"
              type="button"
              class="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left transition-colors hover:bg-base-200"
              @click="chooseProviderPreset(preset)"
            >
              <span class="flex size-8 shrink-0 items-center justify-center rounded-lg border border-base-300 bg-base-200/50">
                <img
                  v-if="presetIconUrl(preset) && !presetIconIsMask(preset)"
                  :src="presetIconUrl(preset)"
                  alt=""
                  class="size-5 object-contain"
                />
                <span
                  v-else-if="presetIconUrl(preset)"
                  class="block size-5"
                  :style="providerPresetMaskStyle(preset.icon)"
                ></span>
                <AppIcon v-else name="puzzle" class="size-4 text-base-content/50" />
              </span>
              <span class="min-w-0 flex-1">
                <span class="block truncate text-sm">{{ preset.name }}</span>
                <span v-if="preset.note" class="block truncate text-xs text-base-content/55">{{ preset.note }}</span>
                <span class="block truncate font-mono text-xs text-base-content/45">{{ preset.baseUrl }}</span>
              </span>
            </button>
          </template>
          <div
            v-if="providerPresetQuery.trim() && filteredProviderPresetGroups.length === 0"
            class="px-3 py-6 text-center text-sm text-base-content/50"
          >
            {{ t("config.api.providerPresetEmpty") }}
          </div>
        </OverlayScrollArea>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button @click.prevent="closeProviderPresetDialog">close</button>
      </form>
    </dialog>
  </SettingsPageShell>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import type { ApiModelConfigItem, ApiProviderConfigItem, ApiRequestFormat, AppConfig, ClientUserAgentPreset, CodexAuthMode, CodexAuthStatus, ImageGenerationProviderConfigItem } from "../../../../types/app";
import ApiKeyListCard, { type ApiKeyConnectionStatus } from "../../components/ApiKeyListCard.vue";
import ApiModelCard from "../../components/ApiModelCard.vue";
import ConfigGroup from "../../components/ConfigGroup.vue";
import ConfigTemplate from "../../components/ConfigTemplate.vue";
import SettingsPageShell from "../../components/SettingsPageShell.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import type { SettingsBreadcrumbItem } from "../../components/settings-breadcrumb-types";
import type { UnderlineTabItem } from "../../../shared/components/underline-tabs-types";
import { canUseTransportGenaiChatAdapters, invokeTauri, listClientUserAgents, listTransportGenaiChatAdapters, openTransportExternalUrl } from "../../../../services/tauri-api";
import CodexProviderPanel from "./CodexProviderPanel.vue";
import GrokProviderPanel from "./GrokProviderPanel.vue";
import ImageGenerationTab from "./ImageGenerationTab.vue";
import SearchEnginesPanel from "./SearchEnginesPanel.vue";
import { matchProviderPresetIcon, PROVIDER_PRESETS, type ProviderPreset, type ProviderPresetKind } from "./provider-presets";
import { providerPresetIconInfo, providerPresetMaskStyle } from "./provider-preset-icons";
import {
  appendImageGenerationProvider,
} from "../../utils/image-generation-config";
import { nextApiIdSeed } from "../../utils/api-id";
import { apiEndpointId } from "../../utils/api-endpoint-id";
import { normalizeApiRequestFormat } from "../../utils/api-request-format";
import { collectDirtyFields } from "../../utils/dirty-field-diff";
import { imageGenerationDirtySnapshot } from "../../utils/image-generation-config";
import {
  formatEndpointDisplay,
  reasoningEffortsForRequestFormat,
} from "../../utils/api-config-display";
import { buildModelCapability, capabilityHasContextWindow, type ModelCapabilitySnapshot } from "../../utils/model-capability";
import {
  AUTO_CONTEXT_WINDOW_TOKENS,
  buildDraftGroups,
  createDraftGroupUid,
  draftModelsFromGroups,
  isModelDeprecated,
  modelNameOf,
  type DraftModelGroup,
} from "../../utils/draft-model-groups";
import type { ConfigTemplateGroup } from "../../components/config-template";
import { useUnsavedChangesGuard } from "../../composables/use-unsaved-changes-guard";

type ApiCapability = "text" | "voice" | "embedding" | "rerank";
type ApiTopTab = ApiCapability | "imageGeneration" | "searchEngines";

type ProtocolOption = { value: ApiRequestFormat; label: string; loginProvider?: "grok" };
type FetchModelMetadataResult = {
  found: boolean;
  fuzzyMatch?: boolean | null;
  providerName?: string | null;
  providerApi?: string | null;
  matchedModelId?: string | null;
  contextWindowTokens?: number | null;
  maxOutputTokens?: number | null;
  enableImage?: boolean | null;
  enableVideo?: boolean | null;
  enableTools?: boolean | null;
  enableAudio?: boolean | null;
  reasoning?: boolean | null;
  reasoningEffortOptions?: string[] | null;
  documentationUrl?: string | null;
};
type ModelCapabilityLimits = Partial<ModelCapabilitySnapshot> & {
  metadataFound?: boolean;
};
export type ProviderToolbarOption = {
  id: string;
  label: string;
};

type ImageGenerationToolbarState = {
  providers: ProviderToolbarOption[];
  selectedProviderId: string;
  dirty: boolean;
  saving: boolean;
  removeDisabled: boolean;
  restoreDisabled: boolean;
  saveDisabled: boolean;
};
type ImageGenerationTabPublicInstance = {
  toolbarState: ImageGenerationToolbarState;
  addProvider: () => ImageGenerationProviderConfigItem;
  removeSelectedProvider: () => Promise<boolean>;
  restoreImageConfig: () => void;
  saveImageConfig: () => Promise<boolean>;
};

const SLIDER_CONTEXT_MIN = 16_000;
const AUTO_CONTEXT_WINDOW_SMALL_MODEL_THRESHOLD = 200_000;
const FALLBACK_CONTEXT_WINDOW_MAX = 2_000_000;
const DEFAULT_CODEX_BASE_URL = "https://chatgpt.com/backend-api/codex";
const DEFAULT_CODEX_AUTH_MODE: CodexAuthMode = "read_local";
const DEFAULT_CODEX_LOCAL_AUTH_PATH = "~/.codex/auth.json";
const DEFAULT_CODEX_ORIGINATOR = "codex-tui";
const DEFAULT_REASONING_EFFORT = "medium";
const props = defineProps<{
  config: AppConfig;
  baseUrlReference: string;
  refreshingModels: boolean;
  modelOptions: string[];
  modelRefreshOk: boolean;
  modelRefreshError: string;
  configDirty: boolean;
  savingConfig: boolean;
  saveApiConfigAction: () => Promise<boolean> | boolean;
  restoreApiConfigAction: () => boolean;
  normalizeApiBindingsAction: () => void;
  lastSavedConfigJson: string;
  setStatusAction: (text: string, tone?: "default" | "success" | "error", sticky?: boolean) => void;
}>();

const emit = defineEmits<{
  // 携带详情页认定的当前供应商：刷新只认它，不依赖配置里的全局模型字段，
  // 否则供应商删光模型（端点被置空）后刷新会误判「未选中供应商」。
  (e: "refreshModels", provider: ApiProviderConfigItem | null, options?: { silent?: boolean; onModels?: (models: string[]) => void; onFinish?: () => void }): void;
}>();

const { t } = useI18n();
const unsavedGuard = useUnsavedChangesGuard();

onMounted(() => {
  const unregister = unsavedGuard.registerDirtyChecker("api-provider", {
    // 显式优先级高于全局 config checker：「保存并离开」应先落在具体 provider 草稿上。
    priority: 10,
    // 只在详情页（inDetailMode）才认为当前 provider 是「正在被编辑的草稿」；
    // 列表页 selectedProvider 会兜底到 activeProviderList[0]，不代表用户在改它。
    isDirty: () => inDetailMode.value && activeTopTab.value !== "imageGeneration" && currentProviderDirty.value,
    // dev 模式弹窗里的字段清单：与 currentProviderDirty 用同一对对象
    describeDirty: () => {
      const provider = selectedProvider.value;
      const pair = resolveProviderComparePair();
      if (!provider || !pair) return [];
      return collectDirtyFields(pair.saved, pair.current, `apiProviders[${provider.id}]`);
    },
    title: t("config.unsavedConfirm.title"),
    message: t("config.unsavedConfirm.message"),
    onDiscard: () => {
      revertUnsavedConfigIfNeeded();
    },
    onSave: async () => {
      return await handleSaveApiConfig();
    },
  });
  const unregisterImage = unsavedGuard.registerDirtyChecker("image-provider", {
    priority: 10,
    isDirty: () => inDetailMode.value && activeTopTab.value === "imageGeneration" && imageToolbarDirty.value,
    // dev 模式弹窗里的字段清单：与图片生成页的 imageDirty 用同一个快照函数
    describeDirty: () => {
      try {
        return collectDirtyFields(
          imageGenerationDirtySnapshot(JSON.parse(String(props.lastSavedConfigJson || "{}")) as Partial<AppConfig>),
          imageGenerationDirtySnapshot(props.config),
          "imageProviders",
        );
      } catch {
        return [];
      }
    },
    title: t("config.unsavedConfirm.title"),
    message: t("config.unsavedConfirm.message"),
    onDiscard: () => {
      restoreImageProviderConfig();
    },
    onSave: async () => {
      return await saveImageProviderConfig();
    },
  });
  onUnmounted(() => {
    unregister();
    unregisterImage();
  });
});
const providerDeleteDialogRef = ref<HTMLDialogElement | null>(null);
const providerDeleteDialogOpen = ref(false);
const pendingDeleteProviderId = ref("");

function syncProviderDeleteDialog() {
  const d = providerDeleteDialogRef.value;
  if (!d) return;
  if (providerDeleteDialogOpen.value) {
    if (!d.open) d.showModal();
  } else if (d.open) d.close();
}

watch(providerDeleteDialogOpen, syncProviderDeleteDialog);
watch(providerDeleteDialogRef, syncProviderDeleteDialog);

const providerPresetDialogRef = ref<HTMLDialogElement | null>(null);
const providerPresetDialogOpen = ref(false);
const providerPresetQuery = ref("");
const providerPresetSearchInput = ref<HTMLInputElement | null>(null);
const providerPresetKindOrder: ProviderPresetKind[] = ["vendor", "relay", "local", "remote"];
const providerPresetKindLabelKeys: Record<ProviderPresetKind, string> = {
  vendor: "config.api.providerPresetGroupVendor",
  relay: "config.api.providerPresetGroupRelay",
  local: "config.api.providerPresetGroupLocal",
  remote: "config.api.providerPresetGroupRemote",
};
const filteredProviderPresetGroups = computed(() => {
  const query = providerPresetQuery.value.trim().toLowerCase();
  const matches = (preset: ProviderPreset) => {
    if (!query) return true;
    const fields = [preset.name, preset.id, preset.baseUrl, preset.note || "", ...(preset.aliases || [])];
    return fields.some((field) => field.toLowerCase().includes(query));
  };
  const matched = PROVIDER_PRESETS.filter(matches);
  return providerPresetKindOrder
    .map((kind) => ({
      kind,
      label: t(providerPresetKindLabelKeys[kind]),
      items: matched.filter((preset) => preset.kind === kind),
    }))
    .filter((group) => group.items.length > 0);
});

function iconUrlByKey(icon: string): string {
  return icon ? (providerPresetIconInfo(icon)?.url || "") : "";
}

function iconIsMaskByKey(icon: string): boolean {
  return icon ? (providerPresetIconInfo(icon)?.mask ?? false) : false;
}

function presetIconUrl(preset: ProviderPreset): string {
  return iconUrlByKey(preset.icon);
}

function presetIconIsMask(preset: ProviderPreset): boolean {
  return iconIsMaskByKey(preset.icon);
}

function providerIconKey(provider: ApiProviderConfigItem): string {
  return matchProviderPresetIcon({
    name: provider.name,
    baseUrl: provider.baseUrl,
    requestFormat: provider.requestFormat,
  }) || "";
}

function imageProviderIconKey(provider: ImageGenerationProviderConfigItem): string {
  return matchProviderPresetIcon({
    name: provider.name,
    baseUrl: provider.baseUrl,
    requestFormat: provider.providerType,
  }) || "";
}

function syncProviderPresetDialog() {
  const dialog = providerPresetDialogRef.value;
  if (!dialog) return;
  if (providerPresetDialogOpen.value) {
    if (!dialog.open) dialog.showModal();
  } else if (dialog.open) {
    dialog.close();
  }
}

watch(providerPresetDialogOpen, syncProviderPresetDialog);
watch(providerPresetDialogRef, syncProviderPresetDialog);

function openProviderPresetDialog() {
  providerPresetQuery.value = "";
  providerPresetDialogOpen.value = true;
  void nextTick(() => providerPresetSearchInput.value?.focus());
}

function closeProviderPresetDialog() {
  providerPresetDialogOpen.value = false;
}

function chooseProviderPreset(preset: ProviderPreset | null) {
  providerPresetDialogOpen.value = false;
  void addProvider(preset);
  inDetailMode.value = true;
}
const pendingDeleteProviderName = ref("");
const imageGenerationTabRef = ref<ImageGenerationTabPublicInstance | null>(null);
// 搜索引擎面板只做内容区，脏态与草稿还原由它上报，保存按钮留在 header（与生图同一套分工）。
const searchEnginesPanelRef = ref<{ dirty: boolean; restoreDraft: () => void } | null>(null);
const searchEnginesDirty = computed(() => searchEnginesPanelRef.value?.dirty === true);
// 生图供应商的选中项归页面持有：详情组件挂载晚于卡片点击，靠 ref 事后注入会落空
const selectedImageProviderId = ref("");
const modelCapabilityByModel = ref<Record<string, ModelCapabilityLimits>>({});
// 展开的模型卡令牌列表；进入页面/切换供应商时清空，新增模型时加入
const openModelCardUids = ref<string[]>([]);
const modelSearchQuery = ref("");
const filteredDraftModelGroups = computed(() => {
  const query = modelSearchQuery.value.trim().toLowerCase();
  if (!query) return draftModelGroups.value;
  return draftModelGroups.value.filter((group) => {
    const modelName = modelNameOf(group.primary).toLowerCase();
    const displayName = String(group.primary.displayName || "").toLowerCase();
    return modelName.includes(query) || displayName.includes(query);
  });
});
function setModelCardOpen(uid: string, open: boolean) {
  if (open) {
    if (!openModelCardUids.value.includes(uid)) {
      openModelCardUids.value = [...openModelCardUids.value, uid];
    }
    return;
  }
  openModelCardUids.value = openModelCardUids.value.filter((item) => item !== uid);
}
const resolvedAdapterByModel = ref<Record<string, string>>({});
const adapterResolveRequestSeq = ref(0);
const codexAuthBusy = ref(false);
const codexAuthStatusByProvider = ref<Record<string, CodexAuthStatus>>({});
const codexAuthPollTimer = ref<number | null>(null);
type ModelConnectionResult = { success: boolean; latencyMs?: number; error?: string };
const modelConnectionTesting = ref<Record<string, boolean>>({});
const modelConnectionResult = ref<Record<string, ModelConnectionResult | undefined>>({});
const connectionTestKeyStatus = ref<Record<string, { status: "success" | "failed"; latencyMs?: number; error?: string }>>({});

function reportConnectionStatusToBar(apiKey: string, status: { status: "success" | "failed"; latencyMs?: number; error?: string }) {
  const preview = maskKeyPreview(apiKey);
  const detail = status.status === "success"
    ? t("config.api.testConnectionSuccess", { latency: status.latencyMs })
    : t("config.api.testConnectionFailed", { error: status.error });
  props.setStatusAction(`${preview} ${detail}`, status.status === "success" ? "success" : "error", true);
}

function handleConnectionStatusDotClick(apiKey: string) {
  const key = apiKey.trim();
  if (!key) return;
  const st = connectionTestKeyStatus.value[key];
  if (!st) return;
  reportConnectionStatusToBar(key, st);
}
const capabilityTabs = computed<Array<{ id: ApiTopTab; label: string }>>(() => [
  { id: "text", label: t("config.api.capabilityText") },
  { id: "voice", label: t("config.api.capabilityVoice") },
  { id: "embedding", label: t("config.api.capabilityEmbedding") },
  { id: "rerank", label: t("config.api.capabilityRerank") },
  { id: "imageGeneration", label: t("config.tabs.imageGeneration") },
  { id: "searchEngines", label: t("config.tabs.searchEngines") },
]);
// 本地补充项：genai 无对应 adapter，但项目自身支持（auto=自动探测、codex=本地协议）。
const LOCAL_TEXT_PROTOCOL_OPTIONS: ProtocolOption[] = [
  { value: "auto", label: "Auto" },
  { value: "openai", label: "OpenAI Compatible" },
  { value: "codex", label: "OpenAI Codex" },
  { value: "xai", label: "Grok", loginProvider: "grok" },
];

// genai 清单 id → 前端协议值 映射；未命中（后端 supported=false）的适配器不进入候选。
const GENAI_ADAPTER_TO_PROTOCOL: Record<string, ApiRequestFormat> = {
  openai: "openai",
  openai_resp: "openai_responses",
  deepseek: "deepseek",
  gemini: "gemini",
  anthropic: "anthropic",
  fireworks: "fireworks",
  together: "together",
  groq: "groq",
  kimi: "moonshot",
  moonshot: "moonshot",
  mimo: "mimo",
  minimax: "minimax",
  nebius: "nebius",
  xai: "xai",
  zai: "zai",
  bigmodel: "bigmodel",
  aliyun: "aliyun",
  baidu: "baidu",
  cohere: "cohere",
  ollama: "ollama",
  ollama_cloud: "ollama_cloud",
  vertex: "vertex",
  github_copilot: "github_copilot",
  opencode_go: "opencode_go",
  bedrock_api: "bedrock_api",
};

const GENAI_ADAPTER_LABELS: Record<string, string> = {
  openai: "OpenAI Compatible",
  openai_resp: "OpenAI Responses",
  deepseek: "DeepSeek",
  gemini: "Google Gemini",
  anthropic: "Anthropic",
  fireworks: "Fireworks",
  together: "Together AI",
  groq: "Groq",
  kimi: "Moonshot/Kimi",
  moonshot: "Moonshot/Kimi",
  mimo: "Mimo",
  minimax: "MiniMax",
  nebius: "Nebius",
  xai: "xAI",
  zai: "Zai",
  bigmodel: "BigModel",
  aliyun: "Aliyun",
  baidu: "Baidu",
  cohere: "Cohere",
  ollama: "Ollama",
  ollama_cloud: "Ollama Cloud",
  vertex: "Google Vertex AI",
  github_copilot: "GitHub Copilot",
  opencode_go: "OpenCode Go",
  bedrock_api: "AWS Bedrock API",
};

const localProtocolOptionsByCapability: Record<ApiCapability, ProtocolOption[]> = {
  text: LOCAL_TEXT_PROTOCOL_OPTIONS,
  voice: [
    { value: "openai_stt", label: "OpenAI STT" },
    { value: "mimo_asr", label: "MiMo ASR" },
    { value: "openai_tts", label: "OpenAI TTS" },
  ],
  embedding: [
    { value: "openai_embedding", label: "OpenAI Embedding" },
    { value: "gemini_embedding", label: "Gemini Embedding" },
  ],
  rerank: [
    { value: "openai_rerank", label: "OpenAI Rerank" },
  ],
};

// genai 内置 chat 适配器清单（后端权威源）；未加载时为 null，text 候选仅显示本地项。
const genaiChatAdapters = ref<Array<{ id: string; label: string; supported: boolean }> | null>(null);
const clientUserAgentOptions = ref<ClientUserAgentPreset[]>([]);

function protocolOptionsByCapability(): Record<ApiCapability, ProtocolOption[]> {
  const adapters = genaiChatAdapters.value;
  if (!adapters) return localProtocolOptionsByCapability;
  const seen = new Set(localProtocolOptionsByCapability.text.map((option) => option.value));
  const textFromGenai: ProtocolOption[] = [];
  for (const adapter of adapters) {
    if (!adapter.supported) continue;
    const protocol = GENAI_ADAPTER_TO_PROTOCOL[adapter.id];
    if (!protocol || seen.has(protocol)) continue;
    seen.add(protocol);
    textFromGenai.push({ value: protocol, label: GENAI_ADAPTER_LABELS[adapter.id] || adapter.label });
  }
  return {
    ...localProtocolOptionsByCapability,
    text: [...localProtocolOptionsByCapability.text, ...textFromGenai],
  };
}
const capabilityDefaultProtocol: Record<ApiCapability, ApiRequestFormat> = {
  text: "auto",
  voice: "mimo_asr",
  embedding: "openai_embedding",
  rerank: "openai_rerank",
};

const DEFAULT_BASE_URL_BY_REQUEST_FORMAT: Partial<Record<ApiRequestFormat, string>> = {
  auto: "https://api.openai.com/v1",
  mimo_asr: "https://api.xiaomimimo.com/v1",
  openai_embedding: "https://api.openai.com/v1",
  openai_rerank: "https://api.openai.com/v1",
};
const codexAuthModeOptions: Array<{ value: CodexAuthMode; label: string }> = [
  { value: "read_local", label: t('sidebar.apiCredentialLocal') },
  { value: "managed_oauth", label: t('sidebar.apiCredentialOauth') },
];

const TEXT_REQUEST_FORMATS = new Set<ApiRequestFormat>([
  "auto",
  "openai",
  "deepseek",
  "openai_responses",
  "codex",
  "gemini",
  "anthropic",
  "fireworks",
  "together",
  "groq",
  "mimo",
  "minimax",
  "moonshot",
  "nebius",
  "xai",
  "zai",
  "bigmodel",
  "aliyun",
  "baidu",
  "cohere",
  "ollama",
  "ollama_cloud",
  "vertex",
  "github_copilot",
  "opencode_go",
  "bedrock_api",
]);

function canonicalRequestFormat(format: string): ApiRequestFormat {
  return normalizeApiRequestFormat(format);
}

function isTextRequestFormat(format: string): format is ApiRequestFormat {
  return TEXT_REQUEST_FORMATS.has(canonicalRequestFormat(format));
}

function isProviderDeprecated(provider: ApiProviderConfigItem | null | undefined): boolean {
  return !!provider?.deprecated;
}

function firstActiveModel(provider: ApiProviderConfigItem | null | undefined): ApiModelConfigItem | null {
  if (!provider) return null;
  return (provider.models || []).find((model) => !isModelDeprecated(model)) ?? null;
}

const providerList = computed(() => props.config.apiProviders || []);
const activeProviderList = computed(() => providerList.value.filter((provider) => !isProviderDeprecated(provider)));
// 「正在浏览的 provider」独立于「当前使用的端点」：
// 进入无模型 provider 详情时不能写端点（它是 providerId::modelId 的语义，
// 写空模型 id 会污染真实模型选择），用 browsingProviderId 单独记住用户正在查看的 provider。
// 端点只作为本页 UI 状态：初值取用户当前专家模型，不再回填到 AppConfig。
// expert 在页外变化（聊天里换了模型）时跟进：本地值若还停在上一个 expert 上
// （用户没在本页点过），就同步到新的；用户已在本页点选则以用户选择为准。
const normalizeEndpoint = (value: unknown) => {
  const text = String(value || "");
  return text.includes("::") ? text : "";
};
const selectedEndpointId = ref(normalizeEndpoint(props.config.expertApiConfigId));
watch(
  () => props.config.expertApiConfigId,
  (next, prev) => {
    if (selectedEndpointId.value === normalizeEndpoint(prev)) {
      selectedEndpointId.value = normalizeEndpoint(next);
    }
  },
);
const browsingProviderId = ref("");
const selectedProviderId = computed(() => {
  if (browsingProviderId.value) return browsingProviderId.value;
  const [providerId] = selectedEndpointId.value.split("::");
  return providerId || activeProviderList.value[0]?.id || "";
});

const selectedProvider = computed(() => {
  // 严格匹配「正在浏览/正在使用」的 provider，不再兜底到 activeProviderList[0]：
  // 列表页本就不应有「当前 provider」的概念，兜底会让 currentProviderDirty 在
  // 用户没编辑任何内容时也误判为 dirty。
  if (browsingProviderId.value) {
    const hit = activeProviderList.value.find((provider) => provider.id === browsingProviderId.value);
    if (hit) return hit;
  }
  const [providerId] = selectedEndpointId.value.split("::");
  return activeProviderList.value.find((provider) => provider.id === providerId) ?? null;
});

const draftModelGroups = ref<DraftModelGroup[]>([]);

// ========== 草稿聚合（读取时执行一次，编辑期间不重建） ==========

function syncDerivedUiToSelectedProvider() {
  const cap = selectedCapability.value;
  if (activeTopTab.value !== "imageGeneration" && activeTopTab.value !== cap) {
    activeTopTab.value = cap;
  }
}

function rebuildDraftGroups() {
  const provider = selectedProvider.value;
  // 重建草稿（进入页面/切换供应商）时清空展开态与搜索
  openModelCardUids.value = [];
  modelSearchQuery.value = "";
  draftModelGroups.value = buildDraftGroups(provider);
  syncDerivedUiToSelectedProvider();
  resetConnectionTestState();
}

// ========== 草稿拆分（保存时执行一次，写回 config.models） ==========

function commitDraftGroups() {
  const provider = selectedProvider.value;
  if (!provider) return;
  // 先算草稿拆分结果，确定哪些卡被移除；被移除的活跃卡先标记 deprecated（保留历史，边界 4）
  const draftModels = draftModelsFromGroups(provider, draftModelGroups.value);
  const keptNames = new Set(draftModels.map((model) => modelNameOf(model)));
  const actuallyRemoved: string[] = [];
  for (const model of provider.models || []) {
    if (isModelDeprecated(model)) continue;
    if (!keptNames.has(modelNameOf(model))) {
      model.deprecated = true;
      // 端点按等级派生，删一个模型要清掉它全部等级的引用
      for (const effort of reasoningEffortsForRequestFormat(provider.requestFormat)) {
        actuallyRemoved.push(apiEndpointId(provider.id, modelNameOf(model), effort));
      }
    }
  }
  // 标记后再拆一次，确保 deprecated 卡被保留
  provider.models = draftModelsFromGroups(provider, draftModelGroups.value);
  if (actuallyRemoved.length > 0) {
    clearRemovedApiConfigReferences(actuallyRemoved);
    props.normalizeApiBindingsAction();
  }
}

const activeTopTab = ref<ApiTopTab>("text");
const inDetailMode = ref(false);

const headerTabs = computed<UnderlineTabItem[]>(() =>
  capabilityTabs.value.map((tab) => ({ key: tab.id, label: tab.label })),
);

const headerTab = computed(() => activeTopTab.value);

function onHeaderTabChange(key: string) {
  const tab = capabilityTabs.value.find((item) => item.id === key);
  if (tab) void switchCapabilityTab(tab.id);
}

const selectedCapability = computed<ApiCapability>(() => {
  if (activeTopTab.value !== "imageGeneration") {
    return activeTopTab.value as ApiCapability;
  }
  return capabilityFromRequestFormat(selectedProvider.value?.requestFormat || "openai");
});

function enterProvider(id: string) {
  selectProvider(id);
  inDetailMode.value = true;
}

async function backToList() {
  if (activeTopTab.value === "imageGeneration") {
    if (imageToolbarDirty.value) {
      const allow = await unsavedGuard.confirmLeaveIfDirty({
        canSaveAndLeave: true,
        onSave: async () => {
          return await saveImageProviderConfig();
        },
      });
      if (!allow) return;
      restoreImageProviderConfig();
    }
    inDetailMode.value = false;
    return;
  }
  if (currentProviderDirty.value) {
    const allow = await unsavedGuard.confirmLeaveIfDirty({
      canSaveAndLeave: true,
      onSave: async () => {
        return await handleSaveApiConfig();
      },
    });
    if (!allow) return;
    revertUnsavedConfigIfNeeded();
  }
  browsingProviderId.value = "";
  inDetailMode.value = false;
}

function enterImageProvider(id: string) {
  selectedImageProviderId.value = id;
  inDetailMode.value = true;
}

function onAddProviderClick() {
  if (activeTopTab.value === "imageGeneration") {
    addImageProvider();
    inDetailMode.value = true;
    return;
  }
  openProviderPresetDialog();
}

function isProviderDirty(provider: ApiProviderConfigItem): boolean {
  return provider.id === selectedProvider.value?.id ? currentProviderDirty.value : false;
}

const currentDetailTitle = computed(() => {
  if (activeTopTab.value === "imageGeneration") {
    const fromToolbar = imageGenerationTabRef.value?.toolbarState.providers.find((p) => p.id === imageToolbarSelectedProviderId.value)?.label;
    if (fromToolbar) return fromToolbar;
    const direct = (props.config.imageProviders || []).find((p) => p.id === selectedImageProviderId.value);
    return direct ? (direct.name || direct.id) : "";
  }
  return selectedProvider.value?.name || selectedProvider.value?.id || "";
});

const isCurrentDetailDirty = computed(() => {
  if (activeTopTab.value === "imageGeneration") return imageToolbarDirty.value;
  return currentProviderDirty.value;
});

const apiBreadcrumb = computed<SettingsBreadcrumbItem[]>(() => {
  if (!inDetailMode.value) return [{ label: t("config.tabs.api") }];
  return [
    { label: t("config.tabs.api"), title: t("config.api.backToList"), onClick: backToList },
    {
      label: currentDetailTitle.value || t("config.tabs.api"),
      badge: isCurrentDetailDirty.value ? t("config.api.unsaved") : undefined,
    },
  ];
});

const emptyImageToolbarState: ImageGenerationToolbarState = {
  providers: [],
  selectedProviderId: "",
  dirty: false,
  saving: false,
  removeDisabled: true,
  restoreDisabled: true,
  saveDisabled: true,
};
const imageToolbarState = computed<ImageGenerationToolbarState>(() => imageGenerationTabRef.value?.toolbarState ?? emptyImageToolbarState);
const imageToolbarProviderOptions = computed(() => imageToolbarState.value.providers);
const imageToolbarSelectedProviderId = computed(() => imageToolbarState.value.selectedProviderId);
const imageToolbarDirty = computed(() => imageToolbarState.value.dirty);
const imageToolbarSaving = computed(() => imageToolbarState.value.saving);
const imageToolbarRemoveDisabled = computed(() => imageToolbarState.value.removeDisabled);
const imageToolbarRestoreDisabled = computed(() => imageToolbarState.value.restoreDisabled);
const imageToolbarSaveDisabled = computed(() => imageToolbarState.value.saveDisabled);
const imageToolbarSaveTitle = computed(() => (
  props.savingConfig
    ? t("config.api.saving")
    : imageToolbarDirty.value
      ? t("common.save")
      : t("common.saved")
));
const scopedProviderList = computed(() =>
  activeProviderList.value.filter((provider) => capabilityFromRequestFormat(provider.requestFormat) === selectedCapability.value),
);

const filteredScopedProviders = computed(() => scopedProviderList.value);

const filteredImageProviders = computed(() => props.config.imageProviders || []);

const providerToolbarOptions = computed<ProviderToolbarOption[]>(() => scopedProviderList.value.map((provider) => ({
  id: provider.id,
  label: `${provider.name || provider.id}（${provider.requestFormat}）`,
})));
const protocolOptions = computed(() =>
  protocolOptionsByCapability()[selectedCapability.value].map((option) =>
    option.value === "auto"
      ? { ...option, label: t("config.api.protocolAuto") }
      : option,
  ),
);

const selectedProtocol = computed<ApiRequestFormat>(() => canonicalRequestFormat(selectedProvider.value?.requestFormat || "openai"));
const selectedProviderIsCodex = computed(() => selectedProtocol.value === "codex");
const selectedProviderIsGrok = computed(() => selectedProvider.value?.loginProvider === "grok");
const providerTemplateValues = computed<Record<string, unknown>>({
  get: () => {
    const provider = selectedProvider.value;
    if (!provider) return {};
    return {
      name: provider.name,
      requestFormat: provider.requestFormat,
      baseUrl: provider.baseUrl,
      clientUserAgent: provider.clientUserAgent || "",
    };
  },
  set: (values) => {
    const provider = selectedProvider.value;
    if (!provider) return;
    if (typeof values.name === "string") provider.name = values.name;
    if (typeof values.clientUserAgent === "string") {
      provider.clientUserAgent = values.clientUserAgent.trim() || null;
    }
    if (typeof values.baseUrl === "string") {
      provider.baseUrl = values.baseUrl;
      // 地址是用户显式编辑，失焦或切换后按需拉取元数据，不再逐字监听
      scheduleMetadataSyncForAllGroups();
    }
    if (typeof values.requestFormat === "string" && values.requestFormat !== provider.requestFormat) {
      provider.requestFormat = values.requestFormat as ApiRequestFormat;
      const selectedProtocol = protocolOptions.value.find((item) => item.value === provider.requestFormat);
      if (selectedProtocol?.loginProvider === "grok") {
        seedGrokProvider(provider);
        rebuildDraftGroups();
        syncDerivedUiToSelectedProvider();
        scheduleMetadataSyncForAllGroups();
        void refreshResolvedAdaptersForSelectedProvider();
      } else {
        provider.loginProvider = "";
        if (provider.requestFormat === "codex") {
          void refreshCodexAuthStatus(provider);
        } else {
          stopCodexAuthPolling();
          // 切回非 codex 不自动缩回已展开的档位，保留用户意图
        }
        // 协议是用户显式选择，直接同步衍生 UI，不靠 watch
        syncDerivedUiToSelectedProvider();
        scheduleMetadataSyncForAllGroups();
        void refreshResolvedAdaptersForSelectedProvider();
      }
    }
  },
});
const providerTemplateGroups = computed<ConfigTemplateGroup[]>(() => {
  const provider = selectedProvider.value;
  if (!provider) return [];
  const rows: ConfigTemplateGroup["rows"] = [
    {
      items: [{
        key: "name",
        label: t("config.api.configName"),
        type: "text",
        placeholder: t("config.api.providerNamePlaceholder"),
      }],
    },
    {
      items: [{
        key: "requestFormat",
        label: t("config.api.requestFormat"),
        type: "select",
        options: protocolOptions.value.map((item) => ({ value: item.value, label: item.label })),
      }],
    },
    {
      items: [{
        key: "clientUserAgent",
        label: t("config.api.clientUserAgent"),
        type: "select",
        options: [
          { value: "", label: t("config.api.clientUserAgentDefault") },
          ...clientUserAgentOptions.value.map((preset) => ({ value: preset.id, label: preset.name })),
        ],
      }],
    },
  ];
  if (!selectedProviderIsCodex.value && !selectedProviderIsGrok.value) {
    rows.push({
      items: [{
        key: "baseUrl",
        label: t("config.api.baseUrl"),
        type: "text",
        placeholder: props.baseUrlReference,
      }],
    });
    rows.push({ key: "allow-concurrent", items: [] });
  }
  return [{ title: t("config.api.providerSettings"), rows }];
});
const currentCodexAuthStatus = computed(() => {
  const providerId = String(selectedProvider.value?.id || "").trim();
  return providerId ? codexAuthStatusByProvider.value[providerId] ?? null : null;
});

const providerModelOptions = computed(() => {
  const provider = selectedProvider.value;
  if (!provider) return [];
  const cached = Array.isArray(provider.cachedModelOptions) ? provider.cachedModelOptions : [];
  return Array.from(new Set([...props.modelOptions, ...cached].map((item) => String(item || "").trim()).filter(Boolean)));
});

const savedProviderMap = computed(() => {
  const raw = String(props.lastSavedConfigJson || "").trim();
  if (!raw) return new Map<string, ApiProviderConfigItem>();
  try {
    const parsed = JSON.parse(raw) as { apiProviders?: ApiProviderConfigItem[] };
    // 深拷贝 saved 原样——不要用 cloneProvider 那种「列字段重建」，
    // 否则会把 saved 里的 deprecated/codex* 字段剥成 undefined，下游比对永远脏。
    return new Map(
      (Array.isArray(parsed.apiProviders) ? parsed.apiProviders : [])
        .map((provider) => [String(provider.id || "").trim(), JSON.parse(JSON.stringify(provider)) as ApiProviderConfigItem] as const)
        .filter(([id]) => !!id),
    );
  } catch {
    return new Map<string, ApiProviderConfigItem>();
  }
});
function cloneDraftGroupsForDirty(): DraftModelGroup[] {
  return draftModelGroups.value.map((group) => ({
    uid: group.uid,
    primary: { ...group.primary, reasoningEfforts: [...(group.primary.reasoningEfforts ?? [])] },
  }));
}

/**
 * 当前供应商的「已保存基线 / 当前草稿」对比对。
 * 脏判定与 dev 明细清单共用同一对对象，避免两套口径算出不同结论。
 * 返回 null：当前没有供应商，或该供应商还没有已保存基线（新增）。
 */
function resolveProviderComparePair(): { saved: unknown; current: unknown } | null {
  const provider = selectedProvider.value;
  if (!provider) return null;
  const savedProvider = savedProviderMap.value.get(String(provider.id || "").trim());
  if (!savedProvider) return null;
  // 纯预览：不产生副作用
  const draftView = {
    ...provider,
    models: draftModelsFromGroups(provider, cloneDraftGroupsForDirty()),
  };
  return {
    saved: normalizeProviderForCompare(savedProvider),
    current: normalizeProviderForCompare(draftView),
  };
}

const currentProviderDirty = computed(() => {
  if (!selectedProvider.value) return false;
  const pair = resolveProviderComparePair();
  // 没有已保存基线 = 新增供应商，视为有改动
  if (!pair) return true;
  return JSON.stringify(pair.current) !== JSON.stringify(pair.saved);
});

function isGoogleModelAdapter(adapter: string | undefined): boolean {
  return String(adapter || "").trim().toLowerCase() === "gemini";
}

function isOpenaiModelAdapter(adapter: string | undefined): boolean {
  const normalized = String(adapter || "").trim().toLowerCase().replace(/[\s_-]/g, "");
  return normalized === "openai" || normalized === "openairesp" || normalized === "openairesponses";
}

function isDeepSeekModelAdapter(adapter: string | undefined): boolean {
  return String(adapter || "").trim().toLowerCase() === "deepseek";
}

function resolveAdapterLabelForModelName(modelName: string): Promise<string> {
  return invokeTauri<string>("resolve_model_adapter_kind", {
    modelName,
    baseUrl: selectedProvider.value?.baseUrl || "",
    requestFormat: selectedProtocol.value,
  });
}

async function refreshResolvedAdaptersForSelectedProvider() {
  const provider = selectedProvider.value;
  if (!provider || selectedProtocol.value !== "auto") {
    adapterResolveRequestSeq.value += 1;
    return;
  }
  const requestSeq = ++adapterResolveRequestSeq.value;
  const models = draftModelGroups.value.map((group) => group.primary);
  const pairs = await Promise.all(models.map(async (model) => {
    const modelName = String(model.model || "").trim();
    if (!modelName) return ["", ""] as const;
    try {
      const adapter = await resolveAdapterLabelForModelName(modelName);
      return [modelName, adapter] as const;
    } catch (error) {
      console.warn("[API] 匹配模型协议失败:", { modelName, error });
      return [modelName, ""] as const;
    }
  }));
  if (requestSeq !== adapterResolveRequestSeq.value || selectedProtocol.value !== "auto") return;
  resolvedAdapterByModel.value = {
    ...resolvedAdapterByModel.value,
    ...Object.fromEntries(pairs.filter(([name]) => !!name)),
  };
}

function reasoningCapability(group: DraftModelGroup): ModelCapabilityLimits | undefined {
  return modelCapabilityByModel.value[modelNameOf(group.primary)];
}

function modelDocumentationUrl(group: DraftModelGroup): string {
  const capability = reasoningCapability(group);
  if (capability?.metadataFound === false) return "";
  return String(capability?.documentationUrl || "").trim();
}

async function openModelDocumentation(group: DraftModelGroup) {
  const url = modelDocumentationUrl(group);
  if (!url) return;
  try {
    await openTransportExternalUrl(url);
  } catch (error) {
    console.warn("[API] 打开模型文档失败:", error);
  }
}

function capabilityFromRequestFormat(format: ApiRequestFormat | string): ApiCapability {
  const normalized = String(format || "").trim().toLowerCase();
  if (normalized === "openai_stt" || normalized === "mimo_asr" || normalized === "openai_tts" || normalized === "stt" || normalized === "tts") {
    return "voice";
  }
  if (normalized === "openai_rerank" || normalized === "rerank") {
    return "rerank";
  }
  if (normalized === "openai_embedding" || normalized === "gemini_embedding" || normalized === "embedding") {
    return "embedding";
  }
  if (isTextRequestFormat(normalized)) {
    return "text";
  }
  return "text";
}

/**
 * 只有文本能力才有「上下文窗口」这个参数：嵌入/重排/语音/图像的能力卡片不显示它，
 * 所以草稿不要算它、不要夹它，比对时也不该看它——否则打开详情什么都不改就会判脏。
 */
function selectedCapabilityHasContextWindow(): boolean {
  return capabilityHasContextWindow(selectedCapability.value);
}

function decodeProviderConcurrentLimit(provider: ApiProviderConfigItem): number {
  const raw = Number(provider.maxConcurrentRequests ?? 0);
  if (!Number.isFinite(raw) || raw <= 0) {
    return 0;
  }
  return Math.min(16, Math.max(1, Math.round(raw)));
}

function encodeProviderConcurrentLimit(provider: ApiProviderConfigItem, value: string | number) {
  const parsed = Math.round(Number(value ?? 0));
  const limit = Number.isFinite(parsed) ? Math.min(16, Math.max(0, parsed)) : 0;
  provider.allowConcurrentRequests = true;
  provider.maxConcurrentRequests = limit === 0 ? null : limit;
}

function providerConcurrentLimit(provider: ApiProviderConfigItem): number {
  return decodeProviderConcurrentLimit(provider);
}

function providerConcurrentLimitLabel(provider: ApiProviderConfigItem): string {
  const value = decodeProviderConcurrentLimit(provider);
  if (value === 0) return t("config.api.concurrentUnlimited");
  if (value === 1) return t("config.api.concurrentSerial");
  return String(value);
}

function updateProviderConcurrentLimit(provider: ApiProviderConfigItem, value: string | number) {
  encodeProviderConcurrentLimit(provider, value);
}

function normalizeProviderForCompare(provider: ApiProviderConfigItem) {
  // 非文本能力没有上下文窗口：历史数据里可能残留该字段，比对时一律不看，
  // 否则草稿不带它、已保存带着它，打开详情什么都不改也会判脏。
  const keepContextWindow = capabilityHasContextWindow(capabilityFromRequestFormat(provider.requestFormat));
  return {
    id: String(provider.id || "").trim(),
    name: String(provider.name || "").trim(),
    deprecated: !!provider.deprecated,
    requestFormat: normalizeApiRequestFormat(provider.requestFormat),
    allowConcurrentRequests: !!provider.allowConcurrentRequests,
    maxConcurrentRequests: provider.maxConcurrentRequests ?? null,
    enableText: !!provider.enableText,
    enableImage: !!provider.enableImage,
    enableAudio: !!provider.enableAudio,
    enableVideo: !!provider.enableVideo,
    enableTools: provider.enableTools !== false,
    baseUrl: String(provider.baseUrl || "").trim(),
    codexAuthMode: (String(provider.codexAuthMode || DEFAULT_CODEX_AUTH_MODE).trim() || DEFAULT_CODEX_AUTH_MODE) as CodexAuthMode,
    codexLocalAuthPath: String(provider.codexLocalAuthPath || DEFAULT_CODEX_LOCAL_AUTH_PATH).trim() || DEFAULT_CODEX_LOCAL_AUTH_PATH,
    codexCustomUrl: String(provider.codexCustomUrl || "").trim() || undefined,
    codexCustomApiKey: String(provider.codexCustomApiKey || "").trim() || undefined,
    codexOriginator: String(provider.codexOriginator || DEFAULT_CODEX_ORIGINATOR).trim() || DEFAULT_CODEX_ORIGINATOR,
    codexResidencyRequirement: String(provider.codexResidencyRequirement || "").trim() || undefined,
    apiKeys: Array.isArray(provider.apiKeys) ? provider.apiKeys.map((value) => String(value || "")) : [],
    // cachedModelOptions 属运行态模型列表缓存，不写盘，也不参与脏状态比对
    models: Array.isArray(provider.models)
        ? provider.models.map((model) => ({
          model: String(model.model || "").trim(),
          displayName: String(model.displayName || "").trim(),
          deprecated: !!model.deprecated,
          enableImage: !!model.enableImage,
          enableAudio: !!model.enableAudio,
          enableVideo: !!model.enableVideo,
          enableTools: model.enableTools !== false,
          reasoningEfforts: reasoningEffortsForRequestFormat(provider.requestFormat),
          temperature: Number(model.temperature ?? 1),
          customTemperatureEnabled: !!model.customTemperatureEnabled,
          ...(keepContextWindow ? { contextWindowTokens: Math.round(Number(model.contextWindowTokens ?? AUTO_CONTEXT_WINDOW_TOKENS)) } : {}),
          customMaxOutputTokensEnabled: !!model.customMaxOutputTokensEnabled,
          maxOutputTokens: Number(model.maxOutputTokens ?? 4096),
        }))
        : [],
    failureRetryCount: Math.max(0, Math.round(Number(provider.failureRetryCount ?? 5))),
    clientUserAgent: String(provider.clientUserAgent || "").trim() || null,
  };
}

function buildProviderSeed() {
  // 同一毫秒内连续新增多个供应商 / 模型时会拿到同一个 id，写盘按 id 对齐会把几条塌成一条
  return nextApiIdSeed();
}

function stopCodexAuthPolling() {
  if (codexAuthPollTimer.value !== null) {
    window.clearInterval(codexAuthPollTimer.value);
    codexAuthPollTimer.value = null;
  }
}

function applyProtocolDefaults(provider: ApiProviderConfigItem) {
  provider.requestFormat = normalizeApiRequestFormat(provider.requestFormat);
  const isCodex = provider.requestFormat === "codex";
  const isAnthropic = provider.requestFormat === "anthropic";
  if (isCodex) {
    provider.baseUrl = DEFAULT_CODEX_BASE_URL;
    provider.codexAuthMode = (String(provider.codexAuthMode || DEFAULT_CODEX_AUTH_MODE).trim() || DEFAULT_CODEX_AUTH_MODE) as CodexAuthMode;
    provider.codexLocalAuthPath = String(provider.codexLocalAuthPath || DEFAULT_CODEX_LOCAL_AUTH_PATH).trim() || DEFAULT_CODEX_LOCAL_AUTH_PATH;
    provider.apiKeys = [];
    for (const group of draftModelGroups.value) {
      group.primary.temperature = 1;
      group.primary.customTemperatureEnabled = false;
      group.primary.contextWindowTokens = AUTO_CONTEXT_WINDOW_TOKENS;
      group.primary.customMaxOutputTokensEnabled = false;
      group.primary.maxOutputTokens = 4096;
    }
    return;
  }
  if (!Array.isArray(provider.apiKeys) || provider.apiKeys.length === 0) {
    provider.apiKeys = [""];
  }
  for (const group of draftModelGroups.value) {
    group.primary.customMaxOutputTokensEnabled = isAnthropic ? true : !!group.primary.customMaxOutputTokensEnabled;
    group.primary.maxOutputTokens = isAnthropic && Number(group.primary.maxOutputTokens ?? 4096) === 4096
      ? 128000
      : Number(group.primary.maxOutputTokens ?? 4096);
  }
}

function handleCustomMaxOutputTokensToggle(group: DraftModelGroup) {
  const modelCard = group.primary;
  if (!modelCard.customMaxOutputTokensEnabled) return;
  const provider = selectedProvider.value;
  const currentValue = Number(modelCard.maxOutputTokens ?? 4096);
  if (provider?.requestFormat === "anthropic") {
    if (!Number.isFinite(currentValue) || currentValue === 4096) {
      modelCard.maxOutputTokens = 128000;
    }
    return;
  }
  if (!Number.isFinite(currentValue) || currentValue < 8192) {
    modelCard.maxOutputTokens = 8192;
  }
}

function normalizeProviderRequestFormats() {
  for (const provider of providerList.value) {
    const normalized = normalizeApiRequestFormat(provider.requestFormat);
    if (provider.requestFormat !== normalized) {
      provider.requestFormat = normalized;
    }
  }
}

const GROK_OAUTH_BASE_URL = "https://cli-chat-proxy.grok.com/v1";
const GROK_DEFAULT_MODEL = "grok-4.7";
const GROK_DEFAULT_CONTEXT_TOKENS = 500_000;

function seedGrokProvider(provider: ApiProviderConfigItem) {
  provider.loginProvider = "grok";
  provider.requestFormat = "xai";
  if (!provider.baseUrl || provider.baseUrl.includes("api.openai.com")) {
    provider.baseUrl = GROK_OAUTH_BASE_URL;
  }
  const meaningful = (provider.models || []).filter((model) => {
    const name = String(model.model || "").trim();
    return name && name !== "gpt-4o-mini";
  });
  if (meaningful.length > 0) return;
  const model = createModel(GROK_DEFAULT_MODEL);
  model.contextWindowTokens = GROK_DEFAULT_CONTEXT_TOKENS;
  model.enableImage = true;
  provider.models = [model];
  provider.apiKeys = [];
}

function createModel(name = ""): ApiModelConfigItem {
  return {
    model: name,
    enableImage: false,
    enableAudio: false,
    enableVideo: false,
    enableTools: true,
    reasoningEfforts: ["medium"],
    temperature: 1,
    customTemperatureEnabled: false,
    // 数据模型要求这个字段必填，所以留一个占位值；
    // 非文本能力在比对与计算时都不看它（见 capabilityHasContextWindow）。
    contextWindowTokens: AUTO_CONTEXT_WINDOW_TOKENS,
    customMaxOutputTokensEnabled: false,
    maxOutputTokens: 4096,
  };
}

function providerPresetRequestFormat(preset: ProviderPreset, capability: ApiCapability): ApiRequestFormat {
  if (preset.requestFormat === "codex") return "codex";
  if (capability === "text") return normalizeApiRequestFormat(preset.requestFormat);
  if (capability === "embedding") {
    if (preset.requestFormat === "openai_embedding" || preset.requestFormat === "gemini_embedding") return preset.requestFormat;
    return preset.requestFormat === "gemini" ? "gemini_embedding" : "openai_embedding";
  }
  if (capability === "rerank") return "openai_rerank";
  return preset.requestFormat === "mimo" ? "mimo_asr" : "openai_stt";
}

function createProvider(seed: string, capability: ApiCapability = selectedCapability.value, preset: ProviderPreset | null = null): ApiProviderConfigItem {
  const requestFormat = preset ? providerPresetRequestFormat(preset, capability) : capabilityDefaultProtocol[capability];
  const isCodex = requestFormat === "codex";
  const effectiveCapability = capabilityFromRequestFormat(requestFormat);
  return {
    id: `api-provider-${seed}`,
    name: preset?.name || `API Provider ${providerList.value.length + 1}`,
    deprecated: false,
    requestFormat,
    allowConcurrentRequests: true,
    maxConcurrentRequests: null,
    enableText: effectiveCapability === "text",
    enableImage: false,
    enableAudio: effectiveCapability === "voice",
    enableVideo: false,
    enableTools: effectiveCapability === "text",
    baseUrl: preset?.baseUrl || DEFAULT_BASE_URL_BY_REQUEST_FORMAT[requestFormat] || (isCodex ? DEFAULT_CODEX_BASE_URL : "https://api.openai.com/v1"),
    loginProvider: "",
    codexAuthMode: DEFAULT_CODEX_AUTH_MODE,
    codexLocalAuthPath: DEFAULT_CODEX_LOCAL_AUTH_PATH,
    codexCustomUrl: "",
    codexCustomApiKey: "",
    codexOriginator: DEFAULT_CODEX_ORIGINATOR,
    codexResidencyRequirement: undefined,
    apiKeys: isCodex ? [] : [""],
    keyCursor: 0,
    cachedModelOptions: [],
    models: [],
    failureRetryCount: 5,
    clientUserAgent: null,
  };
}

async function selectProvider(providerId: string) {
  if (providerId === selectedProvider.value?.id) return;
  if (currentProviderDirty.value) {
    const allow = await unsavedGuard.confirmLeaveIfDirty({
      canSaveAndLeave: true,
      onSave: async () => {
        return await handleSaveApiConfig();
      },
    });
    if (!allow) return;
    revertUnsavedConfigIfNeeded();
  }
  const provider = providerList.value.find((item) => item.id === providerId);
  if (!provider) return;
  const model = firstActiveModel(provider);
  if (model) {
    // 有可用模型时同步更新当前端点（端点只表示「当前用哪个模型」）
    selectedEndpointId.value = `${provider.id}::${modelNameOf(model)}`;
  }
  // 「正在浏览谁」一律记在 browsingProviderId 上，有没有模型都记：
  // 若只靠端点段记，保存时 expert 变动会改写端点，选中项就跟着跳到别的供应商。
  // 无模型 provider 本来就不能写端点（会污染真实模型选择）。
  browsingProviderId.value = provider.id;
}

function addImageProvider() {
  const seed = nextApiIdSeed();
  const codexProvider = (props.config.apiProviders || []).find((p) => p.requestFormat === "codex" && !p.deprecated);
  const provider = appendImageGenerationProvider(props.config, "openai", seed, codexProvider?.id);
  selectedImageProviderId.value = provider.id;
  return provider;
}

async function removeImageProvider() {
  const removed = await imageGenerationTabRef.value?.removeSelectedProvider();
  if (removed) {
    inDetailMode.value = false;
  }
}

function restoreImageProviderConfig() {
  imageGenerationTabRef.value?.restoreImageConfig();
}

async function saveImageProviderConfig(): Promise<boolean> {
  return (await imageGenerationTabRef.value?.saveImageConfig()) ?? false;
}

function selectModelCard(target: string | DraftModelGroup) {
  const provider = selectedProvider.value;
  if (!provider) return;
  const modelName = typeof target === "string" ? target.trim() : modelNameOf(target.primary);
  if (!modelName) {
    selectedEndpointId.value = "";
    browsingProviderId.value = provider.id;
    return;
  }
  // 详情内切模型只改端点，不动「正在浏览谁」
  selectedEndpointId.value = `${provider.id}::${modelName}`;
}

async function addProvider(preset: ProviderPreset | null = null) {
  const seed = buildProviderSeed();
  const provider = createProvider(seed, selectedCapability.value, preset);
  props.config.apiProviders.push(provider);
  // 新建供应商没有模型，没有端点可写；只标记「正在浏览」，不改动当前选中端点。
  browsingProviderId.value = provider.id;
}

function firstActiveApiConfigIdExcluding(excludedIds: Set<string>): string {
  for (const provider of props.config.apiProviders || []) {
    if (provider.deprecated) continue;
    for (const model of provider.models || []) {
      if (model.deprecated) continue;
      const providerId = String(provider.id || "").trim();
      const modelName = modelNameOf(model);
      const endpointId = providerId && modelName ? `${providerId}::${modelName}` : "";
      if (endpointId && !excludedIds.has(endpointId)) return endpointId;
    }
  }
  return "";
}

function clearRemovedApiConfigReferences(removedIds: string[]) {
  const removedSet = new Set(removedIds.map((id) => String(id || "").trim()).filter(Boolean));
  if (removedSet.size === 0) return;
  if (removedSet.has(String(props.config.expertApiConfigId || "").trim())) {
    props.config.expertApiConfigId = "";
  }
  if (removedSet.has(String(props.config.sttApiConfigId || "").trim())) {
    props.config.sttApiConfigId = undefined;
    props.config.sttAutoSend = false;
  }
  if (removedSet.has(String(props.config.visionApiConfigId || "").trim())) {
    props.config.visionApiConfigId = undefined;
  }
  if (removedSet.has(String(props.config.toolReviewApiConfigId || "").trim())) {
    props.config.toolReviewApiConfigId = undefined;
  }
  // selectedEndpointId 记的是「供应商::模型名」，removedSet 是端点级（带等级），按前缀比对
  const selectedForRemoval = String(selectedEndpointId.value || "").trim();
  if (selectedForRemoval && [...removedSet].some((id) => id.startsWith(`${selectedForRemoval}::`))) {
    selectedEndpointId.value = firstActiveApiConfigIdExcluding(removedSet);
  }
}

function removeProvider(providerId: string) {
  if (scopedProviderList.value.length <= 1) return;
  const provider = props.config.apiProviders.find((item) => item.id === providerId);
  pendingDeleteProviderId.value = providerId;
  pendingDeleteProviderName.value = String(provider?.name || provider?.id || "").trim() || t("config.api.currentProvider");
  providerDeleteDialogOpen.value = true;
}

function closeDeleteProviderDialog() {
  providerDeleteDialogOpen.value = false;
  pendingDeleteProviderId.value = "";
  pendingDeleteProviderName.value = "";
}

async function confirmDeleteProvider() {
  const providerId = String(pendingDeleteProviderId.value || "").trim();
  if (!providerId) {
    closeDeleteProviderDialog();
    return;
  }
  const idx = props.config.apiProviders.findIndex((provider) => provider.id === providerId);
  if (idx < 0) {
    closeDeleteProviderDialog();
    return;
  }
  const target = props.config.apiProviders[idx];
  const removedIds = (target.models || [])
    .map((model) => {
      const modelKey = modelNameOf(model);
      return providerId && modelKey ? `${providerId}::${modelKey}` : "";
    })
    .filter(Boolean);
  target.deprecated = true;
  target.models = (target.models || []).map((model) => ({ ...model, deprecated: true }));
  clearRemovedApiConfigReferences(removedIds);
  props.normalizeApiBindingsAction();
  const fallbackProvider = scopedProviderList.value.find((provider) => provider.id !== providerId) ?? activeProviderList.value.find((provider) => provider.id !== providerId) ?? null;
  const fallbackModel = firstActiveModel(fallbackProvider);
  if (fallbackProvider && fallbackModel) {
    selectedEndpointId.value = `${fallbackProvider.id}::${modelNameOf(fallbackModel)}`;
  } else {
    selectedEndpointId.value = "";
  }
  closeDeleteProviderDialog();
  inDetailMode.value = false;
  await Promise.resolve(props.saveApiConfigAction());
}

async function switchCapabilityTab(capability: ApiTopTab) {
  if (currentProviderDirty.value) {
    const allow = await unsavedGuard.confirmLeaveIfDirty({
      canSaveAndLeave: true,
      onSave: async () => {
        return await handleSaveApiConfig();
      },
    });
    if (!allow) return;
    revertUnsavedConfigIfNeeded();
  }
  activeTopTab.value = capability;
  if (capability === "imageGeneration" || capability === "searchEngines") {
    return;
  }
  const nextProvider = activeProviderList.value.find((provider) => capabilityFromRequestFormat(provider.requestFormat) === capability);
  if (nextProvider) {
    void selectProvider(nextProvider.id);
  }
}

function revertUnsavedConfigIfNeeded() {
  // 放弃修改：复用现成的 restoreLastSavedConfigSnapshot（applyLoadedConfig 路径），
  // 它用同一份 normalize 口径把整份 config 写回 saved 快照——不要在这里另写
  // 一套逐字段 clone，口径对不齐会留脏。
  const browsingId = String(browsingProviderId.value || "").trim();
  props.restoreApiConfigAction();
  // 还原后「正在浏览的 provider」可能已被移除：只有仍存在于活跃列表时才保留，
  // 否则清掉。无条件清空会让「删光模型后放弃修改」停在详情页却解析不出 provider，
  // 详情区整块渲染为空。
  if (!browsingId || !activeProviderList.value.some((provider) => provider.id === browsingId)) {
    browsingProviderId.value = "";
  }
  // config 已还原，草稿需要跟随重建，避免残留旧草稿。
  rebuildDraftGroups();
}

function updateSelectedApiKeys(apiKeys: string[]) {
  const provider = selectedProvider.value;
  if (!provider) return;
  provider.apiKeys = apiKeys;
}

function addModelCard() {
  const provider = selectedProvider.value;
  if (!provider) return;
  const seed = buildProviderSeed();
  const model = createModel("");
  if (provider.requestFormat === "codex") {
    model.model = "gpt-5.5";
  }
  const group: DraftModelGroup = {
    uid: createDraftGroupUid(),
    primary: model,
  };
  openModelCardUids.value = [...openModelCardUids.value, group.uid];
  modelSearchQuery.value = "";
  draftModelGroups.value.unshift(group);
  if (modelNameOf(model)) {
    selectedEndpointId.value = `${provider.id}::${modelNameOf(model)}`;
  }
}

const fetchingAllModels = ref(false);

/** 获取并设置全部模型：用拉回来的模型名清空当前草稿里的模型卡并逐条重建。 */
function applyAllFetchedModels(modelNames: string[]) {
  const provider = selectedProvider.value;
  if (!provider) return;
  const names = Array.from(new Set(modelNames.map((name) => String(name || "").trim()).filter(Boolean)));
  if (names.length === 0) {
    props.setStatusAction(t("status.modelListEmpty"), "error");
    return;
  }
  openModelCardUids.value = [];
  modelSearchQuery.value = "";
  draftModelGroups.value = names.map((name) => ({
    uid: createDraftGroupUid(),
    primary: createModel(name),
  }));
  applyProtocolDefaults(provider);
  const firstModelName = modelNameOf(draftModelGroups.value[0]?.primary);
  if (firstModelName) {
    selectedEndpointId.value = `${provider.id}::${firstModelName}`;
  }
  resetConnectionTestState();
  props.setStatusAction(t("status.modelListAppliedAll", { count: names.length }), "success");
}

function fetchAndSetAllModels() {
  const provider = selectedProvider.value;
  if (!provider || fetchingAllModels.value) return;
  fetchingAllModels.value = true;
  emit("refreshModels", provider, {
    onModels: (models) => {
      applyAllFetchedModels(models);
    },
    onFinish: () => {
      fetchingAllModels.value = false;
    },
  });
}

function removeModelGroup(group: DraftModelGroup) {
  const provider = selectedProvider.value;
  if (!provider) return;
  draftModelGroups.value = draftModelGroups.value.filter((item) => item !== group);
  openModelCardUids.value = openModelCardUids.value.filter((uid) => uid !== group.uid);
  const [, selectedModelName] = selectedEndpointId.value.split("::");
  if (selectedModelName && selectedModelName === modelNameOf(group.primary)) {
    const nextGroup = draftModelGroups.value[0];
    if (nextGroup) {
      selectedEndpointId.value = `${provider.id}::${modelNameOf(nextGroup.primary)}`;
      browsingProviderId.value = "";
    } else {
      selectedEndpointId.value = "";
      browsingProviderId.value = provider.id;
    }
  }
}

function contextWindowMax(group: DraftModelGroup): number {
  const raw = Number(modelCapabilityByModel.value[modelNameOf(group.primary)]?.contextWindowMax ?? FALLBACK_CONTEXT_WINDOW_MAX);
  if (!Number.isFinite(raw)) return FALLBACK_CONTEXT_WINDOW_MAX;
  return Math.max(SLIDER_CONTEXT_MIN, Math.min(FALLBACK_CONTEXT_WINDOW_MAX, Math.round(raw)));
}

function autoContextWindowTokens(group: DraftModelGroup): number {
  const contextMax = contextWindowMax(group);
  if (contextMax < AUTO_CONTEXT_WINDOW_SMALL_MODEL_THRESHOLD) {
    return contextMax;
  }
  return Math.min(AUTO_CONTEXT_WINDOW_TOKENS, contextMax);
}

function applyAutoContextWindowTokens(group: DraftModelGroup) {
  // 嵌入/重排等能力没有这个参数，不要去算，算了就会变成脏
  if (!selectedCapabilityHasContextWindow()) return;
  group.primary.contextWindowTokens = autoContextWindowTokens(group);
}

function clampModelCardValues(group: DraftModelGroup) {
  const modelCard = group.primary;
  if (selectedCapabilityHasContextWindow()) {
    const nextContext = Math.round(Number(modelCard.contextWindowTokens ?? AUTO_CONTEXT_WINDOW_TOKENS));
    const contextMax = contextWindowMax(group);
    const contextMin = Math.min(SLIDER_CONTEXT_MIN, contextMax);
    const clampedContext = Math.max(contextMin, Math.min(contextMax, nextContext));
    if (Number.isFinite(nextContext) && nextContext !== clampedContext) {
      modelCard.contextWindowTokens = clampedContext;
    }
  }

  const nextOutput = Math.round(Number(modelCard.maxOutputTokens ?? 4_096));
  if (!Number.isFinite(nextOutput)) {
    modelCard.maxOutputTokens = 4_096;
  }
}

function clampManualContextWindowValue(group: DraftModelGroup) {
  if (!selectedCapabilityHasContextWindow()) return;
  const modelCard = group.primary;
  const nextContext = Math.round(Number(modelCard.contextWindowTokens ?? AUTO_CONTEXT_WINDOW_TOKENS));
  const clampedContext = Math.max(SLIDER_CONTEXT_MIN, Math.min(FALLBACK_CONTEXT_WINDOW_MAX, nextContext));
  if (!Number.isFinite(nextContext)) {
    modelCard.contextWindowTokens = AUTO_CONTEXT_WINDOW_TOKENS;
    return;
  }
  if (nextContext !== clampedContext) {
    modelCard.contextWindowTokens = clampedContext;
  }
}

function selectModelOption(group: DraftModelGroup, option: string) {
  group.primary.model = option;
  const provider = selectedProvider.value;
  if (provider && !provider.cachedModelOptions.includes(option)) {
    provider.cachedModelOptions.push(option);
  }
  if (provider) {
    applyProtocolDefaults(provider);
  }
  applyAutoContextWindowTokens(group);
  void syncModelMetadata(group, { applyRecommendedCapabilities: true });
}

const lastAppliedModelByGroupUid = new Map<string, string>();

function handleModelCardSyncMetadata(group: DraftModelGroup) {
  const model = String(group.primary.model || "").trim();
  const prevModel = lastAppliedModelByGroupUid.get(group.uid);
  const modelChanged = prevModel !== undefined && prevModel !== model;
  void syncModelMetadata(group, { applyRecommendedCapabilities: modelChanged });
}

// 在途元数据同步登记：保存前需要等它们全部落完，避免 clamp/自动勾选发生在快照之后造成 dirty 反弹
const pendingMetadataSyncs = new Set<Promise<void>>();

type SyncModelMetadataOptions = {
  applyRecommendedCapabilities?: boolean;
};

function applyModelMetadataRecommendations(group: DraftModelGroup, capability: ModelCapabilityLimits) {
  const modelCard = group.primary;
  if (capability.metadataFound !== true) return;
  applyAutoContextWindowTokens(group);
  if (selectedCapability.value !== "text") return;
  if (typeof capability.enableImage === "boolean") modelCard.enableImage = capability.enableImage;
  if (typeof capability.enableAudio === "boolean") modelCard.enableAudio = capability.enableAudio;
  if (typeof capability.enableVideo === "boolean") modelCard.enableVideo = capability.enableVideo;
  if (typeof capability.enableTools === "boolean") modelCard.enableTools = capability.enableTools;
}

function syncModelMetadata(group: DraftModelGroup, options: SyncModelMetadataOptions = {}): Promise<void> {
  const task = runModelMetadataSync(group, options).finally(() => {
    pendingMetadataSyncs.delete(task);
  });
  pendingMetadataSyncs.add(task);
  return task;
}

async function runModelMetadataSync(group: DraftModelGroup, options: SyncModelMetadataOptions = {}) {
  const provider = selectedProvider.value;
  const modelCard = group.primary;
  const model = String(modelCard.model || "").trim();
  if (!provider || !model) return;
  lastAppliedModelByGroupUid.set(group.uid, model);
  try {
    if (provider.requestFormat === "auto") {
      const adapter = await invokeTauri<string>("resolve_model_adapter_kind", {
        modelName: model,
        baseUrl: provider.baseUrl,
        requestFormat: provider.requestFormat,
      });
      resolvedAdapterByModel.value = {
        ...resolvedAdapterByModel.value,
        [model]: adapter,
      };
    }
    const metadata = await invokeTauri<FetchModelMetadataResult>("fetch_model_metadata", {
      input: {
        requestFormat: provider.requestFormat,
        model,
        baseUrl: provider.baseUrl,
      },
    });
    const nextCapability: ModelCapabilityLimits = metadata?.found
      ? {
          metadataFound: true,
          fuzzyMatch: metadata.fuzzyMatch === true,
          providerName: String(metadata.providerName || "").trim() || undefined,
          providerApi: String(metadata.providerApi || "").trim() || undefined,
          ...buildModelCapability({
            metadataFound: true,
            contextWindowTokens: metadata.contextWindowTokens,
            maxOutputTokens: metadata.maxOutputTokens,
            enableImage: metadata.enableImage,
            enableVideo: metadata.enableVideo,
            enableAudio: metadata.enableAudio,
            enableTools: metadata.enableTools,
            documentationUrl: metadata.documentationUrl,
            reasoning: metadata.reasoning,
            reasoningEffortOptions: metadata.reasoningEffortOptions,
          }),
        }
      : {
          metadataFound: false,
          ...buildModelCapability({
            metadataFound: false,
          }),
        };
    modelCapabilityByModel.value = {
      ...modelCapabilityByModel.value,
      [modelCard.model]: nextCapability,
    };
    if (options.applyRecommendedCapabilities) {
      applyModelMetadataRecommendations(group, nextCapability);
    }
    clampModelCardValues(group);
  } catch (error) {
    console.warn("[API] 获取模型元数据失败:", error);
  }
}

function resolveCodexProvider(provider?: ApiProviderConfigItem | null): ApiProviderConfigItem | null {
  if (!provider || provider.requestFormat !== "codex") return null;
  return provider;
}

function storeCodexAuthStatus(status: CodexAuthStatus) {
  const providerId = String(status.providerId || "").trim();
  if (!providerId) return;
  codexAuthStatusByProvider.value = {
    ...codexAuthStatusByProvider.value,
    [providerId]: status,
  };
  if (status.authenticated || status.status === "error" || status.status === "expired") {
    stopCodexAuthPolling();
  }
}

function codexAuthFailureStatus(provider: ApiProviderConfigItem, error: unknown): CodexAuthStatus {
  const message = String(error || t('sidebar.apiCodexCheckFailed'));
  const normalized = message.toLowerCase();
  const status = normalized.includes("auth.json")
    || normalized.includes("读取托管 codex 凭证失败")
    || normalized.includes("读取 codex 本地凭证失败")
    ? "unauthenticated"
    : "error";
  return {
    providerId: provider.id,
    authMode: (String(provider.codexAuthMode || DEFAULT_CODEX_AUTH_MODE).trim() || DEFAULT_CODEX_AUTH_MODE) as CodexAuthMode,
    authenticated: false,
    status,
    message,
    email: "",
    accountId: "",
    accessTokenPreview: "",
    localAuthPath: String(provider.codexLocalAuthPath || DEFAULT_CODEX_LOCAL_AUTH_PATH).trim() || DEFAULT_CODEX_LOCAL_AUTH_PATH,
    managedAuthPath: "",
    expiresAt: "",
  };
}

async function refreshCodexAuthStatus(providerArg?: ApiProviderConfigItem | null) {
  const provider = resolveCodexProvider(providerArg ?? selectedProvider.value);
  if (!provider) return null;
  try {
    const status = await invokeTauri<CodexAuthStatus>("codex_get_auth_status", {
      input: {
        providerId: provider.id,
        authMode: provider.codexAuthMode || DEFAULT_CODEX_AUTH_MODE,
        localAuthPath: provider.codexLocalAuthPath || DEFAULT_CODEX_LOCAL_AUTH_PATH,
      },
    });
    storeCodexAuthStatus(status);
    return status;
  } catch (error) {
    const status = codexAuthFailureStatus(provider, error);
    storeCodexAuthStatus(status);
    return status;
  }
}

function startCodexAuthPolling(providerId: string) {
  stopCodexAuthPolling();
  codexAuthPollTimer.value = window.setInterval(() => {
    const provider = providerList.value.find((item) => item.id === providerId) ?? null;
    void refreshCodexAuthStatus(provider);
  }, 2500);
}

async function checkLocalCodexAuth() {
  await refreshCodexAuthStatus();
}

async function startCodexOAuthLogin() {
  const provider = resolveCodexProvider(selectedProvider.value);
  if (!provider) return;
  codexAuthBusy.value = true;
  try {
    const status = await invokeTauri<CodexAuthStatus>("codex_start_oauth_login", {
      input: {
        providerId: provider.id,
      },
    });
    storeCodexAuthStatus(status);
    startCodexAuthPolling(provider.id);
  } catch (error) {
    storeCodexAuthStatus(codexAuthFailureStatus(provider, error));
  } finally {
    codexAuthBusy.value = false;
  }
}

async function logoutCodex() {
  const provider = resolveCodexProvider(selectedProvider.value);
  if (!provider) return;
  codexAuthBusy.value = true;
  try {
    await invokeTauri("codex_logout", {
      input: {
        providerId: provider.id,
      },
    });
    stopCodexAuthPolling();
    storeCodexAuthStatus({
      providerId: provider.id,
      authMode: (String(provider.codexAuthMode || DEFAULT_CODEX_AUTH_MODE).trim() || DEFAULT_CODEX_AUTH_MODE) as CodexAuthMode,
      authenticated: false,
      status: "unauthenticated",
      message: t('sidebar.apiCodexLoggedOut'),
      email: "",
      accountId: "",
      accessTokenPreview: "",
      localAuthPath: String(provider.codexLocalAuthPath || DEFAULT_CODEX_LOCAL_AUTH_PATH).trim() || DEFAULT_CODEX_LOCAL_AUTH_PATH,
      managedAuthPath: "",
      expiresAt: "",
    });
  } catch (error) {
    storeCodexAuthStatus(codexAuthFailureStatus(provider, error));
  } finally {
    codexAuthBusy.value = false;
  }
}

async function handleSaveApiConfig(): Promise<boolean> {
  const provider = selectedProvider.value;
  if (provider) {
    // 先把防抖中的元数据拉取 flush 掉，再等在途同步，避免保存时报告与落盘不一致
    if (metadataSyncDebounceTimer !== null) {
      window.clearTimeout(metadataSyncDebounceTimer);
      metadataSyncDebounceTimer = null;
      for (const group of draftModelGroups.value) {
        void syncModelMetadata(group);
      }
    }
    if (pendingMetadataSyncs.size > 0) {
      await Promise.all([...pendingMetadataSyncs]);
    }
    const providerName = String(provider.name || "").trim();
    if (!providerName) {
      props.setStatusAction(t("config.api.providerNameRequired"));
      return false;
    }
    // 保存前先把草稿拆分结果写回 config.models
    commitDraftGroups();
    provider.cachedModelOptions = Array.from(new Set(providerModelOptions.value));
  }
  return await Promise.resolve(props.saveApiConfigAction());
}

function handleRestoreProviderDraft() {
  revertUnsavedConfigIfNeeded();
}

// 搜索引擎：脏态归面板，保存走同一份全局保存，还原只动搜索那两个字段。
async function saveSearchEngines() {
  if (!searchEnginesDirty.value) return;
  await Promise.resolve(props.saveApiConfigAction());
}

function restoreSearchEnginesDraft() {
  searchEnginesPanelRef.value?.restoreDraft();
}

async function testModelConnection(group: DraftModelGroup) {
  const provider = selectedProvider.value;
  if (!provider) return;
  const modelCard = group.primary;
  const stateKey = group.uid;
  const usesGrokLogin = provider.loginProvider === "grok";
  const apiKey = (provider.apiKeys || []).find((k) => k.trim()) ?? "";
  if (!usesGrokLogin && !apiKey.trim()) {
    modelConnectionResult.value = {
      ...modelConnectionResult.value,
      [stateKey]: { success: false, error: "API key is empty" },
    };
    return;
  }
  const modelValue = String(modelCard.model || "").trim();
  const cap = capabilityFromRequestFormat(provider.requestFormat);
  if ((cap === "embedding" || cap === "rerank") && !modelValue) {
    modelConnectionResult.value = {
      ...modelConnectionResult.value,
      [stateKey]: { success: false, error: "Model name is empty" },
    };
    return;
  }
  modelConnectionTesting.value = { ...modelConnectionTesting.value, [stateKey]: true };
  modelConnectionResult.value = { ...modelConnectionResult.value, [stateKey]: undefined };
  try {
    const latencyMs = await runProviderConnectionProbe(provider, apiKey, modelValue);
    modelConnectionResult.value = {
      ...modelConnectionResult.value,
      [stateKey]: { success: true, latencyMs },
    };
    const status = { status: "success" as const, latencyMs };
    connectionTestKeyStatus.value = { ...connectionTestKeyStatus.value, [apiKey.trim()]: status };
  } catch (err) {
    const error = String(err || "Unknown error");
    modelConnectionResult.value = {
      ...modelConnectionResult.value,
      [stateKey]: { success: false, error },
    };
    connectionTestKeyStatus.value = {
      ...connectionTestKeyStatus.value,
      [apiKey.trim()]: { status: "failed", error },
    };
  } finally {
    modelConnectionTesting.value = { ...modelConnectionTesting.value, [stateKey]: false };
  }
}

async function runProviderConnectionProbe(
  provider: ApiProviderConfigItem,
  apiKey: string,
  modelName: string,
): Promise<number> {
  const cap = capabilityFromRequestFormat(provider.requestFormat);
  const started = Date.now();
  if (cap === "voice") {
    const result = await invokeTauri<{ elapsedMs: number }>("test_voice_connection", {
      input: {
        baseUrl: provider.baseUrl.trim(),
        apiKey: apiKey.trim(),
        requestFormat: provider.requestFormat,
      },
    });
    return result.elapsedMs;
  }
  if (cap === "embedding") {
    const result = await invokeTauri<{ vectorDim: number; elapsedMs: number }>("test_embedding_connection", {
      input: {
        baseUrl: provider.baseUrl.trim(),
        apiKey: apiKey.trim(),
        requestFormat: provider.requestFormat,
        model: modelName,
      },
    });
    return result.elapsedMs;
  }
  if (cap === "rerank") {
    const result = await invokeTauri<{ resultCount: number; elapsedMs: number }>("test_rerank_connection", {
      input: {
        baseUrl: provider.baseUrl.trim(),
        apiKey: apiKey.trim(),
        requestFormat: provider.requestFormat,
        model: modelName,
      },
    });
    return result.elapsedMs;
  }
  await invokeTauri<string>("quick_genai_chat", {
    input: {
      loginProvider: provider.loginProvider === "grok" ? "grok" : "",
      baseUrl: provider.baseUrl.trim(),
      apiKey: apiKey.trim(),
      requestFormat: provider.requestFormat,
      model: modelName,
      prompt: "连通性测试，恢复1代表连通",
      providerId: provider.id,
    },
  });
  return Date.now() - started;
}

function maskKeyPreview(key: string): string {
  const trimmed = key.trim();
  if (trimmed.length <= 8) return "*".repeat(trimmed.length);
  return trimmed.slice(0, 4) + "*".repeat(trimmed.length - 8) + trimmed.slice(-4);
}

function resetConnectionTestState() {
  connectionTestKeyStatus.value = {};
  modelConnectionResult.value = {};
  modelConnectionTesting.value = {};
}

let metadataSyncDebounceTimer: number | null = null;
function scheduleMetadataSyncForAllGroups() {
  if (metadataSyncDebounceTimer !== null) {
    window.clearTimeout(metadataSyncDebounceTimer);
    metadataSyncDebounceTimer = null;
  }
  // 用户显式输入后的防抖拉取，不再逐字触发
  metadataSyncDebounceTimer = window.setTimeout(() => {
    metadataSyncDebounceTimer = null;
    for (const group of draftModelGroups.value) {
      void syncModelMetadata(group);
    }
  }, 400);
}

function cancelMetadataSyncDebounce() {
  if (metadataSyncDebounceTimer !== null) {
    window.clearTimeout(metadataSyncDebounceTimer);
    metadataSyncDebounceTimer = null;
  }
}

// 点开供应商详情页时自动拉取一次模型列表：只是更新缓存，走静默模式，失败不弹错误提示；
// 手动点「刷新模型列表」「获取并设置全部模型」仍会报错。
watch(
  [inDetailMode, () => selectedProvider.value?.id, activeTopTab],
  ([detail, providerId, topTab], oldValues) => {
    const [prevDetail, prevProviderId] = oldValues ?? [];
    if (!detail || !providerId || topTab === "imageGeneration") return;
    if (detail === prevDetail && providerId === prevProviderId) return;
    const provider = selectedProvider.value;
    if (provider) {
      emit("refreshModels", provider, { silent: true });
    }
  },
  { immediate: true },
);

// 唯一入口：选中供应商变化时重建草稿并同步衍生状态
watch(
  () => selectedProvider.value?.id,
  (providerId, previousProviderId) => {
    const provider = selectedProvider.value;
    rebuildDraftGroups();
    // rebuild 已同步 activeTopTab 与连接测试，无需额外 watch
    if (!providerId || !provider) {
      cancelMetadataSyncDebounce();
      stopCodexAuthPolling();
      return;
    }
    if (provider.requestFormat === "codex") {
      void refreshCodexAuthStatus(provider);
      cancelMetadataSyncDebounce();
      stopCodexAuthPolling();
      return;
    }
    // 非 codex：刷新适配器并防抖拉取模型能力，不再逐字触发
    void refreshResolvedAdaptersForSelectedProvider();
    scheduleMetadataSyncForAllGroups();
    stopCodexAuthPolling();
  },
  { immediate: true },
);

// 外部还原（restoreLastSavedConfigSnapshot）会重写 config.apiProviders 与 lastSavedConfigJson，
// 但 selectedProvider.id 可能不变——此时 draftModelGroups 里的残留草稿必须重建。
// 监听 lastSavedConfigJson 变化作为「外部还原」的信号。
watch(
  () => props.lastSavedConfigJson,
  (newJson, oldJson) => {
    if (newJson === oldJson) return;
    if (!inDetailMode.value) return;
    rebuildDraftGroups();
  },
);

onMounted(() => {
  // 一次性归一历史协议写法，不再用 watch 反复原地修改
  normalizeProviderRequestFormats();
  void listClientUserAgents<ClientUserAgentPreset[]>()
    .then((presets) => {
      if (Array.isArray(presets)) clientUserAgentOptions.value = presets;
    })
    .catch((error) => {
      console.warn("[API] list_client_user_agents failed:", error);
    });
  if (!canUseTransportGenaiChatAdapters()) return;
  void listTransportGenaiChatAdapters<Array<{ id: string; label: string; supported: boolean }>>()
    .then((adapters) => {
      if (Array.isArray(adapters) && adapters.length > 0) {
        genaiChatAdapters.value = adapters;
      }
    })
    .catch((error) => {
      console.warn("[API] list_genai_chat_adapters failed:", error);
    });
});

onUnmounted(() => {
  cancelMetadataSyncDebounce();
  stopCodexAuthPolling();
});
</script>
