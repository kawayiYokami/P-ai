<template>
  <div class="flex flex-col gap-1.5 border-t border-base-300/60 pt-2.5" data-external-model-row>
    <!-- 加载态只管这一行，不挡开关 -->
    <div v-if="loading" class="flex items-center gap-1.5 text-caption text-base-content/50">
      <span class="loading loading-spinner loading-xs"></span>
      <span>{{ t("config.persona.external.modelLoading") }}</span>
    </div>

    <!-- 读取失败：跟「不支持」区分开，给重试入口 -->
    <div v-else-if="error" class="flex items-center gap-2 text-caption text-error">
      <span class="min-w-0 break-words">{{ t("config.persona.external.modelLoadFailed", { message: error }) }}</span>
      <button class="btn btn-ghost btn-xs shrink-0" type="button" @click="emit('retry')">
        {{ t("config.persona.external.retry") }}
      </button>
    </div>

    <!-- 不支持按智能体选模型：不给控件。摆一个禁用的下拉只是视觉噪音，
         用户会以为「以后能选」，其实这个 CLI 根本没有模型这个概念 -->
    <div v-else-if="discovery && !discovery.supported" class="flex items-center gap-2">
      <span class="shrink-0 text-xs text-base-content/60">{{ t("config.persona.external.model") }}</span>
      <span class="min-w-0 flex-1 text-caption text-base-content/50">{{ t("config.persona.external.modelUnsupportedHint") }}</span>
      <!-- 「不支持」是本地探测的结论，CLI 升级后可能变：留一个强制重查的出口，别让它卡到重启应用 -->
      <button
        class="btn btn-ghost btn-xs shrink-0"
        type="button"
        data-recheck-models
        :disabled="loading"
        :title="t('config.persona.external.recheckModels')"
        @click="emit('retry')"
      >
        {{ t("config.persona.external.recheckModels") }}
      </button>
    </div>

    <template v-else-if="discovery">
      <div class="flex items-center gap-2">
        <span class="shrink-0 text-xs text-base-content/60">{{ t("config.persona.external.model") }}</span>

        <!-- 没有候选模型：只能手填 -->
        <input
          v-if="hasNoModels || manualMode"
          data-model-input
          type="text"
          class="input input-sm h-8 min-w-0 flex-1 text-xs"
          :value="draft"
          :placeholder="t('config.persona.external.modelPlaceholder')"
          :aria-label="t('config.persona.external.model')"
          :disabled="saving"
          @input="onDraftInput"
          @blur="commitDraft"
          @keydown.enter.prevent="commitDraft"
        />

        <template v-else>
          <!-- 与聊天面板、供应商配置共用同一个选择器：同一套搜索、键盘操作与主题跟随，
               不另造原生 select。数据源换成本机 CLI 自报的模型清单（见 pickerProviders）。 -->
          <ApiConfigPicker
            data-model-select
            class="min-w-0 flex-1"
            :model-value="pickerValue"
            :api-providers="pickerProviders"
            :placeholder="t('config.persona.external.modelPlaceholder')"
            variant="field"
            size="sm"
            :disabled="saving"
            @update:model-value="onPickerChange"
          />
          <button
            class="btn btn-ghost btn-xs shrink-0"
            type="button"
            :disabled="saving"
            :title="t('config.persona.external.manualInput')"
            @click="switchToManual"
          >
            {{ t("config.persona.external.manualInput") }}
          </button>
        </template>

        <button
          v-if="manualMode && !hasNoModels"
          class="btn btn-ghost btn-xs shrink-0"
          type="button"
          :disabled="saving"
          :title="t('config.persona.external.pickFromList')"
          @click="switchToList"
        >
          {{ t("config.persona.external.pickFromList") }}
        </button>
      </div>

      <!-- 档位是独立维度：选中模型的 thinkingLevels 非空才出现，空值表示不覆盖 CLI 配置 -->
      <div v-if="thinkingLevels.length > 0" class="flex items-center gap-2">
        <span class="shrink-0 text-xs text-base-content/60">{{ t("config.persona.external.thinking") }}</span>
        <select
          data-thinking-select
          class="select select-sm h-8 min-w-0 flex-1 text-xs"
          :value="thinking ?? ''"
          :disabled="saving"
          :aria-label="t('config.persona.external.thinking')"
          @change="onThinkingChange"
        >
          <option value="">{{ t("config.persona.external.thinkingDefault") }}</option>
          <option v-for="level in thinkingLevels" :key="level.value" :value="level.value">{{ level.label }}</option>
        </select>
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type {
  ApiModelConfigItem,
  ApiProviderConfigItem,
  ExternalAgentModelDiscovery,
  ExternalAgentThinkingLevel,
} from "../../../../types/app";
import ApiConfigPicker from "../../components/ApiConfigPicker.vue";
import { apiEndpointId } from "../../utils/api-endpoint-id";

const props = defineProps<{
  model: string | null;
  thinking: string | null;
  thinkingLevels: ExternalAgentThinkingLevel[];
  discovery: ExternalAgentModelDiscovery | null;
  /** CLI 的展示名：选择器里当供应商名，让模型项显示成「opencode/xxx」而不是一串裸 id。 */
  providerLabel: string;
  loading: boolean;
  error: string;
  saving: boolean;
}>();

const emit = defineEmits<{
  (e: "commit", value: string | null): void;
  (e: "commit-thinking", value: string | null): void;
  (e: "retry"): void;
}>();

