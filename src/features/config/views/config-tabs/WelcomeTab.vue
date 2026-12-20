<template>
  <div class="flex flex-col gap-4 pb-20 [&_div]:[transition:background-color_200ms,border-color_200ms,box-shadow_200ms,border-radius_200ms_ease-out]">
    <!-- 仪表盘：品牌 + 缺失项提示 + 开始对话，只占一行 -->
    <div class="card bg-base-100 card-border border-base-300 from-base-content/5 bg-linear-to-bl to-50% card-sm overflow-hidden">
      <div class="card-body flex-row flex-wrap items-center gap-2 px-4 py-2.5">
        <!-- 品牌区 -->
        <div class="flex items-center gap-2 pr-1">
          <img :src="appIconUrl" alt="P-ai" class="size-6 rounded" />
          <span class="text-sm font-bold">P-ai</span>
          <span class="text-xs opacity-60" v-if="appVersion">v{{ appVersion }}</span>
        </div>

        <!-- 未设置的模型分工（点击跳对话设置页） -->
      <button
        v-if="!quickModel"
        class="btn btn-xs btn-outline btn-warning gap-1"
        type="button"
        @click="emit('jump', hasConfiguredProviders ? 'chatSettings' : 'api')"
      >
        <span>{{ t("config.welcome.cards.quickModel.title") }}</span>
        <span class="opacity-80">{{ t("config.welcome.notSet") }}</span>
      </button>

      <div class="flex-1" />

      <button class="btn btn-md btn-primary" type="button" @click="emit('start-chat')">
        <AppIcon name="message-square" class="size-4" />
        {{ t("window.startChat") }}
      </button>
      </div>
    </div>

    <!-- 引导卡片：完整设置（主推） vs 新手向导（小白极简） -->
    <div v-if="!hasConfiguredProviders || !hasConfiguredModels" class="grid grid-cols-[repeat(auto-fill,20rem)] gap-3">
      <!-- 完整设置（推荐大多数用户） -->
      <div class="card bg-base-100 card-border border-base-300 hover:border-primary/40 transition-colors card-sm overflow-hidden">
        <div class="card-body gap-2.5 px-4 py-3.5">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <div class="flex size-7 shrink-0 items-center justify-center rounded-lg bg-base-200 text-base-content/80">
                <AppIcon name="cpu" class="size-4" />
              </div>
              <span class="text-sm font-semibold text-base-content">{{ t("config.welcome.expertSetupTitle") }}</span>
            </div>
            <span class="badge badge-xs badge-neutral font-normal">{{ t("config.welcome.expertSetupBadge") }}</span>
          </div>
          <p class="text-xs text-base-content/70 leading-relaxed min-h-8">
            {{ t("config.welcome.expertSetupDesc") }}
          </p>
          <div class="flex justify-end pt-1">
            <button
              class="btn btn-md btn-primary gap-1.5"
              type="button"
              @click="emit('jump', 'api')"
            >
              <AppIcon name="cpu" class="size-4" />
              <span>{{ t("config.welcome.startExpertSetup") }}</span>
            </button>
          </div>
        </div>
      </div>

      <!-- 快速配置向导（小白极简） -->
      <div class="card bg-base-100 card-border border-base-300 card-sm overflow-hidden">
        <div class="card-body gap-2.5 px-4 py-3.5">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <div class="flex size-7 shrink-0 items-center justify-center rounded-lg bg-base-200 text-base-content/70">
                <AppIcon name="sparkles" class="size-4" />
              </div>
              <span class="text-sm font-semibold text-base-content">{{ t("config.welcome.quickSetupTitle") }}</span>
            </div>
            <span class="badge badge-xs badge-ghost font-normal">{{ t("config.welcome.quickSetupBadgeNovice") }}</span>
          </div>
          <p class="text-xs text-base-content/60 leading-relaxed min-h-8">
            {{ t("config.welcome.quickSetupDescNovice") }}
          </p>
          <div class="flex justify-end pt-1">
            <button
              class="btn btn-md btn-ghost bg-base-200 hover:bg-base-300 gap-1.5"
              type="button"
              @click="emit('open-quick-setup')"
            >
              <AppIcon name="sliders-horizontal" class="size-4" />
              <span>{{ t("config.welcome.startQuickSetup") }}</span>
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- 运行时依赖：ripgrep 独立设置项 -->
    <div
      v-if="showRuntimeDeps"
      class="card bg-base-100 card-border border-base-300 from-base-content/5 bg-linear-to-bl to-50% card-sm overflow-hidden"
    >
      <div class="card-body gap-3 px-4 py-3">
        <div class="flex items-center gap-2">
          <span class="text-sm font-bold">{{ t("config.welcome.runtimeDeps.title") }}</span>
        </div>
        <div class="flex flex-col gap-2">
          <div v-for="dep in runtimeDeps" :key="dep.kind" class="flex flex-wrap items-center gap-2">
            <div class="flex flex-col w-44 shrink-0">
              <span class="text-sm font-medium">{{ dep.label }}</span>
              <span class="text-xs opacity-60">{{ dep.hint }}</span>
            </div>
            <span class="badge badge-ghost gap-1 font-medium">
              {{ t("config.welcome.notInstalled") }}
            </span>
            <div class="flex-1" />
            <span
              v-if="runtimeInstallStatus[dep.kind]"
              class="text-xs max-w-56 text-right text-base-content/60"
            >
              {{ runtimeInstallStatus[dep.kind] }}
            </span>
            <button
              class="btn btn-xs btn-primary"
              type="button"
              :disabled="installingPrerequisite !== null"
              @click="installPrerequisite(dep.kind)"
            >
              {{ installingPrerequisite === dep.kind ? t("config.welcome.installing") : runtimeDepActionLabel }}
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- 足迹墙 -->
    <UsageTrailWall />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import type { ApiConfigItem, AppConfig } from "../../../../types/app";
