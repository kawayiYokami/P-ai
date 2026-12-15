<template>
  <div class="flex flex-col gap-4">
    <!-- 扫描摘要 + 重新扫描：本页唯一的操作入口 -->
    <div class="flex flex-wrap items-center justify-between gap-2">
      <span class="text-caption text-base-content/60">
        {{ summaryText }}
      </span>
      <button
        class="btn btn-md btn-ghost gap-1.5 text-base-content/70 hover:text-base-content"
        type="button"
        :disabled="scanning || locked"
        :title="t('config.persona.external.rescan')"
        @click="emit('rescan')"
      >
        <AppIcon name="refresh-cw" class="h-4 w-4" :class="{ 'animate-spin': scanning }" />
        <span>{{ t("config.persona.external.rescan") }}</span>
      </button>
    </div>

    <!-- 首次扫描：骨架占位，不改变已有内容 -->
    <div v-if="scanning && items.length === 0" class="config-grid-auto-sm">
      <div v-for="slot in SKELETON_SLOTS" :key="slot" class="h-28 rounded-box bg-base-300/60"></div>
    </div>

    <!-- 失败且没有任何结果：整块换成错误卡，给重试入口 -->
    <div v-else-if="error && items.length === 0" class="rounded-box border border-error/30 bg-error/5 p-4">
      <div class="flex items-start gap-2 text-sm text-error">
        <AppIcon name="alert-triangle" class="mt-0.5 h-4 w-4 shrink-0" />
        <span class="break-words">{{ t("config.persona.external.scanFailed", { message: error }) }}</span>
      </div>
      <button class="btn btn-md mt-3" type="button" :disabled="scanning || locked" @click="emit('rescan')">
        {{ t("config.persona.external.retry") }}
      </button>
    </div>

    <!-- 一条都没扫到：空状态，不做下载引导 -->
    <div v-else-if="items.length === 0" class="rounded-box border border-dashed border-base-300 bg-base-100 py-12">
      <div class="flex flex-col items-center justify-center gap-2 text-center">
        <AppIcon name="square-terminal" class="h-10 w-10 text-base-content/45" />
        <h3 class="text-sm font-medium opacity-70">{{ t("config.persona.external.empty") }}</h3>
        <p class="text-caption opacity-50">{{ t("config.persona.external.emptyHint") }}</p>
      </div>
    </div>

    <template v-else>
      <!-- 重扫失败但手上有结果：只提示，不拿错误卡顶掉列表 -->
      <div v-if="error" class="rounded-box border border-error/30 bg-error/5 px-3 py-2">
        <div class="flex items-start gap-2 text-xs text-error">
          <AppIcon name="alert-triangle" class="mt-0.5 size-4 shrink-0" />
          <span class="break-words">{{ t("config.persona.external.scanFailed", { message: error }) }}</span>
        </div>
      </div>

      <!-- 扫描结果：可用的在上，检测到但不可用的在下 -->
      <section v-if="availableItems.length > 0" class="flex flex-col gap-2">
        <div class="flex items-center gap-2">
          <span class="text-xs font-semibold text-base-content/70">{{ t("config.persona.external.groupAvailable") }}</span>
          <span class="badge badge-xs badge-ghost">{{ availableItems.length }}</span>
        </div>
        <div class="config-grid-auto-sm items-start">
          <ExternalAgentCard
            v-for="item in availableItems"
            :key="externalAgentKey(item)"
            :item="item"
            :model-key="externalAgentCacheKey(item)"
            @request-models="handleRequestModels"
            @retry-models="handleRetryModels"
            @request-refresh="handleRequestRefresh"
          />
        </div>
      </section>

      <section v-if="unavailableItems.length > 0" class="flex flex-col gap-2">
        <div class="flex items-center gap-2">
          <span class="text-xs font-semibold text-base-content/70">{{ t("config.persona.external.groupUnavailable") }}</span>
          <span class="badge badge-xs badge-ghost">{{ unavailableItems.length }}</span>
        </div>
        <div class="config-grid-auto-sm items-start">
          <ExternalAgentCard
            v-for="item in unavailableItems"
            :key="externalAgentKey(item)"
            :item="item"
            :model-key="externalAgentCacheKey(item)"
            @request-models="handleRequestModels"
            @retry-models="handleRetryModels"
            @request-refresh="handleRequestRefresh"
          />
        </div>
      </section>

      <!-- 本机没装的候选：只回答「PAI 还支持哪几家」，卡片一律禁用态，不参与任何操作 -->
      <section v-if="undetectedItems.length > 0" class="flex flex-col gap-2">
        <div class="flex items-center gap-2">
          <span class="text-xs font-semibold text-base-content/70">{{ t("config.persona.external.groupUndetected") }}</span>
          <span class="badge badge-xs badge-ghost">{{ undetectedItems.length }}</span>
        </div>
        <div class="config-grid-auto-sm items-start">
          <ExternalAgentCard
            v-for="item in undetectedItems"
            :key="externalAgentKey(item)"
            :item="item"
            :model-key="externalAgentCacheKey(item)"
            @request-models="handleRequestModels"
            @retry-models="handleRetryModels"
            @request-refresh="handleRequestRefresh"
          />
        </div>
      </section>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import ExternalAgentCard from "./ExternalAgentCard.vue";
