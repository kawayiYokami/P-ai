<template>
  <div :class="embedded ? 'transition' : 'rounded-box border border-base-300 bg-base-100 transition'">
    <div :class="embedded ? '' : 'p-3'">
      <!-- ========== 头部：折叠箭头 + 标题 + 摘要徽章 + 删除（同一行） ========== -->
      <div
        class="flex items-center gap-2"
        :class="[
          embedded ? 'px-3.5 py-2.5' : '',
          !embedded && collapsible ? '-mx-2 rounded-lg px-2 py-1.5' : '',
          collapsible ? 'cursor-pointer select-none hover:bg-base-content/5' : '',
          collapsible && embedded && isOpen ? 'border-b border-base-300/60' : '',
        ]"
        :role="collapsible ? 'button' : undefined"
        :tabindex="collapsible ? 0 : undefined"
        :aria-expanded="collapsible ? isOpen : undefined"
        @click="toggleOpen"
        @keydown.enter.self.prevent="toggleOpen"
        @keydown.space.self.prevent="toggleOpen"
      >
        <AppIcon
          v-if="collapsible"
          name="chevron-right"
          class="size-3.5 shrink-0 text-base-content/55 transition-transform duration-200"
          :class="isOpen ? 'rotate-90' : ''"
        />
        <div class="min-w-0 flex-1">
          <template v-if="editingTitle">
            <input
              ref="titleInputRef"
              v-model="titleDraft"
              class="input input-bordered input-sm w-full"
              :placeholder="t('config.api.displayNamePlaceholder')"
              @click.stop
              @blur="commitTitle"
              @keydown.enter.prevent="commitTitle"
              @keydown.esc.stop.prevent="cancelTitle"
            />
          </template>
          <template v-else>
            <div class="flex min-w-0 items-center gap-1.5">
              <button
                v-if="editableTitle"
                class="flex min-w-0 items-center gap-1.5 text-left"
                type="button"
                :title="t('config.api.editDisplayName')"
                @click.stop="startEditTitle"
              >
                <span class="truncate text-sm font-semibold">{{ displayTitle }}</span>
                <AppIcon name="pencil-line" class="size-3.5 shrink-0 text-base-content/55" />
              </button>
              <span v-else class="truncate text-sm font-semibold">{{ displayTitle }}</span>
              <span v-if="hint" class="min-w-0 truncate text-xs font-normal text-base-content/55">{{ hint }}</span>
            </div>
          </template>
        </div>
        <div v-if="hasHeaderBadges" class="flex shrink-0 items-center gap-1.5 overflow-hidden">
          <span v-for="cap in enabledCapabilities" :key="cap" class="badge badge-ghost badge-sm font-normal text-base-content/65">
            {{ cap }}
          </span>
          <span
            v-if="contextBadge"
            class="badge badge-ghost badge-sm font-normal tabular-nums text-base-content/65"
            :title="t('config.api.contextWindow')"
          >
            {{ contextBadge }}
          </span>
          <span
            v-if="temperatureBadge"
            class="badge badge-ghost badge-sm font-normal tabular-nums text-base-content/65"
            :title="t('config.api.temperature')"
          >
            {{ temperatureBadge }}
          </span>
          <span
            v-if="connectionLatencyBadge"
            class="badge badge-ghost badge-sm border-success/30 font-normal tabular-nums text-success"
            :title="t('config.api.connectionTest')"
          >
            {{ connectionLatencyBadge }}
          </span>
        </div>
        <div class="flex shrink-0 items-center gap-0.5">
          <button
            v-if="showDelete"
            class="btn btn-md btn-square btn-ghost"
            type="button"
            :class="deleteDisabled ? 'text-base-content/45' : 'text-error hover:bg-error/10'"
            :disabled="deleteDisabled"
            :title="t('common.delete')"
            @click.stop="emit('remove')"
          >
            <AppIcon name="trash" class="size-4" />
          </button>
        </div>
      </div>

      <!-- ========== 展开区 ========== -->
      <div
        class="grid transition-all duration-200"
        :class="isOpen ? 'grid-rows-[1fr] opacity-100' : 'grid-rows-[0fr] opacity-0'"
      >
        <div class="overflow-hidden">
          <div :class="embedded ? 'px-3.5 pb-3.5 pt-3' : 'mt-2 rounded-xl border border-base-300/60 bg-base-200/40 p-3.5'">
            <div
              class="grid gap-3"
              :class="hasParameterEditors ? 'sm:grid-cols-[minmax(0,1.08fr)_minmax(0,1fr)] sm:gap-x-6' : 'grid-cols-1'"
            >
            <div class="relative flex min-w-0 flex-col gap-2.5">
              <span class="text-xs font-medium text-base-content/60">{{ t("config.api.model") }}</span>
              <div class="flex items-center gap-2">
                <ComboboxRoot
                  v-model:open="pickerOpen"
                  :model-value="card.model"
                  class="min-w-0 flex-1"
                  :reset-search-term-on-select="false"
                  @update:model-value="handleModelSelect"
                >
                  <ComboboxAnchor class="join flex w-full min-w-0">
                    <input
                      v-model="card.model"
                      class="input input-bordered input-sm join-item min-w-0 flex-1"
                      :class="{ 'cursor-pointer': modelSelectOnly }"
                      :readonly="modelSelectOnly"
                      placeholder="model"
                      @focus="emit('select')"
                      @click="onModelInputClick"
                      @blur="emit('sync-metadata')"
                      @keydown.enter.prevent="emit('sync-metadata')"
                    />
                    <ComboboxTrigger as-child>
                      <button
                        class="btn btn-md join-item bg-base-300"
                        type="button"
                        :disabled="filteredModelOptions.length === 0"
                      >
                        <AppIcon name="chevron-down" class="size-4" />
                      </button>
                    </ComboboxTrigger>
                    <button
                      v-if="hasModelInfo"
                      ref="infoButtonRef"
                      class="btn btn-md join-item bg-base-300"
                      type="button"
                      :title="t('config.api.modelInfoTitle')"
                      @click.stop="toggleModelInfo"
                    >
                      <AppIcon name="help-circle" class="size-4" />
                    </button>
                  </ComboboxAnchor>
                  <!-- 弹层挂到 body：必须压过首次启动向导的全屏覆盖层（z-[9000]），否则下拉被盖住像没反应 -->
                  <ComboboxPortal>
                    <ComboboxContent
                      position="popper"
                      :side-offset="4"
                      :collision-padding="12"
                      class="z-[9500] w-[var(--reka-combobox-trigger-width)] overflow-hidden rounded-box border border-base-300 bg-base-100 shadow-xl"
                      :data-theme="teleportTheme"
                      @open-auto-focus.prevent
                    >
                      <div class="border-b border-base-300/50 p-2">
                        <label class="input input-bordered input-sm flex w-full items-center gap-1.5">
                          <AppIcon name="search" class="size-4 shrink-0 text-base-content/50" />
                          <ComboboxInput
                            v-model="modelSearch"
                            class="min-w-0 flex-1 bg-transparent text-sm outline-none"
                            :placeholder="t('config.api.searchModel')"
                            @keydown.esc.stop.prevent="pickerOpen = false"
                          />
                        </label>
                      </div>
                      <OverlayScrollArea class="max-h-60" scroller-class="max-h-60">
                        <ComboboxViewport class="p-1">
                          <ComboboxEmpty class="px-2 py-3 text-center text-sm text-base-content/50">
                            {{ t("config.api.noModelFound") }}
                          </ComboboxEmpty>
                          <ComboboxItem
                            v-for="option in filteredModelOptions"
                            :key="option"
                            :value="option"
                            :text-value="option"
                            class="flex w-full cursor-pointer select-none items-center gap-2 rounded-selector px-2.5 py-1.5 text-sm text-base-content outline-none data-[highlighted]:bg-base-200 data-[state=checked]:font-medium data-[state=checked]:text-primary"
                          >
                            <span class="min-w-0 flex-1 truncate">{{ option }}</span>
                            <AppIcon
                              v-if="String(card.model || '').trim() === option"
                              name="check"
                              class="size-4 shrink-0"
                            />
                          </ComboboxItem>
                        </ComboboxViewport>
                      </OverlayScrollArea>
                    </ComboboxContent>
                  </ComboboxPortal>
                </ComboboxRoot>
              </div>
              <div v-if="protocolHint" class="mt-1 text-xs opacity-70">
                {{ t("config.api.matchedProtocol", { protocol: protocolHint }) }}
              </div>
              <div
                v-if="modelInfoOpen"
                ref="infoPanelRef"
                class="absolute right-0 top-full z-20 mt-2 w-96 rounded-box border border-base-300 bg-base-100 p-5 shadow-xl"
              >
                <div class="mb-3 flex items-center justify-between">
                  <span class="text-sm font-semibold">{{ t("config.api.modelInfoTitle") }}</span>
                  <button
                    class="btn btn-xs btn-square btn-ghost"
                    type="button"
                    :title="t('common.close')"
                    @click="modelInfoOpen = false"
                  >
                    <AppIcon name="close" class="size-4" />
                  </button>
                </div>
                <p v-if="capability?.fuzzyMatch" class="mb-3 text-xs text-warning">
                  {{ t("config.api.modelInfoGuessed") }}
                </p>
                <template v-if="capability?.metadataFound === true">
                  <div class="grid gap-3 text-sm">
                    <div class="grid grid-cols-[auto_1fr] gap-x-6 gap-y-2.5">
                      <template v-if="providerText">
                        <span class="opacity-60">{{ t("config.api.modelInfoProvider") }}</span>
                        <span class="text-right">{{ providerText }}</span>
                      </template>
                      <template v-if="protocolText">
                        <span class="opacity-60">{{ t("config.api.modelInfoProtocol") }}</span>
                        <span class="text-right font-mono">{{ protocolText }}</span>
                      </template>
                      <template v-if="contextMaxText">
                        <span class="opacity-60">{{ t("config.api.modelInfoContextMax") }}</span>
                        <span class="text-right font-mono">{{ contextMaxText }}</span>
                      </template>
                      <template v-if="outputMaxText">
                        <span class="opacity-60">{{ t("config.api.modelInfoOutputMax") }}</span>
                        <span class="text-right font-mono">{{ outputMaxText }}</span>
                      </template>
                      <span class="opacity-60">{{ t("config.api.modelInfoReasoning") }}</span>
                      <span class="text-right">{{ reasoningText || t("config.api.modelInfoUnknown") }}</span>
                    </div>
                    <div v-if="supportedCapabilities.length > 0" class="border-t border-base-300 pt-3">
                      <div class="flex flex-wrap gap-2">
                        <span v-for="cap in supportedCapabilities" :key="cap" class="badge badge-sm badge-ghost">
                          {{ cap }}
                        </span>
                      </div>
                    </div>
                  </div>
                </template>
                <p v-else class="text-sm opacity-60">{{ t("config.api.modelInfoNotFound") }}</p>
                <button
                  v-if="documentationUrl"
                  type="button"
                  class="btn btn-md mt-4 w-full bg-base-200"
                  @click="emit('open-documentation')"
                >
                  <AppIcon name="book-open" class="size-4" />
                  {{ t("config.api.modelInfoOpenDocs") }}
                </button>
              </div>

              <div v-if="showCapabilityToggles" class="flex flex-col gap-1.5">
                <span class="text-xs font-medium text-base-content/60">{{ t("config.api.capabilities") }}</span>
                <div class="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  class="rounded-full border px-2.5 py-1 text-xs font-medium transition-colors"
                  :class="card.enableTools ? 'border-primary/40 bg-primary/10 text-primary' : 'border-base-300/70 bg-base-100/60 text-base-content/55 hover:bg-base-200'"
                  :aria-pressed="Boolean(card.enableTools)"
                  @click="card.enableTools = !card.enableTools"
                >
                  {{ t("config.api.capTools") }}
                </button>
                <button
                  type="button"
                  class="rounded-full border px-2.5 py-1 text-xs font-medium transition-colors"
                  :class="card.enableImage ? 'border-primary/40 bg-primary/10 text-primary' : 'border-base-300/70 bg-base-100/60 text-base-content/55 hover:bg-base-200'"
                  :aria-pressed="Boolean(card.enableImage)"
                  @click="card.enableImage = !card.enableImage"
                >
                  {{ t("config.api.capImage") }}
                </button>
                <button
                  type="button"
                  class="rounded-full border px-2.5 py-1 text-xs font-medium transition-colors"
                  :class="card.enableAudio ? 'border-primary/40 bg-primary/10 text-primary' : 'border-base-300/70 bg-base-100/60 text-base-content/55 hover:bg-base-200'"
                  :aria-pressed="Boolean(card.enableAudio)"
                  @click="card.enableAudio = !card.enableAudio"
                >
                  {{ t("config.api.capAudio") }}
                </button>
                <button
                  type="button"
                  class="rounded-full border px-2.5 py-1 text-xs font-medium transition-colors"
                  :class="card.enableVideo ? 'border-primary/40 bg-primary/10 text-primary' : 'border-base-300/70 bg-base-100/60 text-base-content/55 hover:bg-base-200'"
                  :aria-pressed="Boolean(card.enableVideo)"
                  @click="card.enableVideo = !card.enableVideo"
                >
                  {{ t("config.api.capVideo") }}
                </button>
                </div>
              </div>
            </div>

            <div v-if="hasParameterEditors" class="flex min-w-0 flex-col gap-2.5 self-start">
              <div v-if="showContextWindow" class="grid grid-cols-[104px_minmax(0,1fr)] items-center gap-2">
                <span class="truncate text-xs font-medium text-base-content/60">{{ t("config.api.contextWindow") }}</span>
                <div class="flex items-center gap-2">
                  <input
                    :value="card.contextWindowTokens"
                    @input="card.contextWindowTokens = Number(($event.target as HTMLInputElement).value)"
                    type="range"
                    :min="SLIDER_CONTEXT_MIN"
                    :max="contextWindowMax"
                    step="1000"
                    class="range range-xs flex-1"
                  />
                  <input
                    :value="Math.round(Number(card.contextWindowTokens || 0) / 1000)"
                    @input="card.contextWindowTokens = Number(($event.target as HTMLInputElement).value || 0) * 1000"
                    @blur="clampManualContextWindowValue"
                    type="number"
                    :min="Math.round(SLIDER_CONTEXT_MIN / 1000)"
                    :max="2000"
                    step="1"
                    class="input input-bordered input-xs w-14 shrink-0 text-right font-mono"
                  />
                  <span class="text-xs text-base-content/55">K</span>
                </div>
              </div>

              <div v-if="showTemperature" class="grid grid-cols-[104px_minmax(0,1fr)] items-center gap-2">
                <span class="truncate text-xs font-medium text-base-content/60">{{ t("config.api.temperature") }}</span>
                <div class="flex items-center gap-2">
                  <input
                    v-model="card.customTemperatureEnabled"
                    type="checkbox"
                    class="toggle toggle-xs toggle-primary shrink-0"
                    :aria-label="t('config.api.temperature')"
                  />
                  <input
                    :value="card.temperature"
                    :disabled="!card.customTemperatureEnabled"
                    @input="card.temperature = Number(($event.target as HTMLInputElement).value)"
                    type="range"
                    min="0"
                    max="2"
                    step="0.1"
                    class="range range-xs flex-1"
                    :class="card.customTemperatureEnabled ? '' : 'opacity-40'"
                  />
                  <span
                    class="w-8 shrink-0 text-right font-mono text-xs"
                    :class="card.customTemperatureEnabled ? '' : 'opacity-40'"
                  >{{ Number(card.temperature || 0).toFixed(1) }}</span>
                </div>
              </div>

              <div v-if="showMaxOutputTokens" class="grid grid-cols-[104px_minmax(0,1fr)] items-center gap-2">
                <span class="truncate text-xs font-medium text-base-content/60">{{ t("config.api.maxOutputTokens") }}</span>
                <div class="flex items-center gap-2">
                  <input
                    v-model="card.customMaxOutputTokensEnabled"
                    type="checkbox"
                    class="toggle toggle-xs toggle-primary shrink-0"
                    :aria-label="t('config.api.maxOutputTokens')"
                    @change="emit('toggle-max-output')"
                  />
                  <input
                    :value="Math.round(Number(card.maxOutputTokens ?? 0))"
                    :disabled="!card.customMaxOutputTokensEnabled"
                    @input="card.maxOutputTokens = Number(($event.target as HTMLInputElement).value || 0)"
                    type="number"
                    step="1"
                    class="input input-bordered input-xs w-24 text-right font-mono"
                    :class="card.customMaxOutputTokensEnabled ? '' : 'opacity-40'"
                  />
                  <span
                    class="text-xs text-base-content/55"
                    :class="card.customMaxOutputTokensEnabled ? '' : 'opacity-40'"
                  >tokens</span>
                </div>
              </div>
            </div>
          </div>
        </div>
        <div
          v-if="showConnectionTest || connectionResult"
          class="flex flex-wrap items-center gap-2 border-t border-base-300/60"
          :class="embedded ? 'px-3.5 py-2.5' : 'mt-2 px-1 pt-2.5'"
        >
          <button
            v-if="showConnectionTest"
            class="btn btn-sm gap-1.5"
            type="button"
            :disabled="connectionTesting || !String(card.model || '').trim()"
            @click="emit('test')"
          >
            <span v-if="connectionTesting" class="loading loading-spinner loading-xs"></span>
            <AppIcon v-else name="check-circle" class="size-3.5" />
            {{ connectionTesting ? t("config.api.testingModelConnection") : t("config.api.testConnectivity") }}
          </button>
          <span
            v-if="connectionResult"
            class="text-xs"
            :class="connectionResult.success ? 'text-success' : 'text-error'"
          >
            {{ connectionResult.success
              ? t('config.api.testConnectionSuccess', { latency: connectionResult.latencyMs })
              : t('config.api.testConnectionFailed', { error: connectionResult.error }) }}
          </span>
          <span v-else-if="showConnectionTest" class="text-xs text-base-content/50">
            {{ t("config.api.connectionNotTested") }}
          </span>
        </div>
      </div>
    </div>
    </div>

    <dialog ref="renameDialogRef" class="modal">
      <div class="modal-box max-w-sm">
        <h3 class="text-lg font-semibold">{{ t("config.api.renameDisplayNameTitle") }}</h3>
        <p class="py-3 text-sm opacity-80">{{ t("config.api.renameDisplayNameHint") }}</p>
        <div class="modal-action">
          <button class="btn btn-ghost" type="button" @click="cancelRename">
            {{ t("common.cancel") }}
          </button>
          <button class="btn btn-primary" type="button" @click="confirmRename">
            {{ t("common.confirm") }}
          </button>
        </div>
      </div>
      <form method="dialog" class="modal-backdrop">
        <button>close</button>
      </form>
    </dialog>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  ComboboxAnchor,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxInput,
  ComboboxItem,
  ComboboxPortal,
  ComboboxRoot,
  ComboboxTrigger,
  ComboboxViewport,
} from "reka-ui";
import AppIcon from "../../shared/components/AppIcon.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import { useTeleportTheme } from "../../../themes/use-teleport-theme";
import type { ApiModelConfigItem } from "../../../types/app";
import { reasoningEffortDisplayLabel } from "../utils/api-config-display";
import type { ModelCapabilitySnapshot } from "../utils/model-capability";

