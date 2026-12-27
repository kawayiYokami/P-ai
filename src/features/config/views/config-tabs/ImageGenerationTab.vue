<template>
  <div class="grid gap-3">
    <div v-if="selectedProvider" class="grid gap-3">
      <ConfigTemplate v-model="providerTemplateValues" :groups="providerTemplateGroups" />
      <ApiKeyListCard
        v-if="selectedProvider.providerType !== 'codex' && !(selectedProvider.providerType === 'xai' && selectedProvider.codexApiProviderId)"
        :title="t('config.imageGeneration.apiKeys')"
        :key="selectedProvider.id"
        :model-value="selectedProvider.apiKeys"
        @update:model-value="updateSelectedApiKeys"
      />
      <div v-else class="rounded-box border border-info/30 bg-info/5 px-3 py-2 text-xs text-base-content/70">
        {{ selectedProvider.providerType === "xai" ? t("config.imageGeneration.grokCredentialHint") : t("config.imageGeneration.codexCredentialHint") }}
      </div>

      <ConfigGroup :title="t('config.api.modelCards')">
        <template #actions>
          <button class="btn btn-md" type="button" :title="t('config.imageGeneration.addModel')" @click="addModel">
            <AppIcon name="plus" class="h-4 w-4" />
            <span>{{ t("config.imageGeneration.addModel") }}</span>
          </button>
        </template>

          <div v-if="selectedProvider.models.length" class="divide-y divide-base-200/60">
            <article v-for="(model, index) in selectedProvider.models" :key="index" class="py-3">
              <div class="flex items-center justify-between gap-3">
                <div class="min-w-0 flex-1 truncate text-base font-semibold">{{ model.name || model.model }}</div>
                <button class="btn btn-square btn-ghost btn-md text-error" type="button" :title="t('common.delete')" @click="removeModel(index)">
                  <AppIcon name="trash" class="h-4 w-4" />
                </button>
              </div>
              <label class="mt-3 grid gap-1">
                <span class="text-sm font-medium">{{ t("config.imageGeneration.modelName") }}</span>
                <input v-model="model.name" class="input input-bordered input-sm w-full" :placeholder="t('config.imageGeneration.modelName')" />
              </label>
              <label v-if="selectedProvider.providerType !== 'codex'" class="mt-3 grid gap-1">
                <span class="text-sm font-medium">{{ t("config.api.model") }}</span>
                  <div class="join w-full">
                    <input v-model="model.model" class="input input-bordered input-sm join-item flex-1 font-mono" :placeholder="model.name" @focus="beginImageModelEdit(index)" @blur="syncImageModelIdentifier(model, index)" @keydown.enter.prevent="syncImageModelIdentifier(model, index)" />
                    <button class="btn btn-md join-item bg-base-300" type="button" @click="toggleImageModelPicker(index)"><AppIcon name="chevron-down" class="size-4" /></button>
                  </div>
                  <div v-if="activeImageModelPickerIndex === index" class="rounded-box border border-base-300 bg-base-200/50 p-3">
                    <input v-model="imageModelSearch" class="input input-bordered input-sm mb-2 w-full" :placeholder="t('config.api.searchModel')" />
                    <div class="max-h-48 overflow-auto">
                      <button v-for="option in filteredImageModelOptions" :key="`${index}-${option}`" class="btn btn-ghost btn-md mb-1 mr-1" type="button" @click="selectImageModel(index, option)">{{ option }}</button>
                      <div v-if="filteredImageModelOptions.length === 0" class="px-2 py-3 text-sm opacity-50">{{ t("config.api.noModelFound") }}</div>
                    </div>
                  </div>
              </label>
              <div v-else class="mt-3 grid gap-1">
                <span class="text-sm font-medium">{{ t("config.api.model") }}</span>
                <div class="text-sm font-mono">gpt-image-2</div>
                <div class="text-xs text-base-content/60">{{ t("config.imageGeneration.codexModelFixed") }}</div>
              </div>
              <div class="mt-2 text-xs text-base-content/60">{{ t("config.api.matchedProtocol", { protocol: providerTypeLabel(selectedProvider.providerType) }) }}</div>
            </article>
          </div>
          <div v-else class="rounded-box border border-dashed border-base-300 py-4 text-center text-xs text-base-content/55">
            {{ t("config.imageGeneration.emptyModels") }}
          </div>
      </ConfigGroup>

      <ConfigGroup v-if="selectedProvider.providerType === 'comfyui'" :title="t('config.imageGeneration.comfyTitle')">
        <div class="grid gap-4 py-3">
          <label class="grid gap-1">
            <span class="text-sm font-medium">{{ t("config.imageGeneration.workflowJson") }}</span>
            <textarea v-model="selectedProvider.comfyuiWorkflowJson" class="textarea textarea-bordered min-h-64 font-mono text-xs leading-relaxed" :class="{ 'textarea-error': workflowJsonError }" :placeholder="t('config.imageGeneration.workflowPlaceholder')" />
            <span v-if="workflowJsonError" class="mt-1 text-xs text-error">{{ workflowJsonError }}</span>
          </label>
          <div class="grid gap-3 grid-cols-[repeat(auto-fill,18rem)]">
            <div v-for="field in comfyMappingFields" :key="field.key" class="rounded-box border border-base-300 bg-base-200/30 p-3">
              <div class="text-sm font-medium">{{ t(field.labelKey) }}</div>
              <label class="mt-2 grid gap-1">
                <span class="text-xs">{{ t("config.imageGeneration.nodeIds") }}</span>
                <input class="input input-bordered input-sm font-mono" :value="selectedProvider.comfyuiMapping[field.key].nodeIds.join(', ')" @input="setMappingNodeIds(field.key, ($event.target as HTMLInputElement).value)" />
              </label>
              <label class="mt-2 grid gap-1">
                <span class="text-xs">{{ t("config.imageGeneration.inputKey") }}</span>
                <input v-model="selectedProvider.comfyuiMapping[field.key].inputKey" class="input input-bordered input-sm font-mono" />
              </label>
            </div>
          </div>
          <label class="grid gap-1">
            <span class="text-sm font-medium">{{ t("config.imageGeneration.outputNodeIds") }}</span>
            <input class="input input-bordered input-sm font-mono text-xs" :value="selectedProvider.comfyuiMapping.outputNodeIds.join(', ')" @input="setOutputNodeIds(($event.target as HTMLInputElement).value)" />
           <span class="text-xs text-base-content/50">{{ t("config.imageGeneration.outputNodeIdsHint") }}</span>
          </label>
        </div>
      </ConfigGroup>

      <ConfigGroup :title="t('config.imageGeneration.testTitle')">
        <div class="grid gap-4 py-3">
          <div v-if="imageDirty" class="alert alert-warning py-2 text-xs">
            <span>{{ t("config.imageGeneration.testSaveFirst") }}</span>
          </div>

          <!-- 操作：文生图 / 图像编辑 / 图生视频，切换后参数区与结果区随之变化 -->
          <div class="grid gap-1 sm:max-w-64">
            <span class="text-xs font-medium text-base-content/60">{{ t("config.imageGeneration.testOperation") }}</span>
            <PaiSelect
              :model-value="testOperation"
              :options="testOperationSelectOptions"
              size="sm"
              class="w-full"
              @update:model-value="onTestOperationChange"
            />
          </div>

          <!-- 模型 + 尺寸（文生图 / 图像编辑）或 时长 + 分辨率（图生视频） -->
          <div class="flex flex-wrap gap-3">
            <div class="grid min-w-40 flex-1 content-start gap-1">
              <span class="text-xs font-medium text-base-content/60">{{ t("config.imageGeneration.testModel") }}</span>
              <PaiSelect
                :model-value="testModelId"
                :options="testModelSelectOptions"
                size="sm"
                class="w-full"
                @update:model-value="onTestModelIdChange"
              />
            </div>
            <div v-if="testOperation !== 'video'" class="grid content-start gap-1">
              <span class="text-xs font-medium text-base-content/60">{{ t("config.imageGeneration.testSize") }}</span>
              <PaiSelect
                :model-value="testResolution"
                :options="testResolutionSelectOptions"
                size="sm"
                class="w-40 font-mono"
                @update:model-value="onTestResolutionChange"
              />
            </div>
            <template v-else>
              <div class="grid content-start gap-1">
                <span class="text-xs font-medium text-base-content/60">{{ t("config.imageGeneration.testVideoDuration") }}</span>
                <PaiSelect
                  :model-value="testDuration"
                  :options="testDurationSelectOptions"
                  size="sm"
                  class="w-32"
                  @update:model-value="onTestDurationChange"
                />
              </div>
              <div class="grid content-start gap-1">
                <span class="text-xs font-medium text-base-content/60">{{ t("config.imageGeneration.testVideoResolution") }}</span>
                <PaiSelect
                  :model-value="testVideoResolution"
                  :options="testVideoResolutionSelectOptions"
                  size="sm"
                  class="w-32 font-mono"
                  @update:model-value="onTestVideoResolutionChange"
                />
              </div>
            </template>
          </div>

          <!-- 图像编辑：输入图与可选蒙版 -->
          <div v-if="testOperation === 'edit'" class="grid gap-2">
            <div class="flex items-center justify-between gap-2">
              <span class="text-sm font-medium">{{ t("config.imageGeneration.testInputImages") }}</span>
              <button class="btn btn-xs btn-ghost gap-1" type="button" :disabled="pickingTestImage" @click="pickTestImage('images')">
                <span v-if="pickingTestImage" class="loading loading-spinner loading-xs" />
                <AppIcon name="plus" v-else class="size-4" />
                {{ t("config.imageGeneration.testPickImage") }}
              </button>
            </div>
            <div v-if="testImages.length" class="grid gap-1">
              <div v-for="path in testImages" :key="path" class="flex items-center gap-2 text-xs">
                <code class="min-w-0 flex-1 truncate rounded bg-base-200 px-2 py-1 text-xs" :title="path">{{ path }}</code>
                <button class="btn btn-xs btn-ghost text-error shrink-0" type="button" @click="removeTestImage(path)">{{ t("common.delete") }}</button>
              </div>
            </div>
            <div v-else class="rounded-box border border-dashed border-base-300 py-3 text-center text-xs text-base-content/55">
              {{ t("config.imageGeneration.testInputImagesEmpty") }}
            </div>
            <div class="flex items-center justify-between gap-2">
              <span class="text-sm font-medium">{{ t("config.imageGeneration.testMask") }}</span>
              <button class="btn btn-xs btn-ghost gap-1" type="button" :disabled="pickingTestImage" @click="pickTestImage('mask')">
                {{ t("config.imageGeneration.testPickImage") }}
              </button>
            </div>
            <div v-if="testMask" class="flex items-center gap-2 text-xs">
              <code class="min-w-0 flex-1 truncate rounded bg-base-200 px-2 py-1 text-xs" :title="testMask">{{ testMask }}</code>
              <button class="btn btn-xs btn-ghost text-error shrink-0" type="button" @click="testMask = ''">{{ t("common.delete") }}</button>
            </div>
          </div>

          <!-- 图生视频：首帧 -->
          <div v-if="testOperation === 'video'" class="grid gap-2">
            <div class="flex items-center justify-between gap-2">
              <span class="text-sm font-medium">{{ t("config.imageGeneration.testFirstFrame") }}</span>
              <button class="btn btn-xs btn-ghost gap-1" type="button" :disabled="pickingTestImage" @click="pickTestImage('firstFrame')">
                <span v-if="pickingTestImage" class="loading loading-spinner loading-xs" />
                <AppIcon name="plus" v-else class="size-4" />
                {{ t("config.imageGeneration.testPickImage") }}
              </button>
            </div>
            <div v-if="testFirstFrame" class="flex items-center gap-2 text-xs">
              <code class="min-w-0 flex-1 truncate rounded bg-base-200 px-2 py-1 text-xs" :title="testFirstFrame">{{ testFirstFrame }}</code>
              <button class="btn btn-xs btn-ghost text-error shrink-0" type="button" @click="testFirstFrame = ''">{{ t("common.delete") }}</button>
            </div>
            <div v-else class="rounded-box border border-dashed border-base-300 py-3 text-center text-xs text-base-content/55">
              {{ t("config.imageGeneration.testFirstFrameEmpty") }}
            </div>
          </div>

          <!-- 提示词，标题独立一行 + 全宽多行文本框 -->
          <div class="grid gap-1">
            <span class="text-sm font-medium">
              {{ testOperation === "video" ? t("config.imageGeneration.testPromptOptional") : t("config.imageGeneration.testPrompt") }}
            </span>
            <textarea v-model="testPrompt" class="textarea textarea-bordered min-h-24 w-full" :placeholder="t('config.imageGeneration.testPromptPlaceholder')" />
          </div>

          <!-- 生成按钮 + 常驻预览 -->
          <button class="btn btn-primary w-full" type="button" :disabled="!canRunImageTest" @click="runImageTest">
            <span v-if="testingImage" class="loading loading-spinner loading-sm" />
            <ImageIcon v-else class="h-4 w-4" />
            {{ testingImage ? t("config.imageGeneration.generating") : t("config.imageGeneration.generateTest") }}
          </button>

          <div v-if="testError" class="rounded-box border border-error/30 bg-error/5 px-3 py-2 text-xs text-error">{{ testError }}</div>

          <div class="overflow-hidden rounded-box border border-base-300 bg-base-200/40">
            <div v-if="testingImage" class="h-72 w-full rounded-none bg-base-300/60" />
            <template v-else-if="testOperation === 'video'">
              <video v-if="testVideoUrl" :src="testVideoUrl" class="mx-auto block max-h-96" controls />
              <div v-else class="flex h-48 flex-col items-center justify-center gap-2 text-xs text-base-content/45">
                <ImageIcon class="h-8 w-8 opacity-40" />
                <span>{{ t("config.imageGeneration.previewVideoEmpty") }}</span>
              </div>
            </template>
            <img v-else-if="testPreviewDataUrl" :src="testPreviewDataUrl" :alt="firstTestImage?.revisedPrompt || testPrompt" class="mx-auto block max-h-96 object-contain" />
            <div v-else class="flex h-48 flex-col items-center justify-center gap-2 text-xs text-base-content/45">
              <ImageIcon class="h-8 w-8 opacity-40" />
              <span>{{ t("config.imageGeneration.previewEmpty") }}</span>
            </div>
          </div>

          <template v-if="!testingImage && testOperation === 'video' && testVideoPath">
            <div class="flex flex-wrap items-center gap-2 text-xs">
              <code class="min-w-0 flex-1 truncate rounded bg-base-200 px-2 py-1 text-xs" :title="testVideoPath">{{ testVideoPath }}</code>
            </div>
          </template>

          <template v-if="!testingImage && testOperation !== 'video' && testResult && firstTestImage">
            <div class="flex flex-wrap items-center gap-2 text-xs">
              <span class="badge badge-ghost badge-sm">{{ testResult.providerName }} · {{ testResult.model }}</span>
              <span class="badge badge-ghost badge-sm font-mono">{{ firstTestImage.width }}×{{ firstTestImage.height }}</span>
              <code class="min-w-0 flex-1 truncate rounded bg-base-200 px-2 py-1 text-xs" :title="firstTestImage.relativePath">{{ firstTestImage.relativePath }}</code>
              <button v-if="localFileSystemAvailable" class="btn btn-xs btn-ghost shrink-0" type="button" :disabled="copyingImage" @click="copyGeneratedImage(firstTestImage.relativePath)">
                <span v-if="copyingImage" class="loading loading-spinner loading-xs" />
                <ImageIcon v-else class="size-4" />
                {{ t("config.imageGeneration.copyImage") }}
              </button>
              <button class="btn btn-xs btn-ghost shrink-0" type="button" @click="copyGeneratedMarkdown(firstTestImage.markdown)">
                <AppIcon name="copy" class="size-4" />
                {{ t("config.imageGeneration.copyMarkdown") }}
              </button>
            </div>
            <div v-if="firstTestImage.revisedPrompt" class="text-xs text-base-content/60">
              <span class="font-medium">{{ t("config.imageGeneration.revisedPrompt") }}：</span>{{ firstTestImage.revisedPrompt }}
            </div>
          </template>
        </div>
      </ConfigGroup>
    </div>

    <div v-else class="card border border-dashed border-base-300 bg-base-100">
      <div class="card-body items-center justify-center text-center text-sm text-base-content/55">
        <ImageIcon class="h-10 w-10 opacity-35" />
        <p>{{ t("config.imageGeneration.selectOrAddProvider") }}</p>
        <button class="btn btn-md btn-primary mt-2 gap-1.5" type="button" @click="addProvider">
          <AppIcon name="plus" class="h-4 w-4" />
          <span>{{ t("config.imageGeneration.addProvider") }}</span>
        </button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { confirmDialog } from "../../../shared/services/confirm-dialog";
