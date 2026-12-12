<template>
  <!--
    空态：面板只跟随后端状态，这里**不放任何能拉起浏览器的按钮**——那条路已经封了。
    要做的是把「现在是什么状态、为什么没有画面、接下来能做什么」说清楚。
  -->
  <div class="flex h-full w-full flex-col items-center justify-center gap-2 px-6 text-center">
    <AppIcon :name="icon" class="size-6" :class="iconClass" />
    <p class="text-sm font-medium text-base-content/75">{{ title }}</p>
    <p class="max-w-[24rem] whitespace-pre-line text-caption leading-relaxed text-base-content/50">{{ body }}</p>
    <p
      v-if="reason"
      class="max-w-[24rem] break-words rounded-box bg-base-200/60 px-3 py-1.5 font-mono text-caption text-base-content/60"
    >
      {{ reason }}
    </p>
  </div>
</template>

<script setup lang="ts">
/**
 * 内置浏览器面板的空态。三种形态：没开始、启动中、启动失败。
 *
 * 这里刻意没有任何操作按钮：浏览器只能由模型侧拉起，面板自己起一个就等于
 * 把「谁负责生命周期」这件事重新打散。所以文案只说事实与下一步（对模型说一句话）。
 */
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import type { AppIconName } from "../../../shared/icons/icon-map";
import type { BrowserLifecycleStatus } from "../../utils/browser-preview-state";

const props = defineProps<{
  /** `stopped` / `starting` / `failed`；`running` 不该走到这里。 */
  state: BrowserLifecycleStatus;
  /** `failed` 时后端给的原因。 */
  reason: string;
}>();

const { t } = useI18n();

const icon = computed<AppIconName>(() => {
  if (props.state === "failed") return "alert-triangle";
  if (props.state === "starting") return "clock";
  return "app-window";
});

const iconClass = computed(() =>
  props.state === "failed" ? "text-warning/70" : "text-base-content/35",
);

const title = computed(() => {
  if (props.state === "failed") return t("chat.browserPreview.emptyFailedTitle");
  if (props.state === "starting") return t("chat.browserPreview.emptyStartingTitle");
  return t("chat.browserPreview.emptyStoppedTitle");
});

const body = computed(() => {
  if (props.state === "failed") return t("chat.browserPreview.emptyFailedBody");
  if (props.state === "starting") return t("chat.browserPreview.emptyStartingBody");
  return t("chat.browserPreview.emptyStoppedBody");
});
</script>