const SLIDER_CONTEXT_MIN = 16_000;

export interface ModelConnectionResult {
  success: boolean;
  latencyMs?: number;
  error?: string;
}

type ModelCapabilityInfo = Partial<ModelCapabilitySnapshot> & { metadataFound?: boolean };

const props = withDefaults(defineProps<{
  card: ApiModelConfigItem;
  title?: string;
  hint?: string;
  modelOptions?: string[];
  showDelete?: boolean;
  deleteDisabled?: boolean;
  showCapabilityToggles?: boolean;
  showContextWindow?: boolean;
  showTemperature?: boolean;
  showMaxOutputTokens?: boolean;
  /** 即使编辑器收起，也在折叠行显示能力/上下文/温度摘要徽章 */
  showSummaryBadges?: boolean;
  protocolHint?: string;
  documentationUrl?: string;
  connectionResult?: ModelConnectionResult | null;
  contextWindowMax?: number;
  defaultOpen?: boolean;
  /** 受控展开态；不传时使用内部展开态 */
  open?: boolean;
  /** 是否允许折叠；快速设置里的模型卡固定全展开，不摆折叠按钮 */
  collapsible?: boolean;
  /** 是否允许编辑卡片标题；快速设置里的「快速 / 默认」是固定槽位名，不允许改名 */
  editableTitle?: boolean;
  /** 模型只能从候选里选择、不能手输；快速设置与首次引导的槽位只做选择 */
  modelSelectOnly?: boolean;
  /** 是否在模型选择器后提供针对当前模型的测试按钮 */
  showConnectionTest?: boolean;
  /** 当前模型的连接测试是否进行中 */
  connectionTesting?: boolean;
  capability?: ModelCapabilityInfo | null;
  embedded?: boolean;
}>(), {
  title: "",
  hint: "",
  modelOptions: () => [],
  showDelete: true,
  deleteDisabled: false,
  showCapabilityToggles: true,
  showContextWindow: true,
  showTemperature: true,
  showMaxOutputTokens: true,
  showSummaryBadges: false,
  protocolHint: "",
  documentationUrl: "",
  connectionResult: null,
  contextWindowMax: 2_000_000,
  defaultOpen: true,
  open: undefined,
  collapsible: true,
  editableTitle: true,
  modelSelectOnly: false,
  showConnectionTest: false,
  connectionTesting: false,
  capability: null,
  embedded: false,
});