import AppIcon from "../../../shared/components/AppIcon.vue";
import PaiSelect, { type PaiSelectOption } from "../../../shared/components/PaiSelect.vue";
import type {
  AppConfig,
  ComfyUiWorkflowMapping,
  ImageGenerationModelConfigItem,
  ImageGenerationProviderKind,
  ImageGenerationResult,
} from "../../../../types/app";
import {
  copyTransportChatImageToClipboard,
  getTransportCapabilities,
  ingestTransportAttachmentSource,
  invokeTauri,
  pickTransportAttachmentSources,
  readTransportChatImage,
  resolveLocalVideoUrl,
  writeTransportClipboardText,
} from "../../../../services/tauri-api";
import ConfigGroup from "../../components/ConfigGroup.vue";
import ConfigTemplate from "../../components/ConfigTemplate.vue";
import ApiKeyListCard from "../../components/ApiKeyListCard.vue";
import type { ConfigTemplateGroup } from "../../components/config-template";
import {
  appendImageGenerationProvider,
  CODEX_IMAGE_MODEL,
  createImageGenerationModel,
  createImageGenerationProvider,
  imageGenerationEndpointId,
  imageModelKey,
  imageGenerationDirtySnapshot,
  imageGenerationProviderTemplate,
  normalizeImageGenerationModelId,
  normalizeImageGenerationProviders,
  resolveSelectedImageProviderId,
} from "../../utils/image-generation-config";