const { t } = useI18n();

const manualMode = ref(false);
const draft = ref(props.model ?? "");

const hasNoModels = computed(() => !!props.discovery && props.discovery.models.length === 0);

/**
 * 选择器用的是端点 id（`供应商::模型::档位`），外部 CLI 的模型是裸 id。
 * 两边在这一层对齐：这一家 CLI 就是选择器里的唯一一个「供应商」。
 */
const PICKER_PROVIDER_ID = "external-agent";
const PICKER_EFFORT = "default";

const pickerValue = computed(() => (props.model ? toEndpointId(props.model) : ""));

/** 原始模型 id → 选择器的端点 id。分组来自 id 自带的斜杠前缀。 */
function toEndpointId(model: string): string {
  const slash = model.indexOf("/");
  const group = slash > 0 ? model.slice(0, slash) : "";
  const name = slash > 0 ? model.slice(slash + 1) : model;
  return apiEndpointId(`${PICKER_PROVIDER_ID}:${group || "_"}`, name, PICKER_EFFORT);
}

/** 端点 id → 原始模型 id（把斜杠前缀拼回去）。 */
function fromEndpointId(value: string): string | null {
  const raw = String(value || "");
  if (!raw) return null;
  const prefix = `${PICKER_PROVIDER_ID}:`;
  if (!raw.startsWith(prefix)) return raw;
  const rest = raw.slice(prefix.length);
  const sep = rest.indexOf("::");
  if (sep < 0) return raw;
  const group = rest.slice(0, sep);
  let name = rest.slice(sep + 2);
  const suffix = `::${PICKER_EFFORT}`;
  if (name.endsWith(suffix)) name = name.slice(0, -suffix.length);
  return group === "_" ? name : `${group}/${name}`;
}

/**
 * 把 CLI 自报的模型清单包成选择器要的「分组 → 模型」两层结构。
 *
 * 分组来自模型 id 自带的斜杠：`google-vertex/claude-opus-5@default` 里
 * `google-vertex` 是分组名、斜杠后面才是模型名。这类 CLI（opencode 的
 * 供应商前缀就是这样）把分组信息编在 id 里，不额外提供供应商维度。
 * 不带斜杠的模型归到同一组，组名用 CLI 自己的展示名。
 *
 * 当前选中的值不在候选里时（手填过、或 CLI 升级后清单变了）也要塞进去：
 * 选择器的触发器在找不到对应项时会退回去显示原始 id，那串带 `::` 的端点 id
 * 不该出现在界面上。
 */
const pickerProviders = computed<ApiProviderConfigItem[]>(() => {
  const reported = props.discovery?.models ?? [];
  if (reported.length === 0) return [];

  // 斜杠前缀 → 该组下的模型（模型名已去掉前缀）
  const buckets = new Map<string, ApiModelConfigItem[]>();
  for (const option of reported) {
    const id = String(option.id || "").trim();
    if (!id) continue;
    const slash = id.indexOf("/");
    const group = slash > 0 ? id.slice(0, slash) : "";
    const name = slash > 0 ? id.slice(slash + 1) : id;
    const list = buckets.get(group) ?? [];
    list.push({
      model: name,
      enableImage: false,
      enableTools: false,
      temperature: 0,
      contextWindowTokens: 0,
    });
    buckets.set(group, list);
  }

  // 当前值不在候选里：按它自己的斜杠前缀补进去，保证触发器显示的是它本身
  if (props.model && !reported.some((option) => option.id === props.model)) {
    const id = String(props.model);
    const slash = id.indexOf("/");
    const group = slash > 0 ? id.slice(0, slash) : "";
    const name = slash > 0 ? id.slice(slash + 1) : id;
    const list = buckets.get(group) ?? [];
    list.push({
      model: name,
      enableImage: false,
      enableTools: false,
      temperature: 0,
      contextWindowTokens: 0,
    });
    buckets.set(group, list);
  }

  const fallbackName = String(props.providerLabel || "").trim() || t("config.persona.external.model");
  return Array.from(buckets.entries()).map(([group, models]) => ({
    id: `${PICKER_PROVIDER_ID}:${group || "_"}`,
    // 组名就是斜杠前缀本身；没有前缀的那一组用 CLI 展示名（空标题会让菜单退回去显示内部 id）
    name: group || fallbackName,
    requestFormat: "openai" as const,
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: false,
    baseUrl: "",
    apiKeys: [],
    cachedModelOptions: [],
    models,
  }));
});

watch(
  () => props.model,
  (value) => {
    draft.value = value ?? "";
  },
  { immediate: true },
);

/** 端点 id → 裸模型 id。解析只有一处（`fromEndpointId`），这里不再手拼前缀。 */
function onPickerChange(value: string) {
  emit("commit", fromEndpointId(value));
}

function onDraftInput(event: Event) {
  draft.value = (event.target as HTMLInputElement).value;
}

function commitDraft() {
  const next = draft.value.trim();
  if ((next || null) === (props.model ?? null)) return;
  emit("commit", next || null);
}

function switchToManual() {
  draft.value = props.model ?? "";
  manualMode.value = true;
}

function switchToList() {
  manualMode.value = false;
}

function onThinkingChange(event: Event) {
  emit("commit-thinking", (event.target as HTMLSelectElement).value || null);
}
</script>