const emit = defineEmits<{
  (event: "select"): void;
  (event: "remove"): void;
  (event: "sync-metadata"): void;
  (event: "select-option", option: string): void;
  (event: "test"): void;
  (event: "toggle-max-output"): void;
  (event: "open-documentation"): void;
  (event: "update:open", value: boolean): void;
}>();

const { t } = useI18n();
const teleportTheme = useTeleportTheme();

const internalOpen = ref(props.collapsible ? props.defaultOpen : true);
const isOpen = computed(() => {
  if (!props.collapsible) return true;
  return props.open === undefined ? internalOpen.value : props.open;
});

function toggleOpen() {
  if (!props.collapsible) return;
  const next = !isOpen.value;
  if (props.open === undefined) {
    internalOpen.value = next;
  } else {
    emit("update:open", next);
  }
  if (!next) modelInfoOpen.value = false;
}

watch(isOpen, (value) => {
  if (!value) modelInfoOpen.value = false;
});

// ========== 模型信息弹层 ==========

const modelInfoOpen = ref(false);
const infoButtonRef = ref<HTMLElement | null>(null);
const infoPanelRef = ref<HTMLElement | null>(null);

const hasModelInfo = computed(
  () => props.capability?.metadataFound === true || Boolean(props.documentationUrl),
);