type ComfyInputMappingKey = Exclude<keyof ComfyUiWorkflowMapping, "outputNodeIds">;

const props = defineProps<{
  config: AppConfig;
  selectedProviderId: string;
  savingConfig: boolean;
  saveConfigAction: () => Promise<boolean> | boolean;
  lastSavedConfigJson: string;
  setStatusAction: (text: string) => void;
}>();

const emit = defineEmits<{
  "update:selectedProviderId": [value: string];
}>();

const { t } = useI18n();
// 选中项归父级页面持有：详情组件挂在 v-if 分支下，概览卡片点击时它还没挂载，状态留在组件内部会丢
const selectedProviderId = computed({
  get: () => props.selectedProviderId,
  set: (value: string) => emit("update:selectedProviderId", value),
});
const testPrompt = ref("");
const localFileSystemAvailable = getTransportCapabilities().localFileSystem;
// 与 AI 工具 image_generate 的可选参数对齐：仅 resolution，留空表示用模型默认值
const testResolution = ref("");
const testResolutionPresets = ["512x512", "1024x1024", "1536x1024", "1024x1536", "2K", "4K"];
const testModelId = ref("");
const testingImage = ref(false);
const copyingImage = ref(false);
const testError = ref("");
const testResult = ref<ImageGenerationResult | null>(null);
const testPreviewDataUrl = ref("");

