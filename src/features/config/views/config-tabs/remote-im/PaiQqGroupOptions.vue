<template>
  <ConfigRowField stacked :label="t('config.remoteIm.qq.trigger')">
    <PaiSelect :model-value="override ? override.activationMode || '' : group.activationMode" :options="modes" size="sm" @update:model-value="changeMode" />
    <input v-if="mode === 'keyword' && fullMessages" type="text" class="input input-sm w-full" :value="keywords" :placeholder="t('config.remoteIm.activateKeywordsPlaceholder')" :aria-label="t('config.remoteIm.activateKeywords')" @change="changeKeywords" />
  </ConfigRowField>
  <ConfigRowField stacked :label="t('config.remoteIm.responseStrategy')">
    <PaiSelect size="sm" :model-value="override ? override.responseStrategy || '' : group.responseStrategy" :options="strategies" @update:model-value="changeStrategy" />
  </ConfigRowField>
  <div v-if="!override" class="flex flex-wrap items-center gap-2">
    <ChannelBehaviorSettingsModal :channel="channel" :qq-group-behavior="group.behavior" :full-messages="fullMessages" :save-config-action="noSave" :set-status-action="noSave" @apply-group="group.behavior = $event" />
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { QqContactOverride, QqGroupSettings, RemoteImChannelConfig } from "../../../../../types/app";
import PaiSelect from "../../../../shared/components/PaiSelect.vue";
import ConfigRowField from "../../../components/ConfigRowField.vue";
import ChannelBehaviorSettingsModal from "./ChannelBehaviorSettingsModal.vue";
import { parseActivationKeywords } from "./helpers";
const props = defineProps<{ group: QqGroupSettings; override?: QqContactOverride; channel: RemoteImChannelConfig; fullMessages: boolean }>();
const emit = defineEmits<{ patch: [value: QqContactOverride] }>();
const { t } = useI18n();
const mode = computed(() => props.override?.activationMode || props.group.activationMode);
const keywords = computed(() => (props.override?.activationKeywords ?? props.group.activationKeywords).join(", "));
const strategies = computed(() => [
  ...inherit(strategyName(props.group.responseStrategy)),
  ...["always_reply", "smart_judge"].map((value) => ({ value, label: strategyName(value) })),
]);
const modes = computed(() => [
  ...inherit(t(`config.remoteIm.qq.${props.group.activationMode}`)),
  ...["mention", "always", "keyword", "never"].map((value) => ({
    value, label: t(`config.remoteIm.qq.${value}`), disabled: !props.fullMessages && ["always", "keyword"].includes(value),
  })),
]);
function inherit(name: string) {
  return props.override ? [{ value: "", label: t("config.remoteIm.qq.inherit", { name }) }] : [];
}
function strategyName(key: string) {
  return t(key === "always_reply" ? "config.remoteIm.responseStrategyAlways" : "config.remoteIm.responseStrategySmart");
}
function changeMode(value: string | number) {
  const activationMode = String(value);
  if (props.override) emit("patch", { activationMode: activationMode || undefined, activationKeywords: undefined });
  else props.group.activationMode = activationMode;
}
function changeKeywords(event: Event) {
  const activationKeywords = parseActivationKeywords((event.target as HTMLInputElement).value);
  if (props.override) emit("patch", { activationKeywords }); else props.group.activationKeywords = activationKeywords;
}
function changeStrategy(value: string | number) {
  if (props.override) emit("patch", { responseStrategy: String(value) || undefined });
  else props.group.responseStrategy = String(value);
}
function noSave() { return false; }
</script>