function toggleModelInfo() {
  modelInfoOpen.value = !modelInfoOpen.value;
}

function onDocumentMousedown(event: MouseEvent) {
  const target = event.target as Node;
  if (infoButtonRef.value?.contains(target)) return;
  if (infoPanelRef.value?.contains(target)) return;
  modelInfoOpen.value = false;
}

onMounted(() => document.addEventListener("mousedown", onDocumentMousedown));
onUnmounted(() => document.removeEventListener("mousedown", onDocumentMousedown));

const contextMaxText = computed(() => {
  const tokens = Number(props.capability?.contextWindowMax || 0);
  return tokens > 0 ? `${Math.round(tokens / 1000)}K` : "";
});

const outputMaxText = computed(() => {
  const tokens = Number(props.capability?.maxOutputTokensMax || 0);
  return tokens > 0 ? `${Math.round(tokens / 1000)}K` : "";
});

const providerText = computed(() => String(props.capability?.providerName || "").trim());

const protocolText = computed(() => String(props.capability?.providerApi || "").trim());

const supportedCapabilities = computed<string[]>(() => {
  const capability = props.capability;
  if (!capability || capability.metadataFound !== true) return [];
  const candidates: Array<{ enabled: boolean | undefined; label: string }> = [
    { enabled: capability.enableImage, label: t("config.api.capImage") },
    { enabled: capability.enableAudio, label: t("config.api.capAudio") },
    { enabled: capability.enableVideo, label: t("config.api.capVideo") },
  ];
  return candidates.filter((item) => item.enabled === true).map((item) => item.label);
});