// 测试操作：文生图 / 图像编辑 / 图生视频，切换后参数区与结果区随之变化
type ImageTestOperation = "generate" | "edit" | "video";
const testOperation = ref<ImageTestOperation>("generate");
const testOperationOptions: Array<{ value: ImageTestOperation; labelKey: string }> = [
  { value: "generate", labelKey: "config.imageGeneration.testOperationGenerate" },
  { value: "edit", labelKey: "config.imageGeneration.testOperationEdit" },
  { value: "video", labelKey: "config.imageGeneration.testOperationVideo" },
];
const testImages = ref<string[]>([]);
const testMask = ref("");
const testFirstFrame = ref("");
const testDuration = ref(6);
const testVideoResolution = ref("480p");
const testVideoPath = ref("");

const testOperationSelectOptions = computed<PaiSelectOption[]>(() =>
  testOperationOptions.map((option) => ({ value: option.value, label: t(option.labelKey) })),
);
const testResolutionSelectOptions = computed<PaiSelectOption[]>(() => [
  { value: "", label: t("config.imageGeneration.testOptionModelDefault") },
  ...testResolutionPresets.map((preset) => ({ value: preset, label: preset })),
]);
const testDurationSelectOptions: PaiSelectOption[] = [
  { value: 6, label: "6s" },
  { value: 10, label: "10s" },
];
const testVideoResolutionSelectOptions: PaiSelectOption[] = [
  { value: "480p", label: "480p" },
  { value: "720p", label: "720p" },
];

function onTestOperationChange(value: string | number) {
  testOperation.value = String(value) as ImageTestOperation;
}

function onTestModelIdChange(value: string | number) {
  testModelId.value = String(value);
}

function onTestResolutionChange(value: string | number) {
  testResolution.value = String(value);
}

function onTestDurationChange(value: string | number) {
  testDuration.value = Number(value);
}

function onTestVideoResolutionChange(value: string | number) {
  testVideoResolution.value = String(value);
}

const testVideoUrl = ref("");
const pickingTestImage = ref(false);
const firstTestImage = computed(() => testResult.value?.images[0] || null);
const activeImageModelPickerIndex = ref<number | null>(null);
// 编辑中的模型名基线：模型名就是身份，改名后要据此把指向旧名的端点引用搬过去
const editingImageModelIndex = ref(-1);
const editingImageModelName = ref("");
const imageModelSearch = ref("");
let localSeed = 0;

const providerTypeOptions: Array<{ value: ImageGenerationProviderKind; label: string }> = [
  { value: "comfyui", label: "ComfyUI" },
  { value: "codex", label: "OpenAI Codex" },
  { value: "openai", label: "OpenAI" },
  { value: "xai", label: "xAI Grok Imagine" },
  { value: "seedream", label: "Seedance / Seedream" },
  { value: "gemini", label: "Gemini Nano Banana 2" },
  { value: "sensenova", label: "商汤科技 · SenseNova" },
];

const imageModelOptions = computed(() => {
  const provider = selectedProvider.value;
  if (!provider) return [];
  const defaults: Record<ImageGenerationProviderKind, string[]> = {
    comfyui: [],
    codex: ["gpt-image-2"],
    openai: ["gpt-image-2"],
    xai: [
      "grok-imagine-image",
      "grok-imagine-image-2.0",
      "grok-imagine-image-quality",
      "grok-imagine-video",
      "grok-imagine-video-1.5",
    ],
    seedream: ["doubao-seedream-5-0-pro-260628"],
    gemini: ["gemini-3.1-flash-image"],
    sensenova: ["sensenova-u1-fast", "sensenova-u1.5-lite"],
  };
  return Array.from(new Set([...defaults[provider.providerType], ...provider.models.map((model) => model.model || model.name)].filter(Boolean)));
});

