<template>
  <!--
    外部智能体的模型行：数据源是本机 CLI 自报的模型清单，选择器复用 ApiConfigPicker。
    分组来自模型 id 自带的斜杠前缀（`google-vertex/xxx`），没有斜杠的归到 CLI 自己那一组。
  -->
  <div
    class="relative flex h-[520px] flex-col overflow-hidden rounded-box border border-base-300 bg-base-100"
    :style="{ width: `min(${demoWidth}px, 100%)` }"
  >
    <div class="flex flex-wrap items-center gap-3 border-b border-base-300 px-3 py-2 text-xs">
      <label class="flex items-center gap-1">
        宽度
        <select v-model.number="demoWidth" class="select select-bordered select-xs">
          <option :value="420">420</option>
          <option :value="560">560</option>
          <option :value="720">720</option>
        </select>
      </label>
      <label class="flex items-center gap-1">
        模型清单
        <select v-model="demoCase" class="select select-bordered select-xs">
          <option value="slash">带斜杠前缀（opencode）</option>
          <option value="plain">不带斜杠（claude）</option>
          <option value="custom">手填值不在候选里</option>
        </select>
      </label>
      <label class="flex items-center gap-1">
        状态
        <select v-model="demoState" class="select select-bordered select-xs">
          <option value="ready">有候选</option>
          <option value="empty">无候选（只能手填）</option>
          <option value="unsupported">不支持按智能体选</option>
          <option value="loading">加载中</option>
          <option value="error">读取失败</option>
        </select>
      </label>
    </div>

    <div class="min-h-0 flex-1 p-4">
      <ExternalAgentModelRow
        :model="demoModel"
        :thinking="demoThinking"
        :thinking-levels="demoThinkingLevels"
        :discovery="demoDiscovery"
        :provider-label="demoProviderLabel"
        :loading="demoState === 'loading'"
        :error="demoState === 'error' ? '连接 CLI 超时（10s）：spawn opencode failed' : ''"
        :saving="false"
        @commit="onCommit"
        @commit-thinking="onCommitThinking"
        @retry="onRetry"
      />
    </div>

    <p class="border-t border-base-300 px-3 py-2 text-xs text-base-content/50">
      数据说明：模型清单是 CLI 自报的原文，斜杠前面那段当分组名、后面才是模型名；没有斜杠的模型归到 CLI 自己那一组。
      选择器与供应商配置页是同一个组件，搜索、键盘操作、主题跟随都一致。
      档位不是独立下拉：它跟着模型进同一个选择器，切到多档模型时面板保持打开，底部那一条就是档位。
      交互被 mock：选择只停在界面上，不写库、不发请求。
    </p>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import type { ExternalAgentModelDiscovery, ExternalAgentThinkingLevel } from "../../../../types/app";
import ExternalAgentModelRow from "./ExternalAgentModelRow.vue";

const demoWidth = ref(560);

const demoCase = ref<"slash" | "plain" | "custom">(
  (new URLSearchParams(window.location.search).get("case") as "slash" | "plain" | "custom") || "slash",
);
const demoState = ref<"ready" | "empty" | "unsupported" | "loading" | "error">("ready");

/** 真实 CLI 自报的模型 id 原文：斜杠前缀就是分组，不做任何加工。 */
const THINKING: ExternalAgentThinkingLevel[] = [
  { value: "low", label: "低" },
  { value: "high", label: "高" },
];

const SLASH_MODELS: ExternalAgentModelDiscovery = {
  supported: true,
  models: [
    { id: "google-vertex/claude-fable-5-1@default", label: "Claude Fable 5.1", isDefault: true, thinkingLevels: [] },
    { id: "google-vertex/claude-opus-5", label: "Claude Opus 5", thinkingLevels: [] },
    { id: "sonnet", label: "Sonnet", thinkingLevels: THINKING },
    { id: "opus", label: "Opus", thinkingLevels: THINKING },
    { id: "haiku", label: "Haiku", thinkingLevels: [] },
  ],
};

const PLAIN_MODELS: ExternalAgentModelDiscovery = {
  supported: true,
  models: [
    { id: "opus", label: "Opus", isDefault: true, thinkingLevels: [] },
    { id: "sonnet", label: "Sonnet", thinkingLevels: [] },
    { id: "haiku", label: "Haiku", thinkingLevels: [] },
  ],
};

const demoProviderLabel = computed(() => (demoCase.value === "plain" ? "claude" : "opencode"));

const demoModel = ref<string | null>("sonnet");

const demoDiscovery = computed<ExternalAgentModelDiscovery | null>(() => {
  if (demoState.value === "loading" || demoState.value === "error") return null;
  if (demoState.value === "unsupported") return { supported: false, models: [] };
  if (demoState.value === "empty") return { supported: true, models: [] };
  return demoCase.value === "plain" ? PLAIN_MODELS : SLASH_MODELS;
});

const demoThinking = ref<string | null>(null);
const demoThinkingLevels = computed(() => (demoCase.value === "slash" ? THINKING : []));

function onCommit(value: string | null) {
  demoModel.value = value;
  console.info("[demo] 提交模型：", value);
}

function onCommitThinking(value: string | null) {
  demoThinking.value = value;
  console.info("[demo] 提交档位：", value);
}

function onRetry() {
  // 真实链路会重新 spawn CLI 探一次；demo 只把状态摆回有候选。
  demoState.value = "ready";
}

// 「手填值不在候选里」这一档：初值本身就不在清单内，选择器要把它显示出来而不是退回端点 id。
if (demoCase.value === "custom") demoModel.value = "my-custom-model";
</script>