const reasoningText = computed(() => {
  const reasoning = props.capability?.reasoning;
  if (!reasoning) return "";
  if (reasoning.supportsReasoning === false) return t("config.api.modelInfoReasoningUnsupported");
  const options = (reasoning.reasoningEffortOptions || [])
    .filter((value) => String(value || "").trim() !== "default")
    .map((value) => reasoningEffortDisplayLabel(value, t));
  return options.length > 0 ? options.join("、") : t("config.api.modelInfoReasoningSupported");
});

const pickerOpen = ref(false);
const modelSearch = ref("");

watch(pickerOpen, (open) => {
  if (!open) modelSearch.value = "";
});

const displayTitle = computed(() => {
  const explicit = String(props.title || "").trim();
  if (explicit) return explicit;
  const displayName = String(props.card.displayName || "").trim();
  if (displayName) return displayName;
  return String(props.card.model || "").trim() || t("config.api.unnamedModel");
});

const editingTitle = ref(false);
const titleDraft = ref("");
const titleInputRef = ref<HTMLInputElement | null>(null);
const renameDialogRef = ref<HTMLDialogElement | null>(null);
const pendingDisplayName = ref("");

function startEditTitle() {
  if (!props.editableTitle) return;
  titleDraft.value = props.card.displayName ?? "";
  editingTitle.value = true;
  void nextTick(() => titleInputRef.value?.focus());
}

