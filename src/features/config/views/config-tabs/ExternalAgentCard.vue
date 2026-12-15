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
        :class="item.available ? 'text-base-content/70' : item.detected ? 'text-warning' : 'text-base-content/45'"
      >
        <!-- 有自己品牌图标的就直接用它：这些外部智能体本来就有品牌标记，不另画也不近似 -->
        <img
          v-if="logoUrl"
          :src="logoUrl"
          alt=""
          :class="{ 'external-agent-logo--mono': logoMonochrome }"
          class="h-6 w-6 object-contain"
          data-external-agent-icon
        />
        <AppIcon
          v-else
          :name="item.available || !item.detected ? 'square-terminal' : 'alert-triangle'"
          class="size-4"
        />
      </div>

      <div class="min-w-0 flex-1">
        <div class="truncate text-sm font-semibold">{{ item.displayName }}</div>
        <div class="mt-0.5 truncate font-mono text-caption text-base-content/55">{{ item.program }}</div>
        <p
          v-if="statusText"
          class="mt-1.5 text-xs leading-relaxed"
          :class="item.available ? 'text-base-content/60' : item.detected ? 'text-warning' : 'text-base-content/45'"
        >
          {{ statusText }}
        </p>
      </div>

      <!-- 开关只管「这条扫描项是不是一个外部智能体」，模型后到 -->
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

    <!-- 版本与一键更新：六个版本字段只在「检查」返回里有值，未检查是正常状态，不是错误 -->
    <div
      v-if="showVersionRow"
      class="flex flex-wrap items-center gap-x-2 gap-y-1 text-caption text-base-content/60"
      data-version-row
    >
      <span data-version-current>{{ versionCurrentText }}</span>
      <span v-if="latestVersionLabel" class="text-base-content/45" data-version-latest>{{ latestVersionLabel }}</span>
      <button
        v-if="showCheckAction"
        data-check-update
        type="button"
        class="btn btn-xs btn-ghost gap-1 px-2 text-base-content/70"
        :disabled="discoveryLoading || pending"
        @click="onCheckUpdate"
      >
        <span v-if="discoveryLoading" class="loading loading-spinner loading-xs"></span>
        <span>{{ discoveryLoading ? t("config.persona.external.checkUpdateRunning") : t("config.persona.external.checkUpdate") }}</span>
      </button>
      <button
        v-if="showUpdateAction"
        data-update-button
        type="button"
        class="btn btn-xs btn-primary gap-1"
        :disabled="updateBusy || pending"
        @click="onUpdateClick"
      >
        <span v-if="updateBusy" class="loading loading-spinner loading-xs"></span>
        <span>{{ t("config.persona.external.updateAction") }}</span>
      </button>
    </div>
    <p v-if="unsupportedText" class="text-caption text-base-content/45" data-update-unsupported>{{ unsupportedText }}</p>
    <p v-if="updateNotice" class="text-caption text-success" data-update-notice>{{ updateNotice }}</p>
    <p v-if="updateError" class="break-words text-caption text-error" data-update-error>{{ updateError }}</p>

    <!-- 已启用但跑不起来的外部智能体只能停用：不给模型行，也就不会为它跑 20 秒发现 -->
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
      @commit-selection="onSelectionCommit"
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
import { useExternalAgentUpdate } from "./use-external-agent-update";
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
  /** 启用 / 停用成功后请面板重扫一次，把 enabledAgentId 与绑定模型同步回条目 */
  (e: "request-refresh"): void;
}>();

const { t } = useI18n();

const enabled = ref(!!props.item.enabledAgentId);
/**
 * 当前这条外部智能体对应的人格 id。
 *
 * 刚打开开关时扫描条目还是「未启用」的旧快照，props.item.enabledAgentId 为空；
 * 启用回执会带回 id，先落在本地，用户紧接着改模型也能立刻保存，不用等重扫回来。
 */
const agentId = ref<string | null>(props.item.enabledAgentId ?? null);
const model = ref<string | null>(peekModelSelection(props.modelKey) ?? props.item.model ?? null);
// 档位独立于 model；缓存与扫描项都没有时落 null = 不覆盖外部智能体自己的配置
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
// 能用的行：版本由下面的版本行统一显示（优先用「检查」返回的版本），这里不再重复报一次，
// 否则同一张卡上会出现两个版本号，一旦扫描值与检查值不一致就会自相矛盾。
const statusText = computed(() => {
  if (!props.item.detected) return "";
  if (props.item.available) return "";
  const version = String(props.item.version || "").trim();
  return version ? `${version} · ${t("config.persona.external.unavailableHint")}` : t("config.persona.external.unavailableHint");
});

// ── 版本与一键更新 ──────────────────────────────────────────────
// 六项版本信息只由「检查」（refresh_external_agent_models）返回；`checked` 为假时
// 说明这一行还没查过，界面显示「未检查」，不把它当错误。
const { updating: updateBusy, errorText: updateError, noticeText: updateNotice, update: runUpdate } =
  useExternalAgentUpdate();