import UsageTrailWall from "./UsageTrailWall.vue";
import {
  canUseTransportHostRuntimeCheck,
  getTransportHostRuntimePrerequisites,
  installTransportHostRuntimePrerequisite,
  invokeTauri,
  openTransportExternalUrl,
} from "../../../../services/tauri-api";
import type { ConfigTab } from "../../types/config-tab";
import appIconUrl from "../../../../../src-tauri/icons/128x128.png";
type HostRuntimePrerequisiteKind = "git" | "node" | "rg";
type HostRuntimePrerequisites = {
  gitInstalled?: boolean;
  nodeInstalled?: boolean;
  rgInstalled?: boolean;
};
type HostRuntimePrerequisiteInstallResult = {
  kind: HostRuntimePrerequisiteKind;
  installed: boolean;
  message: string;
};
type MissingDep = {
  kind: HostRuntimePrerequisiteKind;
  label: string;
  hint: string;
};

const props = defineProps<{
  config: AppConfig;
}>();

const emit = defineEmits<{
  (e: "jump", value: ConfigTab): void;
  (e: "start-chat"): void;
  (e: "open-quick-setup"): void;
}>();

const { t } = useI18n();
// 备用下载兜底：当前前端只有 rg 安装入口，git/node 保留供后续 UI 复用
const GIT_DOWNLOAD_URL = "https://git-scm.com/downloads";
const NODE_DOWNLOAD_URL = "https://nodejs.org/en/download";
const RG_DOWNLOAD_URL = "https://github.com/BurntSushi/ripgrep/releases";

const hostRuntimePrerequisites = ref<HostRuntimePrerequisites>({});
const installingPrerequisite = ref<HostRuntimePrerequisiteKind | null>(null);
const runtimeInstallStatus = ref<Record<string, string>>({});
const appVersion = ref("");