function commitTitle() {
  if (!editingTitle.value) return;
  const next = titleDraft.value.trim();
  editingTitle.value = false;
  const current = String(props.card.displayName || "").trim();
  if (next === current) return;
  pendingDisplayName.value = next;
  renameDialogRef.value?.showModal();
}

function confirmRename() {
  props.card.displayName = pendingDisplayName.value;
  pendingDisplayName.value = "";
  renameDialogRef.value?.close();
  emit("sync-metadata");
}

function cancelRename() {
  pendingDisplayName.value = "";
  renameDialogRef.value?.close();
}

// ========== 模型 ID 变更时显示名跟随重置 ==========

watch(
  () => props.card.model,
  (val) => {
    const id = String(val || "").trim();
    if (id) props.card.displayName = id;
  },
);

function cancelTitle() {
  editingTitle.value = false;
}

// ========== 头部徽章 ==========

const enabledCapabilities = computed<string[]>(() => {
  if (!props.showCapabilityToggles && !props.showSummaryBadges) return [];
  const candidates: Array<{ enabled: boolean; label: string }> = [
    { enabled: props.card.enableImage === true, label: t("config.api.capImage") },
    { enabled: props.card.enableAudio === true, label: t("config.api.capAudio") },
    { enabled: props.card.enableVideo === true, label: t("config.api.capVideo") },
  ];
  return candidates.filter((item) => item.enabled).map((item) => item.label);
});