const checked = computed(() => !!discovery.value);
const installedVersionText = computed(() => String(discovery.value?.installedVersion || "").trim());
const latestVersionText = computed(() => String(discovery.value?.latestVersion || "").trim());
// 版本行只在「装了且能用」的行出现：跑不起来 / 没装的行没有可升级对象
const showVersionRow = computed(() => props.item.detected && props.item.available);
const canUpdate = computed(() => showVersionRow.value && discovery.value?.canUpdate === true);
const showUpdateAction = computed(() => canUpdate.value);
// 还没查过的行给一个显式入口：不点就不跑发现（一次发现可能启动对方进程，最长 20 秒）
const showCheckAction = computed(() => showVersionRow.value && !checked.value);
const versionCurrentText = computed(() => {
  const version = installedVersionText.value || String(props.item.version || "").trim();
  return version
    ? t("config.persona.external.version", { version })
    : t("config.persona.external.versionUnchecked");
});
const latestVersionLabel = computed(() =>
  latestVersionText.value ? t("config.persona.external.versionLatest", { version: latestVersionText.value }) : "",
);
const unsupportedText = computed(() => {
  if (!checked.value || canUpdate.value) return "";
  // 能升级时后端不给原因；给了原因就照实显示，不弹窗
  return String(discovery.value?.unsupportedReason || "").trim();
});

function onCheckUpdate() {
  emit("retry-models", props.modelKey);
}

async function onUpdateClick() {
  const result = await runUpdate(props.item.program, {
    updateCommand: String(discovery.value?.updateCommand || ""),
    admin: discovery.value?.admin === true,
  });
  // 不管升没升，都重探一次：版本、最新版本、能否升级都可能已经变了
  if (result) emit("retry-models", props.modelKey);
}

// 后端外部智能体命令已迁结构化错误：失败值形如 { kind, ... }，展示层按 kind 出文案。
const EXTERNAL_AGENT_ERROR_TEXT: Record<string, string> = {
  agentNotFound: "找不到这个智能体。",
  notExternalAgent: "这个智能体不是外部智能体。",
  cliNotFound: "找不到这个外部智能体。",
  storage: "读写外部智能体配置失败。",
};

function errorMessage(error: unknown): string {
  if (error && typeof error === "object" && !(error instanceof Error)) {
    const kind = String((error as { kind?: unknown }).kind || "").trim();
    if (kind) return EXTERNAL_AGENT_ERROR_TEXT[kind] || kind;
  }
  return error instanceof Error ? error.message : String(error);
}

async function applyEnabled(next: boolean) {
  if (pending.value) return;
  const previous = enabled.value;
  // 乐观更新：开关先动，失败再回滚
  enabled.value = next;
  pending.value = true;
  errorText.value = "";
  try {
    const outcome = await setExternalAgentEnabled({
      backend: props.item.backend,
      program: props.item.program,
      displayName: props.item.displayName,
      model: next ? model.value : null,
      thinkingLevel: next ? thinking.value : null,
      enabled: next,
    });
    if (next) {
      // 回执带回的人格 id 是后续改模型的目标；旧版回执没有该字段时仍由重扫补上
      agentId.value = outcome?.agentId ?? agentId.value ?? null;
      setModelSelection(props.modelKey, model.value);
      setThinkingSelection(props.modelKey, thinking.value);
      emit("request-models", props.modelKey);
    } else {
      agentId.value = null;
      // 停用后库里只留 enabled: false，选择值清空，下次启用不会带着旧值提交
      setModelSelection(props.modelKey, null);
      setThinkingSelection(props.modelKey, null);
      model.value = null;
      thinking.value = null;
    }
    // 让外部列表重扫一次，同步条目上的 enabledAgentId / 模型快照；
    // 否则切走再回来开关会按旧快照显示成未启用。
    emit("request-refresh");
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

// 换模型后档位可能不再适用：这条判断跟着模型行走（它在选择器那一层就知道新模型的档位清单）

// 模型与档位一起提交，仍然只在选完下拉 / 输入框失焦时发一次请求
async function saveSelection(nextModel: string | null, nextThinking: string | null) {
  if (pending.value || !enabled.value) return;
  const targetAgentId = String(agentId.value || props.item.enabledAgentId || "").trim();
  if (!targetAgentId) return;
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
    await setExternalAgentModel({ agentId: targetAgentId, model: nextModel, thinkingLevel: nextThinking });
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

// 模型与档位是同一个端点 id 的两段，一起提交，只在选完下拉 / 输入框失焦时发一次请求
function onSelectionCommit(nextModel: string | null, nextThinking: string | null) {
  if (nextModel === model.value && nextThinking === thinking.value) return;
  void saveSelection(nextModel, nextThinking);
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
    agentId.value = value ?? null;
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