const filteredImageModelOptions = computed(() => {
  const query = imageModelSearch.value.trim().toLowerCase();
  return imageModelOptions.value.filter((option) => !query || option.toLowerCase().includes(query));
});

const comfyMappingFields: Array<{ key: ComfyInputMappingKey; labelKey: string }> = [
  { key: "prompt", labelKey: "config.imageGeneration.mappingPrompt" },
  { key: "negativePrompt", labelKey: "config.imageGeneration.mappingNegativePrompt" },
  { key: "model", labelKey: "config.imageGeneration.mappingModel" },
  { key: "width", labelKey: "config.imageGeneration.mappingWidth" },
  { key: "height", labelKey: "config.imageGeneration.mappingHeight" },
  { key: "seed", labelKey: "config.imageGeneration.mappingSeed" },
  { key: "steps", labelKey: "config.imageGeneration.mappingSteps" },
  { key: "inputImage", labelKey: "config.imageGeneration.mappingInputImage" },
  { key: "maskImage", labelKey: "config.imageGeneration.mappingMaskImage" },
];

const providers = computed(() => props.config.imageProviders || []);
const selectedProvider = computed(() => (
  providers.value.find((provider) => provider.id === selectedProviderId.value) || null
));
const codexApiProviders = computed(() => (
  (props.config.apiProviders || []).filter((provider) => provider.requestFormat === "codex" && !provider.deprecated)
));
const grokApiProviders = computed(() => (
  (props.config.apiProviders || []).filter((provider) => provider.loginProvider === "grok" && !provider.deprecated)
));

const testModelOptions = computed(() => {
  const provider = selectedProvider.value;
  if (!provider) return [];
  const enabled = provider.models.filter((model) => !model.deprecated);
  // 图生视频只列视频模型；供应商没有明显视频命名时回退全部，避免下拉为空无法操作
  const videoOnly = enabled.filter((model) =>
    imageModelKey(model).toLowerCase().includes("video"),
  );
  const source = testOperation.value === "video" && videoOnly.length ? videoOnly : enabled;
  return source
    .map((model) => {
      const endpointId = imageGenerationEndpointId(provider.id, imageModelKey(model));
      const display = String(model.name || "").trim();
      const modelName = imageModelKey(model);
      const label = display && display !== modelName ? `${display} (${modelName})` : (modelName || display);
      return { value: endpointId, label };
    });
});

const testModelSelectOptions = computed<PaiSelectOption[]>(() => {
  if (testModelOptions.value.length === 0) {
    return [{ value: "", label: t("config.imageGeneration.emptyModels"), disabled: true }];
  }
  return testModelOptions.value;
});

function ensureSensenovaModels(provider: { models: ImageGenerationModelConfigItem[] }) {
  const presets = [
    { name: "SenseNova U1 Fast", model: "sensenova-u1-fast" },
    { name: "SenseNova U1.5 Lite", model: "sensenova-u1.5-lite" },
  ];
  const existing = new Set(provider.models.map((m) => imageModelKey(m)));
  let added = false;
  for (const preset of presets) {
    if (existing.has(preset.model)) continue;
    provider.models.push({
      name: preset.name,
      model: preset.model,
      enabled: true,
      deprecated: false,
      defaultSize: provider.models[0]?.defaultSize,
      defaultAspectRatio: provider.models[0]?.defaultAspectRatio,
      defaultQuality: provider.models[0]?.defaultQuality,
    });
    existing.add(preset.model);
    added = true;
  }
  if (provider.models.length === 0) {
    provider.models = presets.map((p) => ({ name: p.name, model: p.model, enabled: true, deprecated: false }));
  }
  void added;
}

const providerTemplateValues = computed<Record<string, unknown>>({
  get: () => {
    const provider = selectedProvider.value;
    if (!provider) return {};
    return {
      providerName: provider.name,
      providerType: provider.providerType,
      baseUrl: provider.baseUrl,
      codexApiProviderId: provider.codexApiProviderId || "",
      timeoutSeconds: provider.timeoutSeconds,
      watermark: provider.watermark,
    };
  },
  set: (values) => {
    const provider = selectedProvider.value;
    if (!provider) return;
    if (typeof values.providerType === "string" && providerTypeOptions.some((item) => item.value === values.providerType)) {
      const nextType = values.providerType as ImageGenerationProviderKind;
      const prevType = provider.providerType;
      if (nextType !== prevType) {
        const template = imageGenerationProviderTemplate(nextType);
        provider.providerType = nextType;
        // 自动填充 URL 与名称：仅当为空或仍为旧模板默认值时覆盖，保留用户手改
        if (!provider.baseUrl || provider.baseUrl === imageGenerationProviderTemplate(prevType).baseUrl) {
          provider.baseUrl = template.baseUrl;
        }
        if (!provider.name || provider.name === imageGenerationProviderTemplate(prevType).name) {
          provider.name = template.name;
        }
        if (nextType === "sensenova") {
          ensureSensenovaModels(provider as any);
          if (!props.config.imageGenerationModelId) {
            const first = provider.models[0];
            if (first) props.config.imageGenerationModelId = imageGenerationEndpointId(provider.id, imageModelKey(first));
          }
        } else if (prevType === "sensenova" && provider.models.length === 0) {
          const model = createImageGenerationModel(nextType);
          provider.models = [model];
        }
        if (nextType === "codex" && !provider.codexApiProviderId) provider.codexApiProviderId = codexApiProviders.value[0]?.id;
        if (nextType === "xai" && !provider.codexApiProviderId) provider.codexApiProviderId = grokApiProviders.value[0]?.id;
      } else {
        provider.providerType = nextType;
        if (provider.providerType === "codex" && !provider.codexApiProviderId) provider.codexApiProviderId = codexApiProviders.value[0]?.id;
        if (provider.providerType === "xai" && !provider.codexApiProviderId) provider.codexApiProviderId = grokApiProviders.value[0]?.id;
      }
    }
    if (typeof values.providerName === "string") provider.name = values.providerName;
    if (typeof values.baseUrl === "string") provider.baseUrl = values.baseUrl;
    if (typeof values.codexApiProviderId === "string") provider.codexApiProviderId = values.codexApiProviderId;
    if (typeof values.timeoutSeconds === "number" && Number.isFinite(values.timeoutSeconds)) provider.timeoutSeconds = values.timeoutSeconds;
    if (typeof values.watermark === "boolean") provider.watermark = values.watermark;
  },
});

