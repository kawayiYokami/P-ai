<template>
  <FirstLaunchWizard
    v-if="visible && mode === 'wizard'"
    :config="config"
    :personas="personas"
    :assistant-agent-id="assistantAgentId"
    :user-alias="userAlias"
    :pending-pages="pendingPages"
    :is-first-run="isFirstRun"
    :hide-window-header="hideWindowHeader"
    :build-config-payload="buildConfigPayload"
    :load-bootstrap-snapshot="loadBootstrapSnapshot"
    @completed="finish"
    @guide="startGuide"
    @initialized="(payload) => emit('initialized', payload)"
    @expert="openExpertSettings"
    @chat="finish"
  />
  <FirstLaunchGuideOverlay
    v-else-if="visible && mode === 'guide'"
    :hide-window-header="hideWindowHeader"
    @close="finish"
  />
</template>

<script setup lang="ts">
import { ref, watch } from "vue";
import { emitTransportEvent, openTransportSettings } from "../../services/tauri-api";
import type { AppConfig, PersonaProfile } from "../../types/app";
import { hasUsableTextLlm } from "../config/quick-setup/usable-text-llm";
import FirstLaunchGuideOverlay from "./FirstLaunchGuideOverlay.vue";
import FirstLaunchWizard from "./FirstLaunchWizard.vue";
import { resolvePendingOnboardingPages } from "./first-launch";
import { ONBOARDING_PAGES, type OnboardingPageDefinition } from "./onboarding-pages";

const props = defineProps<{
  config: AppConfig;
  personas: PersonaProfile[];
  assistantAgentId: string;
  userAlias: string;
  startupDataReady: boolean;
  hideWindowHeader: boolean;
  buildConfigPayload: () => AppConfig;
  loadBootstrapSnapshot: () => Promise<boolean>;
}>();

const emit = defineEmits<{
  /** 初始化保存成功、进入三选一：父级据此开启新对话并绑定默认模型 */
  (e: "initialized", payload: { defaultModelId: string }): void;
}>();

const visible = ref(false);
const mode = ref<"wizard" | "guide">("wizard");
const pendingPages = ref<OnboardingPageDefinition[]>([]);
const isFirstRun = ref(true);
let decided = false;

// 只在启动数据就绪时判定一次：运行中删光模型不会立刻打断当前会话，下次启动再出现。
watch(
  () => props.startupDataReady,
  (ready) => {
    if (!ready || decided) return;
    decided = true;
    pendingPages.value = resolvePendingOnboardingPages(props.config);
    isFirstRun.value = !hasUsableTextLlm(props.config);
    visible.value = pendingPages.value.length > 0;
  },
  { immediate: true },
);

function startGuide() {
  mode.value = "guide";
}

function finish() {
  visible.value = false;
}

/**
 * 开发入口强制打开：跳过「无可用模型」的启动判定。
 * 默认打开全部 5 页的完整首次运行流程；传入页面 id 时只调试该页（按单独补页流程收尾）。
 */
function open(pageId?: string) {
  mode.value = "wizard";
  const requested = String(pageId || "").trim();
  if (requested) {
    const found = ONBOARDING_PAGES.filter((page) => page.id === requested);
    if (found.length > 0) {
      pendingPages.value = found;
      isFirstRun.value = false;
      visible.value = true;
      return;
    }
  }
  pendingPages.value = [...ONBOARDING_PAGES];
  isFirstRun.value = true;
  visible.value = true;
}

defineExpose({ open });

async function openExpertSettings() {
  const wasVisible = visible.value;
  visible.value = false;
  try {
    const opened = await openTransportSettings();
    if (!opened) {
      visible.value = wasVisible;
      return;
    }
    await emitTransportEvent("config.navigate", { tab: "welcome", exitSimpleSetup: true });
  } catch (error) {
    console.warn("[首次启动向导] 打开设置窗口失败", error);
    visible.value = wasVisible;
  }
}
</script>
