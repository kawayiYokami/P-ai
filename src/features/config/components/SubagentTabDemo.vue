<template>
  <div class="h-screen w-full bg-base-200 p-4">
    <SubagentTab
      :personas="personas"
      :persona-avatar-url-map="{}"
      :api-providers="providers"
      :avatar-saving="false"
      :persona-saving="false"
      :persona-dirty="true"
      @open-avatar-editor="noop"
      @reset-personas="noop"
      @save-personas="noop"
    />
  </div>
</template>

<script setup lang="ts">
import { ref } from "vue";
import type { ApiProviderConfigItem, PersonaProfile } from "../../../types/app";
import SubagentTab from "../views/config-tabs/SubagentTab.vue";

/**
 * 子智能体设置页的 demo：喂三个内置子智能体与两个供应商，交互回调全部原地丢弃。
 *
 * 保存与头像编辑在真实链路里要落盘，这里只负责渲染形态，不写任何状态。
 */
function noop() {}

function makePersona(id: string, name: string, summary: string): PersonaProfile {
  return {
    id,
    name,
    systemPrompt: "",
    summary,
    isSubagent: true,
    createdAt: "2026-12-10T00:00:00Z",
    updatedAt: "2026-12-10T00:00:00Z",
  };
}

const personas = ref<PersonaProfile[]>([
  makePersona(
    "deputy-agent",
    "小黑塔",
    "静默完成交办的单项任务：不中途发问、不汇报进度，做完一次性交回结果。",
  ),
  makePersona(
    "reviewer",
    "reviewer",
    "当你完成复杂功能、关键修复或高风险改动后，请委托我进行代码审查。",
  ),
  {
    ...makePersona(
      "explore-agent",
      "explore",
      "只读探索代码库：找文件、搜符号、读实现、梳理调用链与影响面，结论带绝对路径交回。",
    ),
    apiConfigIds: ["role:quick"],
  },
]);

const providers = ref<ApiProviderConfigItem[]>([
  {
    id: "p-deepseek",
    name: "DeepSeek",
    requestFormat: "openai",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "",
    apiKeys: [],
    cachedModelOptions: [],
    models: [
      {
        model: "deepseek-v4",
        displayName: "V4",
        enableImage: false,
        enableTools: true,
        temperature: 0.7,
        contextWindowTokens: 128000,
      },
      {
        model: "deepseek-v4-flash",
        displayName: "V4 Flash",
        enableImage: false,
        enableTools: true,
        temperature: 0.7,
        contextWindowTokens: 128000,
      },
    ],
  },
  {
    id: "p-anthropic",
    name: "Anthropic",
    requestFormat: "openai",
    enableText: true,
    enableImage: false,
    enableAudio: false,
    enableTools: true,
    baseUrl: "",
    apiKeys: [],
    cachedModelOptions: [],
    models: [
      {
        model: "claude-sonnet",
        displayName: "Sonnet",
        enableImage: false,
        enableTools: true,
        temperature: 0.7,
        contextWindowTokens: 200000,
      },
    ],
  },
]);
</script>
