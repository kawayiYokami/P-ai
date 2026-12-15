<template>
  <div class="flex flex-col gap-1.5" data-external-model-row>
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
         用户会以为「以后能选」，其实这个外部智能体根本没有模型这个概念 -->
    <div v-else-if="discovery && !discovery.supported" class="flex items-center gap-2">
      <span class="shrink-0 text-xs text-base-content/60">{{ t("config.persona.external.model") }}</span>
      <span class="min-w-0 flex-1 text-caption text-base-content/50">{{ t("config.persona.external.modelUnsupportedHint") }}</span>
      <!-- 「不支持」是本地探测的结论，外部智能体升级后可能变：留一个强制重查的出口，别让它卡到重启应用 -->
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
               不另造原生 select。数据源换成外部智能体自报的模型清单（见 pickerProviders）。 -->
          <ApiConfigPicker
            data-model-select
            class="min-w-0 flex-1"
            :model-value="pickerValue"
            :api-providers="pickerProviders"
            model-reasoning-efforts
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
  /** 外部智能体的展示名：选择器里当供应商名，让模型项显示成「opencode/xxx」而不是一串裸 id。 */
  providerLabel: string;
  loading: boolean;
  error: string;
  saving: boolean;
}>();

const emit = defineEmits<{
  /** 模型与档位一起交出去：选择器里它们本来就是同一个端点 id 的两段 */
  (e: "commit-selection", model: string | null, thinking: string | null): void;
  (e: "retry"): void;
}>();

const { t } = useI18n();

const manualMode = ref(false);
const draft = ref(props.model ?? "");

const hasNoModels = computed(() => !!props.discovery && props.discovery.models.length === 0);

/**
 * 选择器用的是端点 id（`供应商::模型::档位`），外部智能体的模型是裸 id。
 * 两边在这一层对齐：这一个外部智能体就是选择器里的唯一一个「供应商」。
 */
const PICKER_PROVIDER_ID = "external-agent";
/** 端点 id 的档位段取这个值 = 不覆盖外部智能体自己的配置 */
const NO_EFFORT = "default";

const pickerValue = computed(() =>
  props.model ? toEndpointId(props.model, props.thinking || NO_EFFORT) : "",
);

/** 原始模型 id + 档位 → 选择器的端点 id。分组来自 id 自带的斜杠前缀。 */
function toEndpointId(model: string, effort: string): string {
  const slash = model.indexOf("/");
  const group = slash > 0 ? model.slice(0, slash) : "";
  const name = slash > 0 ? model.slice(slash + 1) : model;
  return apiEndpointId(`${PICKER_PROVIDER_ID}:${group || "_"}`, name, effort || NO_EFFORT);
}

/** 端点 id → 原始模型 id 与档位（把斜杠前缀拼回去）。 */
function parseEndpointId(value: string): { model: string | null; thinking: string | null } {
  const raw = String(value || "");
  if (!raw) return { model: null, thinking: null };
  const prefix = `${PICKER_PROVIDER_ID}:`;
  if (!raw.startsWith(prefix)) return { model: raw, thinking: null };
  const rest = raw.slice(prefix.length);
  const sep = rest.indexOf("::");
  if (sep < 0) return { model: raw, thinking: null };
  const group = rest.slice(0, sep);
  const tail = rest.slice(sep + 2);
  // 尾部是 `模型::档位`：档位段取最后一个 `::` 之后的内容
  const lastSep = tail.lastIndexOf("::");
  const name = lastSep < 0 ? tail : tail.slice(0, lastSep);
  const effort = lastSep < 0 ? NO_EFFORT : tail.slice(lastSep + 2);
  return {
    model: group === "_" ? name : `${group}/${name}`,
    thinking: effort && effort !== NO_EFFORT ? effort : null,
  };
}

/** 模型 id 拆成「斜杠前缀 → 分组名」与「斜杠后面 → 模型名」。 */
function splitModelId(id: string): { group: string; name: string } {
  const slash = id.indexOf("/");
  return slash > 0
    ? { group: id.slice(0, slash), name: id.slice(slash + 1) }
    : { group: "", name: id };
}