const providerTemplateGroups = computed<ConfigTemplateGroup[]>(() => {
  const provider = selectedProvider.value;
  if (!provider) return [];
  const providerTypeField = {
    key: "providerType",
    label: t("config.imageGeneration.providerType"),
    type: "select" as const,
    options: providerTypeOptions.map((item) => ({ value: item.value, label: item.label })),
  };
  const providerNameField = {
    key: "providerName",
    label: t("config.imageGeneration.providerName"),
    type: "text" as const,
  };
  const endpointField = provider.providerType === "codex"
    ? { key: "codexApiProviderId", label: t("config.imageGeneration.codexApiProvider"), description: t("config.imageGeneration.codexApiProviderHint"), type: "select" as const, options: [{ value: "", label: t("config.imageGeneration.codexApiProviderMissing") }, ...codexApiProviders.value.map((item) => ({ value: item.id, label: item.name }))] }
    : provider.providerType === "xai"
      ? { key: "codexApiProviderId", label: t("config.imageGeneration.grokApiProvider"), description: t("config.imageGeneration.grokApiProviderHint"), type: "select" as const, options: [{ value: "", label: t("config.imageGeneration.grokApiProviderMissing") }, ...grokApiProviders.value.map((item) => ({ value: item.id, label: item.name }))] }
      : { key: "baseUrl", label: t("config.imageGeneration.baseUrl"), type: "text" as const, stacked: true };
  const timeoutField = {
    key: "timeoutSeconds",
    label: t("config.imageGeneration.timeoutSeconds"),
    type: "number" as const,
    min: 10,
    max: 600,
  };
  const rows: ConfigTemplateGroup["rows"] = [
    { items: [providerTypeField] },
    { items: [providerNameField] },
    { items: [timeoutField] },
    { items: [endpointField] },
  ];
  if (provider.providerType === "xai" && !provider.codexApiProviderId) {
    rows.push({
      items: [{
        key: "baseUrl",
        label: t("config.imageGeneration.baseUrl"),
        description: t("config.imageGeneration.grokBaseUrlHint"),
        type: "text" as const,
        stacked: true,
      }],
    });
  }
  if (provider.providerType === "seedream") {
    rows.push({
      items: [{
        key: "watermark",
        label: t("config.imageGeneration.watermark"),
        description: t("config.imageGeneration.watermarkHint"),
        type: "toggle",
      }],
    });
  }
  return [{ title: t("config.imageGeneration.providerSettings"), rows }];
});

const savedImageSnapshot = computed(() => {
  try {
    return imageGenerationDirtySnapshot(JSON.parse(String(props.lastSavedConfigJson || "{}")) as Partial<AppConfig>);
  } catch {
    return imageGenerationDirtySnapshot({ imageProviders: [] });
  }
});
const currentImageSnapshot = computed(() => imageGenerationDirtySnapshot(props.config));
const imageDirty = computed(() => (
  JSON.stringify(currentImageSnapshot.value) !== JSON.stringify(savedImageSnapshot.value)
));
const canRunImageTest = computed(() => {
  if (imageDirty.value || testingImage.value) return false;
  if (!testModelId.value || !testModelOptions.value.some((option) => option.value === testModelId.value)) {
    return false;
  }
  if (testOperation.value === "video") return !!testFirstFrame.value.trim();
  if (!testPrompt.value.trim()) return false;
  if (testOperation.value === "edit") return testImages.value.length > 0;
  return true;
});

const workflowJsonError = computed(() => {
  const provider = selectedProvider.value;
  if (!provider || provider.providerType !== "comfyui") return "";
  const raw = provider.comfyuiWorkflowJson.trim();
  if (!raw) return t("config.imageGeneration.workflowRequired");
  try {
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return t("config.imageGeneration.workflowObjectRequired");
    }
    return "";
  } catch (error) {
    return t("config.imageGeneration.workflowInvalid", { error: error instanceof Error ? error.message : String(error) });
  }
});

const enabledWorkflowError = computed(() => {
  for (const provider of providers.value) {
    if (!provider.enabled || provider.deprecated || provider.providerType !== "comfyui") continue;
    if (!provider.comfyuiMapping.prompt.nodeIds.length || !provider.comfyuiMapping.prompt.inputKey.trim()) {
      return t("config.imageGeneration.promptMappingRequiredFor", { name: provider.name });
    }
    const raw = provider.comfyuiWorkflowJson.trim();
    if (!raw) return t("config.imageGeneration.workflowRequiredFor", { name: provider.name });
    try {
      const parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        return t("config.imageGeneration.workflowRequiredFor", { name: provider.name });
      }
    } catch {
      return t("config.imageGeneration.workflowRequiredFor", { name: provider.name });
    }
  }
  for (const provider of providers.value) {
    if (!provider.enabled || provider.deprecated || provider.providerType !== "codex") continue;
    const linked = String(provider.codexApiProviderId || "").trim();
    if (!linked || !codexApiProviders.value.some((item) => item.id === linked)) {
      return t("config.imageGeneration.codexProviderRequired", { name: provider.name });
    }
  }
  return "";
});

const toolbarState = computed(() => ({
  providers: providers.value.map((provider) => ({
    id: provider.id,
    label: `${provider.name || provider.id}（${providerTypeLabel(provider.providerType)}）`,
  })),
  selectedProviderId: selectedProviderId.value,
  dirty: imageDirty.value,
  saving: props.savingConfig,
  removeDisabled: !selectedProvider.value || providers.value.length <= 1,
  restoreDisabled: !imageDirty.value || props.savingConfig,
  saveDisabled: !imageDirty.value || props.savingConfig || !!enabledWorkflowError.value,
}));

