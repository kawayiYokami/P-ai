<template>
  <div class="flex flex-col p-4">
    <h4 class="text-sm font-semibold">模型选择器（面板必须留在视口内）</h4>
    <p class="mt-1 text-xs text-base-content/60">
      触发器被推到底部、右侧：面板要自己翻到上面、贴边收进来，宽度不超过可用空间，列表在面板内部滚动。
    </p>

    <div class="h-[46vh]"></div>

    <div class="flex flex-wrap items-start gap-3">
      <div class="w-64">
        <ApiConfigPicker
          v-model="modelA"
          :api-providers="providers"
          variant="field"
          placeholder="选择模型"
        />
      </div>
      <div class="w-48">
        <ApiConfigPicker
          v-model="modelB"
          :api-providers="providers"
          variant="chip"
          placeholder="选择模型"
        />
      </div>
    </div>

    <p class="mt-2 text-xs text-base-content/50">最近选中：{{ modelA || '（空）' }} ／ {{ modelB || '（空）' }}</p>
    <p class="mt-1 text-xs text-base-content/50">
      喂的数据：两个供应商各 3 个模型，其中一个带 3 档思考等级；选中回写停在本地，不写库。
    </p>
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import ApiConfigPicker from "./ApiConfigPicker.vue";
import type { ApiProviderConfigItem } from "../../../types/app";

function makeModel(model: string, reasoningEfforts?: string[]) {
  return {
    model,
    displayName: model,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    reasoningEfforts,
    temperature: 0.7,
    contextWindowTokens: 128000,
  };
}

const providers: ApiProviderConfigItem[] = [
  {
    id: "provider-openai",
    name: "OpenAI",
    requestFormat: "openai",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "https://api.openai.com/v1",
    apiKeys: [],
    cachedModelOptions: [],
    models: [
      makeModel("gpt-5-codex", ["low", "medium", "high"]),
      makeModel("gpt-5-mini"),
      makeModel("gpt-4.1"),
    ],
  },
  {
    id: "provider-deepseek",
    name: "DeepSeek",
    requestFormat: "deepseek",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "https://api.deepseek.com",
    apiKeys: [],
    cachedModelOptions: [],
    models: [makeModel("deepseek-chat"), makeModel("deepseek-reasoner"), makeModel("deepseek-coder")],
  },
];

const modelA = ref("");
const modelB = ref("");
</script>