const contextBadge = computed(() => {
  if (!props.showContextWindow && !props.showSummaryBadges) return "";
  const tokens = Number(props.card.contextWindowTokens || 0);
  return tokens > 0 ? `${Math.round(tokens / 1000)}K` : "";
});

const temperatureBadge = computed(() => {
  if ((!props.showTemperature && !props.showSummaryBadges) || props.card.customTemperatureEnabled !== true) return "";
  return Number(props.card.temperature || 0).toFixed(1);
});

const hasParameterEditors = computed(
  () => props.showContextWindow || props.showTemperature || props.showMaxOutputTokens,
);

const connectionLatencyBadge = computed(() => {
  const result = props.connectionResult;
  if (!result?.success) return "";
  const latency = Number(result.latencyMs);
  if (!Number.isFinite(latency)) return "";
  return `${Math.round(latency)} ms`;
});

const hasHeaderBadges = computed(
  () =>
    enabledCapabilities.value.length > 0 ||
    Boolean(contextBadge.value) ||
    Boolean(temperatureBadge.value) ||
    Boolean(connectionLatencyBadge.value),
);

// ========== 模型选择 ==========

const filteredModelOptions = computed(() => {
  const options = Array.from(new Set([
    ...(props.modelOptions || []),
    String(props.card.model || "").trim(),
  ].map((item) => String(item || "").trim()).filter(Boolean)));
  return options;
});

function onModelInputClick() {
  if (props.modelSelectOnly) pickerOpen.value = true;
}

function handleModelSelect(value: unknown) {
  const next = String(value ?? "").trim();
  if (!next) return;
  props.card.model = next;
  emit("select");
  emit("select-option", next);
}

function clampManualContextWindowValue() {
  const nextContext = Math.round(Number(props.card.contextWindowTokens ?? 256_000));
  const clampedContext = Math.max(SLIDER_CONTEXT_MIN, Math.min(2_000_000, nextContext));
  if (!Number.isFinite(nextContext)) {
    props.card.contextWindowTokens = 256_000;
    return;
  }
  if (nextContext !== clampedContext) {
    props.card.contextWindowTokens = clampedContext;
  }
}
</script>