watch(
  providers,
  (value) => {
    const resolved = resolveSelectedImageProviderId(value, selectedProviderId.value);
    if (resolved === selectedProviderId.value) return;
    selectedProviderId.value = resolved;
  },
  { immediate: true },
);

watch(
  () => testModelOptions.value.map((option) => option.value).join("|"),
  () => {
    const options = testModelOptions.value.map((option) => option.value);
    if (options.length === 0) {
      testModelId.value = "";
      return;
    }
    if (testModelId.value && options.includes(testModelId.value)) return;
    const global = String(props.config.imageGenerationModelId || "").trim();
    if (global && options.includes(global)) {
      testModelId.value = global;
      return;
    }
    testModelId.value = options[0] || "";
  },
  { immediate: true },
);

function nextSeed(): string {
  localSeed += 1;
  return `${Date.now()}-${localSeed}`;
}

function providerTypeLabel(kind: ImageGenerationProviderKind): string {
  return providerTypeOptions.find((option) => option.value === kind)?.label || kind;
}

function clearInvalidDefaultModel() {
  props.config.imageGenerationModelId = normalizeImageGenerationModelId(
    props.config.imageGenerationModelId,
    providers.value,
  );
}

function addProvider() {
  const provider = appendImageGenerationProvider(
    props.config,
    "openai",
    nextSeed(),
    codexApiProviders.value[0]?.id,
  );
  selectedProviderId.value = provider.id;
  return provider;
}

async function removeSelectedProvider(): Promise<boolean> {
  const provider = selectedProvider.value;
  if (!provider) return false;
  if (!(await confirmDialog({ message: t("config.imageGeneration.confirmRemoveProvider", { name: provider.name }) }))) return false;
  const index = props.config.imageProviders.findIndex((item) => item.id === provider.id);
  if (index >= 0) props.config.imageProviders.splice(index, 1);
  clearInvalidDefaultModel();
  return true;
}

function updateSelectedApiKeys(apiKeys: string[]) {
  const provider = selectedProvider.value;
  if (!provider) return;
  provider.apiKeys = apiKeys;
}

function addModel() {
  const provider = selectedProvider.value;
  if (!provider) return;
  const model = createImageGenerationModel(provider.providerType);
  provider.models.push(model);
  if (!props.config.imageGenerationModelId && provider.enabled) {
    props.config.imageGenerationModelId = imageGenerationEndpointId(provider.id, imageModelKey(model));
  }
}

async function removeModel(index: number) {
  const provider = selectedProvider.value;
  if (!provider) return;
  const model = provider.models[index];
  if (!model) return;
  if (!(await confirmDialog({ message: t("config.imageGeneration.confirmRemoveModel", { name: model.name || model.model }) }))) return;
  provider.models.splice(index, 1);
  clearInvalidDefaultModel();
}

function beginImageModelEdit(index: number) {
  const model = selectedProvider.value?.models[index];
  editingImageModelIndex.value = index;
  editingImageModelName.value = String(model?.model || "").trim();
}

function syncImageModelIdentifier(target: ImageGenerationModelConfigItem, index: number) {
  const provider = selectedProvider.value;
  if (!provider || !target) return;
  if (provider.providerType === "codex") {
    // 生图模型不可选：请求固定 gpt-image-2，只改 model，不动已选端点。
    target.model = CODEX_IMAGE_MODEL;
    return;
  }
  const raw = String(target.model || "").trim();
  if (!raw) {
    target.model = editingImageModelName.value;
    return;
  }
  const duplicated = provider.models.some((m, i) => i !== index && imageModelKey(m).toLowerCase() === raw.toLowerCase());
  if (raw.includes("::") || duplicated) {
    props.setStatusAction(t("config.imageGeneration.invalidModelId"));
    target.model = editingImageModelName.value;
    return;
  }
  if (editingImageModelIndex.value === index) {
    const previousEndpointId = imageGenerationEndpointId(provider.id, editingImageModelName.value);
    const nextEndpointId = imageGenerationEndpointId(provider.id, raw);
    if (previousEndpointId !== nextEndpointId && props.config.imageGenerationModelId === previousEndpointId) {
      props.config.imageGenerationModelId = nextEndpointId;
    }
  }
  editingImageModelIndex.value = index;
  editingImageModelName.value = raw;
}

function toggleImageModelPicker(index: number) {
  activeImageModelPickerIndex.value = activeImageModelPickerIndex.value === index ? null : index;
  imageModelSearch.value = "";
}

function selectImageModel(index: number, value: string) {
  const provider = selectedProvider.value;
  const model = provider?.models[index];
  if (!provider || !model || !value) return;
  const trimmed = String(value).trim();
  if (!trimmed || trimmed.includes("::")) {
    props.setStatusAction(t("config.imageGeneration.invalidModelId"));
    return;
  }
  if (provider.models.some((m, i) => i !== index && imageModelKey(m).toLowerCase() === trimmed.toLowerCase())) {
    props.setStatusAction(t("config.imageGeneration.invalidModelId"));
    return;
  }
  const previousEndpointId = imageGenerationEndpointId(provider.id, imageModelKey(model));
  model.model = trimmed;
  if (props.config.imageGenerationModelId === previousEndpointId) {
    props.config.imageGenerationModelId = imageGenerationEndpointId(provider.id, trimmed);
  }
  activeImageModelPickerIndex.value = null;
  imageModelSearch.value = "";
}

function splitNodeIds(value: string): string[] {
  return value.split(/[，,\s]+/).map((item) => item.trim()).filter(Boolean);
}

function setMappingNodeIds(key: ComfyInputMappingKey, value: string) {
  if (!selectedProvider.value) return;
  selectedProvider.value.comfyuiMapping[key].nodeIds = splitNodeIds(value);
}