function findModel(apiConfigs: ApiConfigItem[], apiConfigId: string | undefined | null) {
  const id = String(apiConfigId || "").trim();
  return id ? apiConfigs.find((api) => api.id === id && api.enableText) ?? null : null;
}

async function loadHostRuntimeState() {
  try {
    hostRuntimePrerequisites.value = await getTransportHostRuntimePrerequisites<HostRuntimePrerequisites>();
  } catch {
    hostRuntimePrerequisites.value = {};
  }
}

onMounted(() => {
  void loadHostRuntimeState();
  void loadAppVersion();
});

async function loadAppVersion() {
  try {
    appVersion.value = await invokeTauri<string>("get_app_version");
  } catch {
    appVersion.value = "";
  }
}

// 运行时依赖卡片：ripgrep 独立设置项，只在明确未安装时显示；
// 检测无结果（invoke 异常/未返回字段/Web 宿主无本机检测）或已安装时整卡隐藏。
const showRuntimeDeps = computed(() => {
  if (!canUseTransportHostRuntimeCheck()) return false;
  return hostRuntimePrerequisites.value.rgInstalled === false;
});
const runtimeDeps = computed<MissingDep[]>(() => {
  return [
    {
      kind: "rg",
      label: t("config.welcome.cards.ripgrep.title"),
      hint: t("config.welcome.cards.ripgrep.hint"),
    },
  ];
});

// Windows 走 winget，macOS 走 Homebrew；其他平台没有系统级自动安装链路，直接给官方下载页入口。
const hostUserAgent = typeof navigator !== "undefined" ? String(navigator.userAgent || "") : "";
const isWindowsHost = /windows/i.test(hostUserAgent);
const isMacHost = /macintosh|mac os x/i.test(hostUserAgent);
const runtimeInstallSupported = isWindowsHost || isMacHost;
const runtimeDepActionLabel = computed(() =>
  runtimeInstallSupported ? t("config.welcome.autoInstall") : t("config.welcome.openDownloadPage"),
);

const quickModel = computed(() => findModel(props.config.apiConfigs || [], props.config.toolReviewApiConfigId));
const hasConfiguredProviders = computed(() => (props.config.apiProviders || []).length > 0);
// 专家模型已改为隐形兜底，不再作为「能不能开始用」的判据：只要有一个可用的聊天文本模型就算配好了。
const hasConfiguredModels = computed(() => Boolean(quickModel.value) || (props.config.apiConfigs || []).some((item) => Boolean(item.enableText)));

function runtimeDepDownloadUrl(kind: HostRuntimePrerequisiteKind): string {
  return kind === "git" ? GIT_DOWNLOAD_URL : kind === "node" ? NODE_DOWNLOAD_URL : RG_DOWNLOAD_URL;
}

async function installPrerequisite(kind: HostRuntimePrerequisiteKind) {
  if (installingPrerequisite.value) return;
  const fallbackUrl = runtimeDepDownloadUrl(kind);
  if (!runtimeInstallSupported) {
    runtimeInstallStatus.value[kind] = t("config.welcome.downloadPageOpened");
    void openTransportExternalUrl(fallbackUrl);
    return;
  }
  installingPrerequisite.value = kind;
  runtimeInstallStatus.value[kind] = t("config.welcome.installing");
  try {
    const result = await installTransportHostRuntimePrerequisite<HostRuntimePrerequisiteInstallResult>(kind);
    runtimeInstallStatus.value[kind] = result.message || t("config.welcome.installSuccess");
    await loadHostRuntimeState();
  } catch (error) {
    // 安装链路不可用（例如未装 Homebrew / winget）时不向用户展示失败，安静降级到官方下载页。
    console.warn("[runtime-deps] 自动安装未完成，已切换到下载页", error);
    runtimeInstallStatus.value[kind] = t("config.welcome.downloadPageOpened");
    void openTransportExternalUrl(fallbackUrl);
  } finally {
    installingPrerequisite.value = null;
  }
}
</script>