import { externalAgentCacheKey, externalAgentKey } from "./external-agent-key";
import { loadModelEntry } from "./external-agent-model-cache";
import { refreshExternalAgentModels } from "../../../../services/tauri-api";
import type { ExternalAgentScanItem } from "../../../../types/app";

const SKELETON_SLOTS = [1, 2, 3] as const;

const props = withDefaults(defineProps<{
  items: ExternalAgentScanItem[];
  scanning: boolean;
  error: string;
  /** 预览态：数据由外部注入，重新扫描不发 IPC，按钮禁用 */
  locked?: boolean;
}>(), {
  error: "",
  locked: false,
});

const emit = defineEmits<{
  (e: "rescan"): void;
}>();

const { t } = useI18n();

// 三组：能用的、装了但跑不起来的、本机没装的。
//   available: true   → 装了且能用
//   available: false 且 detected: true  → 装了但跑不起来（版本探测失败 / 超时）
//   detected: false   → 本机没有这个程序，只作为「PAI 支持这一家」的信息出现
const availableItems = computed(() => props.items.filter((item) => item.available));
const unavailableItems = computed(() => props.items.filter((item) => item.detected && !item.available));
const undetectedItems = computed(() => props.items.filter((item) => !item.detected));

// 模型发现统一在这里发起并缓存，卡片只负责渲染与 emit key
const itemsByCacheKey = computed(() => {
  const map = new Map<string, ExternalAgentScanItem>();
  for (const item of props.items) map.set(externalAgentCacheKey(item), item);
  return map;
});

function loadModels(key: string, force: boolean) {
  const item = itemsByCacheKey.value.get(key);
  // 跑不起来的外部智能体没必要为它跑一次最长 20 秒的发现
  if (!item || !item.available) return;
  void loadModelEntry(key, { backend: item.backend, program: item.program }, refreshExternalAgentModels, { force });
}

// 具名处理函数：模板里不生成每次渲染都新建的闭包（AGENTS F4）
function handleRequestModels(key: string) {
  loadModels(key, false);
}

function handleRetryModels(key: string) {
  loadModels(key, true);
}

/** 卡片启用 / 停用成功后请求刷新：走面板既有的重新扫描入口，让条目快照跟上后端。 */
function handleRequestRefresh() {
  emit("rescan");
}

// 已启用的条目进来就取一次模型（缓存命中时是空操作；版本变化会换 key 自动重取）
watch(
  () => props.items,
  (items) => {
    for (const item of items) {
      if (item.enabledAgentId) loadModels(externalAgentCacheKey(item), false);
    }
  },
  { immediate: true },
);

const summaryText = computed(() => {
  if (props.scanning && props.items.length === 0) return t("config.persona.external.scanning");
  // 失败时摘要不能宣称扫描成功：没有结果就直说失败，有结果则照旧报条数。
  if (props.error && props.items.length === 0) return t("config.persona.external.summaryFailed");
  if (props.items.length === 0) return t("config.persona.external.scanDone");
  // 有结果时这行不讲条数：下面每个分组标题后面已经带了数量，重复报一遍只是噪音。
  // 这里留给真正需要读的那件事——PAI 只是驱动这些外部智能体，不往里塞任何东西。
  return t("config.persona.external.nativeHarnessNotice");
});
</script>