/**
 * 一个模型项。档位是模型自己的属性：选择器把它们摊成同一模型下的多个端点，
 * 选中后档位跟着端点 id 一起回来，不再单独给一个下拉。
 * `default` = 不覆盖外部智能体自己的配置。
 *
 * `displayName` 是备注名（外部智能体自报的商品名，如 `Qwen4-Max`）：选择器的模型名与触发器
 * 一律优先用它，否则界面上露出来的是 `qmodel_latest` 这类内部键名。
 */
function pickerModelItem(
  name: string,
  levels: ExternalAgentThinkingLevel[],
  displayName?: string,
): ApiModelConfigItem {
  const efforts = (levels || []).map((level) => String(level?.value || "").trim()).filter(Boolean);
  return {
    model: name,
    displayName,
    enableImage: false,
    enableTools: false,
    temperature: 0,
    contextWindowTokens: 0,
    reasoningEfforts: [NO_EFFORT, ...efforts],
  };
}

/**
 * 备注名只在外部智能体真的报了名字时才写：`label` 与 `id` 相同说明对端没给 `name`
 * （后端已按 id 回退，见 `parse_acp_models_block`），这种情况下没有备注名，
 * 留空让选择器按模型 id 显示，别把 id 原样再抄一遍当名字。
 */
function modelDisplayName(option: { id: string; label?: string }): string | undefined {
  const label = String(option?.label || "").trim();
  const id = String(option?.id || "").trim();
  return label && label !== id ? label : undefined;
}

/**
 * 把外部智能体自报的模型清单包成选择器要的「分组 → 模型」两层结构。
 *
 * 分组来自模型 id 自带的斜杠：`google-vertex/claude-opus-5@default` 里
 * `google-vertex` 是分组名、斜杠后面才是模型名。这类外部智能体（opencode 的
 * 供应商前缀就是这样）把分组信息编在 id 里，不额外提供供应商维度。
 * 不带斜杠的模型归到同一组，组名用外部智能体自己的展示名。
 *
 * 当前选中的值不在候选里时（手填过、或外部智能体升级后清单变了）也要塞进去：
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
    const { group, name } = splitModelId(id);
    const list = buckets.get(group) ?? [];
    list.push(pickerModelItem(name, option.thinkingLevels, modelDisplayName({ id, label: option.label })));
    buckets.set(group, list);
  }

  // 当前值不在候选里：按它自己的斜杠前缀补进去，保证触发器显示的是它本身
  if (props.model && !reported.some((option) => option.id === props.model)) {
    const { group, name } = splitModelId(String(props.model));
    const list = buckets.get(group) ?? [];
    list.push(pickerModelItem(name, props.thinkingLevels));
    buckets.set(group, list);
  }

  const fallbackName = String(props.providerLabel || "").trim() || t("config.persona.external.model");
  return Array.from(buckets.entries()).map(([group, models]) => ({
    id: `${PICKER_PROVIDER_ID}:${group || "_"}`,
    // 组名就是斜杠前缀本身；没有前缀的那一组用外部智能体展示名（空标题会让菜单退回去显示内部 id）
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

/**
 * 端点 id → 模型与档位。解析只有一处（`parseEndpointId`），这里不再手拼前缀。
 * 档位段为 `default` 时交 null，表示不覆盖外部智能体自己的配置。
 */
function onPickerChange(value: string) {
  const parsed = parseEndpointId(value);
  if (parsed.model === (props.model ?? null) && parsed.thinking === (props.thinking ?? null)) return;
  emit("commit-selection", parsed.model, parsed.thinking);
}

function onDraftInput(event: Event) {
  draft.value = (event.target as HTMLInputElement).value;
}

/** 手填的模型没有候选档位：档位按新模型的清单复核，不适用就落回「不覆盖」。 */
function commitDraft() {
  const next = draft.value.trim() || null;
  if (next === (props.model ?? null)) return;
  emit("commit-selection", next, thinkingFor(next));
}

/** 换模型后档位可能不再适用：落回空值（不覆盖外部智能体配置）。 */
function thinkingFor(nextModel: string | null): string | null {
  if (!props.thinking) return null;
  const levels = props.discovery?.models.find((option) => option.id === nextModel)?.thinkingLevels ?? [];
  return levels.some((level) => level.value === props.thinking) ? props.thinking : null;
}

function switchToManual() {
  draft.value = props.model ?? "";
  manualMode.value = true;
}

function switchToList() {
  manualMode.value = false;
}
</script>