function setOutputNodeIds(value: string) {
  if (!selectedProvider.value) return;
  selectedProvider.value.comfyuiMapping.outputNodeIds = splitNodeIds(value);
}

function restoreImageConfig() {
  props.config.imageProviders = normalizeImageGenerationProviders(savedImageSnapshot.value.imageProviders);
  props.config.imageGenerationModelId = savedImageSnapshot.value.imageGenerationModelId;
  props.setStatusAction(t("config.imageGeneration.restored"));
}

async function saveImageConfig(): Promise<boolean> {
  if (!imageDirty.value) return false;
  if (enabledWorkflowError.value) {
    props.setStatusAction(enabledWorkflowError.value);
    return false;
  }
  const saved = await Promise.resolve(props.saveConfigAction());
  if (!saved) return false;
  props.setStatusAction(t("config.imageGeneration.saved"));
  return true;
}

defineExpose({
  toolbarState,
  addProvider,
  removeSelectedProvider,
  restoreImageConfig,
  saveImageConfig,
});

const TEST_IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];

async function pickTestImage(target: "images" | "mask" | "firstFrame") {
  if (pickingTestImage.value) return;
  pickingTestImage.value = true;
  testError.value = "";
  try {
    const sources = await pickTransportAttachmentSources({
      multiple: target === "images",
      filters: [{ name: t("config.imageGeneration.testPickImageFilter"), extensions: TEST_IMAGE_EXTENSIONS }],
    });
    const paths: string[] = [];
    for (const source of sources) {
      const receipt = await ingestTransportAttachmentSource(source);
      const path = String(receipt?.path || "").trim();
      if (path) paths.push(path);
    }
    if (paths.length === 0) return;
    if (target === "images") testImages.value = [...testImages.value, ...paths];
    else if (target === "mask") testMask.value = paths[0];
    else testFirstFrame.value = paths[0];
  } catch (error) {
    testError.value = String(error instanceof Error ? error.message : error || t("config.imageGeneration.testFailed"));
  } finally {
    pickingTestImage.value = false;
  }
}

function removeTestImage(path: string) {
  testImages.value = testImages.value.filter((item) => item !== path);
}

function releaseTestVideoUrl() {
  const url = testVideoUrl.value;
  if (url.startsWith("blob:")) URL.revokeObjectURL(url);
  testVideoUrl.value = "";
}

onUnmounted(releaseTestVideoUrl);

async function runImageTest() {
  if (!canRunImageTest.value) return;
  testingImage.value = true;
  testError.value = "";
  testResult.value = null;
  testPreviewDataUrl.value = "";
  releaseTestVideoUrl();
  testVideoPath.value = "";
  try {
    if (testOperation.value === "video") {
      const result = await invokeTauri<{ path: string; absolutePath: string }>("test_image_to_video", {
        request: {
          image: testFirstFrame.value,
          modelId: testModelId.value,
          prompt: testPrompt.value.trim(),
          duration: testDuration.value,
          resolution: testVideoResolution.value,
        },
      });
      testVideoPath.value = String(result?.path || "");
      const absolute = String(result?.absolutePath || "");
      if (absolute) {
        // 视频已生成成功，预览地址解析失败不应把整次测试判成失败，也不应丢掉已保存的 testVideoPath。
        try {
          testVideoUrl.value = await resolveLocalVideoUrl(absolute);
        } catch (previewError) {
          console.warn("[设置] 生视频预览地址解析失败:", previewError);
        }
      }
      props.setStatusAction(t("config.imageGeneration.testCompleted"));
      return;
    }
    const request: Record<string, unknown> = {
      prompt: testPrompt.value.trim(),
      n: 1,
      modelId: testModelId.value,
    };
    const resolution = testResolution.value.trim();
    if (resolution) request.size = resolution;
    if (testOperation.value === "edit") {
      request.operation = "edit";
      request.images = [...testImages.value];
      if (testMask.value.trim()) request.mask = testMask.value.trim();
    }
    const result = await invokeTauri<ImageGenerationResult>("generate_image", { request });
    testResult.value = result;
    const firstImage = result.images?.[0];
    if (firstImage?.relativePath) {
      // 后端预览命令只认 {Assistant Space} 前缀，裸相对路径会按进程工作目录解析导致找不到文件
      const preview = await readTransportChatImage({
        path: `{Assistant Space}/${firstImage.relativePath}`,
        maxEdge: 768,
      });
      testPreviewDataUrl.value = String(preview?.dataUrl || "");
    }
    props.setStatusAction(t("config.imageGeneration.testCompleted"));
  } catch (error) {
    testError.value = String(error instanceof Error ? error.message : error || t("config.imageGeneration.testFailed"));
    props.setStatusAction(t("config.imageGeneration.testFailed"));
  } finally {
    testingImage.value = false;
  }
}

async function copyGeneratedMarkdown(markdown: string) {
  const value = String(markdown || "").trim();
  if (!value) return;
  try {
    await writeTransportClipboardText(value);
    props.setStatusAction(t("config.imageGeneration.markdownCopied"));
  } catch (error) {
    testError.value = String(error instanceof Error ? error.message : error || t("config.imageGeneration.copyFailed"));
  }
}

async function copyGeneratedImage(relativePath: string) {
  const value = String(relativePath || "").trim();
  if (!value || copyingImage.value) return;
  copyingImage.value = true;
  try {
    const copied = await copyTransportChatImageToClipboard(`{Assistant Space}/${value}`, testPreviewDataUrl.value);
    if (!copied) {
      props.setStatusAction(t("config.imageGeneration.copyFailed"));
      return;
    }
    props.setStatusAction(t("config.imageGeneration.imageCopied"));
  } catch (error) {
    testError.value = String(error instanceof Error ? error.message : error || t("config.imageGeneration.copyFailed"));
  } finally {
    copyingImage.value = false;
  }
}
</script>
