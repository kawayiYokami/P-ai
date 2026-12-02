<template>
  <div
    class="flex flex-col gap-2.5 rounded-box border border-base-300 bg-base-100 p-4"
    data-external-agent-card
    :data-key="externalAgentKey(item)"
    :data-program="item.program"
  >
    <div class="flex items-start gap-3">
      <div
        class="flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-field bg-base-200"
        :class="item.available ? 'text-base-content/70' : 'text-warning'"
      >
        <!-- 有自己品牌图标的就直接用它：这些 CLI 本来就有品牌标记，不另画也不近似 -->
        <img
          v-if="logoUrl"
          :src="logoUrl"
          alt=""
          :class="{ 'external-agent-logo--mono': logoMonochrome }"
          class="h-6 w-6 object-contain"
          data-external-agent-icon
        />
        <AppIcon v-else :name="item.available ? 'square-terminal' : 'alert-triangle'" class="h-5 w-5" />
      </div>

      <div class="min-w-0 flex-1">
        <div class="truncate text-sm font-semibold">{{ item.displayName }}</div>
        <div class="mt-0.5 truncate font-mono text-caption text-base-content/55">{{ item.program }}</div>
        <p v-if="statusText" class="mt-1.5 text-xs leading-relaxed" :class="item.available ? 'text-base-content/60' : 'text-warning'">
          {{ statusText }}
        </p>
      </div>

      <!-- 开关只管「这条 CLI 是不是一个外部智能体」，模型后到 -->
      <div class="flex shrink-0 items-center gap-1.5 pt-0.5">
        <span v-if="pending" class="loading loading-spinner loading-xs text-base-content/50"></span>
        <input
          ref="toggleRef"
          data-enable-toggle
          type="checkbox"
          class="toggle toggle-sm toggle-primary"
          :checked="enabled"
          :disabled="pending || (!enabled && !item.available)"
          :aria-label="t('config.persona.external.enableToggle', { name: item.displayName })"
          @change="onToggleChange"
        />
      </div>
    </div>

    <!-- 已启用但跑不起来的 CLI 只能停用：不给模型行，也就不会为它跑 20 秒发现 -->
    <p v-if="enabled && !item.available" class="text-caption text-warning">
      {{ t("config.persona.external.unavailableEnabledHint") }}
    </p>

    <ExternalAgentModelRow
      v-if="enabled && item.available"
      :model="model"
      :thinking="thinking"
      :thinking-levels="thinkingLevels"
      :discovery="discovery"
      :provider-label="item.displayName"
      :loading="discoveryLoading"
      :error="discoveryError"
      :saving="pending"
      @commit="onModelCommit"
      @commit-thinking="onThinkingCommit"
      @retry="onRetryModels"
    />

    <p v-if="errorText" class="break-words text-caption text-error" data-card-error>{{ errorText }}</p>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import type { ExternalAgentScanItem } from "../../../../types/app";
import { setExternalAgentEnabled, setExternalAgentModel } from "../../../../services/tauri-api";
import { resolveExternalAgentLogo } from "../../utils/external-agent-logo";
import { externalAgentKey } from "./external-agent-key";
import {
  peekModelEntry,
  peekModelSelection,
  peekThinkingSelection,
  setModelSelection,
  setThinkingSelection,
} from "./external-agent-model-cache";
import ExternalAgentModelRow from "./ExternalAgentModelRow.vue";

const props = defineProps<{
  item: ExternalAgentScanItem;
  /** 模块级缓存 key（backend:program:version）：卡片读写发现状态与已保存选择都靠它 */
  modelKey: string;
}>();

const emit = defineEmits<{
  (e: "request-models", key: string): void;
  (e: "retry-models", key: string): void;
}>();

const { t } = useI18n();

const enabled = ref(!!props.item.enabledAgentId);
const model = ref<string | null>(peekModelSelection(props.modelKey) ?? props.item.model ?? null);
// 档位独立于 model；缓存与扫描项都没有时落 null = 不覆盖 CLI 自己的配置
const thinking = ref<string | null>(
  peekThinkingSelection(props.modelKey) ?? props.item.thinkingLevel ?? null,
);
const toggleRef = ref<HTMLInputElement | null>(null);
/** 品牌图标：前端内置静态资源，三端同一份，不依赖平台 API。取不到就退回通用图标。 */
const logo = computed(() => resolveExternalAgentLogo({ backend: props.item.backend, program: props.item.program }));
const logoUrl = computed(() => logo.value?.url ?? "");
const logoMonochrome = computed(() => logo.value?.monochrome === true);
// 开关与模型保存共用同一道门闩：任何一条在途时，另一条都不能再发请求
const pending = ref(false);
const errorText = ref("");

// 发现状态由面板写在模块级缓存里，卡片只读
const discovery = computed(() => peekModelEntry(props.modelKey).discovery);
const discoveryLoading = computed(() => peekModelEntry(props.modelKey).loading);
const discoveryError = computed(() => peekModelEntry(props.modelKey).error);

// 档位跟着选中的模型走：没选模型、或模型没声明档位时这一行不出现
const thinkingLevels = computed(
  () => discovery.value?.models.find((option) => option.id === model.value)?.thinkingLevels ?? [],
);

// 扫描只做路径解析、不启动对方的进程，所以扫描结果里通常没有版本号。
// 没有就不显示这一行——「取不到版本号」是实现细节，不是用户要去处理的问题。
const statusText = computed(() => {
  const version = String(props.item.version || "").trim();
  if (!version) return "";
  return props.item.available ? version : `${version} · ${t("config.persona.external.unavailableHint")}`;
});

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function applyEnabled(next: boolean) {
  if (pending.value) return;
  const previous = enabled.value;
  const previousModel = model.value;
  const previousThinking = thinking.value;
  // 乐观更新：开关先动，失败再回滚
  enabled.value = next;
  pending.value = true;
  errorText.value = "";
  try {
    await setExternalAgentEnabled({
      backend: props.item.backend,
      program: props.item.program,
      displayName: props.item.displayName,
      model: next ? model.value : null,
      thinkingLevel: next ? thinking.value : null,
      enabled: next,
    });
    if (next) {
      setModelSelection(props.modelKey, model.value);
      setThinkingSelection(props.modelKey, thinking.value);
      emit("request-models", props.modelKey);
    } else {
      // 停用后库里只留 enabled: false，选择值清空，下次启用不会带着旧值提交
      setModelSelection(props.modelKey, null);
      setThinkingSelection(props.modelKey, null);
      model.value = previousModel;
      thinking.value = previousThinking;
    }
  } catch (error) {
    enabled.value = previous;
    if (toggleRef.value) toggleRef.value.checked = previous;
    errorText.value = errorMessage(error);
  } finally {
    pending.value = false;
  }
}

function onToggleChange(event: Event) {
  void applyEnabled((event.target as HTMLInputElement).checked);
}

// 换模型后档位可能不再适用：落回空值（不覆盖 CLI 配置）
function thinkingFor(nextModel: string | null): string | null {
  if (!thinking.value) return null;
  const levels = discovery.value?.models.find((option) => option.id === nextModel)?.thinkingLevels ?? [];
  return levels.some((level) => level.value === thinking.value) ? thinking.value : null;
}

// 模型与档位一起提交，仍然只在选完下拉 / 输入框失焦时发一次请求
async function saveSelection(nextModel: string | null, nextThinking: string | null) {
  if (pending.value || !enabled.value) return;
  const agentId = String(props.item.enabledAgentId || "").trim();
  if (!agentId) return;
  const previousModel = model.value;
  const previousThinking = thinking.value;
  model.value = nextModel;
  thinking.value = nextThinking;
  pending.value = true;
  errorText.value = "";
  try {
    // 只改这条智能体的默认模型，不走「启用」那条命令：启用会按扫描结果里的程序名
    // 把已有的完整路径改写掉，程序的记录一变，正在跑的会话就认不出是同一个执行者，
    // 续接跟着断。这里只写模型与档位。
    await setExternalAgentModel({ agentId, model: nextModel, thinkingLevel: nextThinking });
    setModelSelection(props.modelKey, nextModel);
    setThinkingSelection(props.modelKey, nextThinking);
  } catch (error) {
    model.value = previousModel;
    thinking.value = previousThinking;
    // 失败也要把缓存退回原值，否则面板重挂会显示一个没存进去的选择
    setModelSelection(props.modelKey, previousModel);
    setThinkingSelection(props.modelKey, previousThinking);
    errorText.value = errorMessage(error);
  } finally {
    pending.value = false;
  }
}

function onModelCommit(value: string | null) {
  if (value === model.value) return;
  void saveSelection(value, thinkingFor(value));
}

function onThinkingCommit(value: string | null) {
  if (value === thinking.value) return;
  void saveSelection(model.value, value);
}

function onRetryModels() {
  emit("retry-models", props.modelKey);
}

// 重新扫描后条目与 key 都可能变（版本换了），相当于一张新卡：从缓存/扫描项重新取初值
watch(
  () => props.modelKey,
  () => {
    if (pending.value) return;
    model.value = peekModelSelection(props.modelKey) ?? props.item.model ?? null;
    thinking.value = peekThinkingSelection(props.modelKey) ?? props.item.thinkingLevel ?? null;
  },
);

// 开关与模型跟随外部状态，但不要覆盖正在提交的乐观值
watch(
  () => props.item.enabledAgentId,
  (value) => {
    if (pending.value) return;
    enabled.value = !!value;
  },
);

watch(
  () => props.item.model,
  (value) => {
    if (pending.value) return;
    model.value = peekModelSelection(props.modelKey) ?? value ?? null;
  },
);
</script>

<style scoped>
/* 单色品牌标记（claude / codex / opencode / kimi / trae / devin）的 SVG 里没有 fill，
   默认渲染成黑色；深色主题下会沉进底色，等于这张卡没有图标。只在这几套深色主题下反相。
   新增深色主题时把它的 [data-theme] 名字加进来（主题清单在 src/style.css 的 @plugin 里）。 */
:global(html[data-theme="dark"]) .external-agent-logo--mono,
:global(html[data-theme="crimson"]) .external-agent-logo--mono,
:global(html[data-theme="forest"]) .external-agent-logo--mono,
:global(html[data-theme="dracula"]) .external-agent-logo--mono,
:global(html[data-theme="business"]) .external-agent-logo--mono,
:global(html[data-theme="dim"]) .external-agent-logo--mono {
  filter: invert(1);
}
</style>
