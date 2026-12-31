<template>
  <div v-if="batchItems">
    <div v-if="contacts.length" class="grid gap-2 border-t border-base-content/10 p-3">
      <label class="flex items-center gap-2 text-sm"><input type="checkbox" class="checkbox checkbox-sm" :checked="checked.length === contacts.length" @change="ids = checked.length === contacts.length ? [] : contacts.map(row => row.id)" />{{ t(`config.remoteIm.qq.${scene}`) }} · {{ t('config.remoteIm.qq.selectAll') }}</label>
      <div class="flex flex-wrap gap-3">
        <label v-for="row in contacts" :key="row.id" class="flex items-center gap-1 text-xs"><input v-model="ids" class="checkbox checkbox-xs" type="checkbox" :value="row.id" />{{ name(row) }}</label>
      </div>
            <p class="text-xs break-words">{{ t('config.remoteIm.qq.targets', { count: checked.length }) }} {{ checked.map(name).join('、') }}</p>
            <PaiSelect size="sm" :model-value="batchAction" :options="batchOptions" @update:model-value="batchAction = String($event)" />
            <p v-if="batchAction === 'paste'" class="text-xs text-base-content/65">{{ t('config.remoteIm.qq.copyHint') }}</p>
            <div class="flex flex-wrap justify-end gap-2">
              <button type="button" class="btn btn-md btn-ghost" @click="emit('close')">{{ t('common.cancel') }}</button>
              <button type="button" class="btn btn-md" :disabled="!checked.length || (batchAction === 'paste' && !canPaste)" data-qq="apply" @click="applyBatch">{{ t('config.remoteIm.qq.applyDraft') }}</button>
            </div>
    </div>
  </div>
  <div v-else class="min-w-0">
    <div v-if="selected" class="qq-row cursor-pointer hover:bg-base-content/3" :data-qq-contact="selected.id" @click="toggle">
      <span class="grid size-9 place-items-center rounded-full border border-base-content/12 bg-base-200 text-base-content/70">
        <AppIcon :name="scene === 'guild' ? 'hash' : scene === 'group' ? 'users' : 'message-square'" class="size-4" />
      </span>
      <div class="flex min-w-0 items-center gap-2">
        <button type="button" class="truncate text-sm font-medium" :aria-expanded="expanded" :title="name(selected)">{{ owner ? `[${owner}] ` : '' }}{{ name(selected) }}</button>
        <span class="truncate text-xs opacity-55">{{ selected.remoteContactId }}</span>
        <span class="badge badge-sm badge-ghost shrink-0">{{ t(`config.remoteIm.qq.${scene}`) }}</span>
      </div>
      <div class="flex items-center gap-1" @click.stop>
        <input type="checkbox" class="toggle toggle-sm" data-qq="contact-enabled" :aria-label="t(`config.remoteIm.qq.${scene}Enable`)" :checked="qqEnabled(selected, override)" @change="patch({ enabled: !qqEnabled(selected, override) })" />
        <button class="btn btn-xs btn-ghost btn-square" :title="t('config.remoteIm.viewLogs')" @click="emit('logs', selected.id)"><AppIcon name="scroll-text" class="size-3.5" /></button>
        <button class="btn btn-xs btn-ghost btn-square" data-qq="copy" :title="t('config.remoteIm.qq.copy')" @click="copy"><AppIcon name="copy" class="size-3.5" /></button>
        <button class="btn btn-xs btn-ghost btn-square" data-qq="paste" :disabled="!canPaste" :title="t('config.remoteIm.qq.paste')" @click="paste"><AppIcon name="clipboard-paste" class="size-3.5" /></button>
        <button class="btn btn-xs btn-ghost btn-square" :aria-expanded="expanded" :aria-label="name(selected)" @click="toggle"><AppIcon name="chevron-down" class="size-4" :class="{ 'rotate-180': expanded }" /></button>
      </div>
      <div class="qq-pills flex flex-wrap items-center gap-1.5" @click.stop>
        <span v-if="!active" class="text-xs opacity-60">{{ t('config.remoteIm.qq.paused') }}</span>
        <button v-if="scene === 'guild'" @click="toggle">{{ override.boardIds?.length ? t('config.remoteIm.qq.boardCount', { count: override.boardIds.length }) : t('config.remoteIm.qq.pendingBoards') }}</button>
        <select v-if="scene === 'group'" :value="override.activationMode || ''" :aria-label="t('config.remoteIm.qq.group')" @change="patch({ activationMode: ($event.target as HTMLSelectElement).value || undefined, activationKeywords: undefined })">
          <option value="">{{ t(`config.remoteIm.qq.${draft.group.activationMode}`) }} · {{ t('config.remoteIm.qq.follow') }}</option>
          <option v-for="mode in ['mention','always','keyword','never']" :key="mode" :disabled="!capabilities?.groupFullMessages && ['always','keyword'].includes(mode)" :value="mode">{{ t(`config.remoteIm.qq.${mode}`) }}</option>
        </select>
        <select v-if="scene !== 'private'" :value="override.replyMode || ''" :aria-label="t('config.remoteIm.qq.replyMode')" @change="setReply(($event.target as HTMLSelectElement).value)">
          <option v-for="option in replyOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
        </select>
        <button v-if="scene !== 'guild'" :disabled="!draft[scene].allowSendFiles" :title="!draft[scene].allowSendFiles ? t('config.remoteIm.qq.fileOff') : ''" @click="patch({ allowSendFiles: !(override.allowSendFiles ?? selected.allowSendFiles) })">{{ t(draft[scene].allowSendFiles && (override.allowSendFiles ?? selected.allowSendFiles) ? 'config.remoteIm.allowSendFiles' : 'config.remoteIm.qq.noFiles') }}</button>
        <select :value="selected.groupId || ''" :aria-label="t('config.remoteIm.contactGroupLabel')" @change="emit('move', [selected.id], ($event.target as HTMLSelectElement).value)">
          <option v-for="option in groupOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
        </select>
      </div>
    </div>
    <p v-if="note" role="status" class="px-4 text-xs opacity-70">{{ note }}</p>
    <div v-if="!selected || expanded" class="grid min-w-0 gap-3 border-t border-base-content/10 p-4">
      <div v-if="selected" class="flex flex-wrap items-center gap-1">
            <button v-if="scene === 'guild'" class="btn btn-md btn-ghost" type="button" data-qq="open" @click="emit('open', selected)">{{ t('config.remoteIm.qq.open') }}</button>
                <button type="button" class="btn btn-md btn-ghost" data-qq="follow" @click="restoreDefaults">{{ t('config.remoteIm.qq.follow') }}</button>
      </div>
      <template v-else>
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex min-w-0 items-center gap-2">
        <span class="truncate text-sm font-medium">{{ t(`config.remoteIm.qq.${scene}Defaults`) }}</span>
        <label class="flex items-center gap-2 text-xs">
          <input v-model="defaults.enabled" type="checkbox" class="toggle toggle-sm" data-qq="scene-enabled" />
          {{ t(defaults.enabled ? 'config.remoteIm.enabledState' : 'config.remoteIm.qq.paused') }}
        </label>
      </div>
      <span class="text-xs text-base-content/65">{{ t('config.remoteIm.qq.count', { count: enabledCount, total: contacts.length }) }}</span>
    </div>
    <p class="text-xs text-base-content/65">{{ t(`config.remoteIm.qq.${scene}Hint`) }}</p>
    <p v-if="!channel.enabled" class="text-xs text-base-content/65">{{ t('config.remoteIm.qq.disabled') }}</p>
      </template>
    <p v-if="scene !== 'private'" class="text-xs font-medium">{{ capability }}</p>
            <ConfigRowField :label="t(scene === 'guild' ? 'config.remoteIm.qq.owner' : 'config.remoteIm.processingAgent')" stacked>
              <AgentPersonaSelect :agent-id="selected ? override.agentId || '' : defaults.agentId" :personas="personas" :persona-avatar-url-map="avatars"
                :api-providers="config.apiProviders" :expert-api-config-id="config.expertApiConfigId" :tool-review-api-config-id="config.toolReviewApiConfigId"
                :placeholder="agentPlaceholder" :show-model="false" size="sm" @update:agent-id="setAgent" />
            </ConfigRowField>
            <label class="grid min-w-0 gap-2 text-sm font-medium">
              {{ t(scene === 'guild' ? 'config.remoteIm.qq.duties' : 'config.remoteIm.qq.guidance') }}
              <textarea class="textarea textarea-sm w-full" data-qq="guidance" rows="2" :value="selected ? override.responseGuidance : defaults.responseGuidance"
                :placeholder="selected ? defaults.responseGuidance || t('config.remoteIm.qq.follow') : t(`config.remoteIm.qq.${scene}Example`)" @input="setGuidance" />
            </label>
            <ConfigRowField v-if="scene !== 'private'" stacked :label="t('config.remoteIm.qq.replyMode')" :hint="t('config.remoteIm.qq.replyHint')">
              <PaiSelect data-qq="reply-mode" size="sm" :options="replyOptions" :model-value="selected ? override.replyMode || '' : defaultReply" @update:model-value="setReply" />
            </ConfigRowField>
            <template v-if="scene === 'private'">
              <ConfigRowField v-if="!selected" :label="t('config.remoteIm.qq.merge')">
                <input v-model="draft.private.mergeMessages" class="toggle toggle-sm" type="checkbox" :aria-label="t('config.remoteIm.qq.merge')" />
              </ConfigRowField>
            </template>
            <PaiQqGroupOptions v-else-if="scene === 'group'" :group="draft.group" :override="selected ? override : undefined" :full-messages="!!capabilities?.groupFullMessages" @patch="patch" />
            <PaiQqBoards v-else-if="selected" :key="selected.id" :contact-id="selected.id" :ids="override.boardIds || emptyIds" :active="active && qqEnabled(selected, override)" @change="patch({ boardIds: $event })" />
            <ConfigRowField v-if="scene !== 'guild'" :label="t(selected ? 'config.remoteIm.allowSendFiles' : 'config.remoteIm.qq.fileLimit')" :hint="selected && !draft[scene].allowSendFiles ? t('config.remoteIm.qq.fileOff') : ''">
              <input type="checkbox" class="toggle toggle-sm" :aria-label="t('config.remoteIm.allowSendFiles')" :checked="selected ? (override.allowSendFiles ?? selected.allowSendFiles) : draft[scene].allowSendFiles" :disabled="!!selected && !draft[scene].allowSendFiles" @change="setFiles" />
            </ConfigRowField>
            <ConfigRowField v-if="scene !== 'private'" stacked :label="t(selected ? `config.remoteIm.qq.${scene}Tools` : 'config.remoteIm.qq.limit')" :hint="toolHint">
              <PaiSelect size="sm" :options="toolOptions" :model-value="selected ? override.toolAccess || 'read' : draft[scene].toolAccess" @update:model-value="setAccess" />
            </ConfigRowField>
      <slot v-if="selected" name="workspace" :item="selected" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { AppConfig, PersonaProfile, QqContactOverride, QqSceneSettings, QqToolAccess, RemoteImChannelConfig, RemoteImContact, RemoteImContactGroup } from "../../../../../types/app";
import AgentPersonaSelect from "../../../../shared/components/AgentPersonaSelect.vue";
import AppIcon from "../../../../shared/components/AppIcon.vue";
import PaiSelect from "../../../../shared/components/PaiSelect.vue";
import ConfigRowField from "../../../components/ConfigRowField.vue";
import PaiQqGroupOptions from "./PaiQqGroupOptions.vue";
import PaiQqBoards from "./PaiQqBoards.vue";
import { applyQqBatch, belongsToScene, canApplyQqPreferences, copyQqPreferences, effectiveAccess, qqEnabled,
  type QqCapabilities, type QqClipboard, type QqScene } from "./qq-scenes";

const props = defineProps<{
  scene: QqScene; channel: RemoteImChannelConfig; config: AppConfig; draft: QqSceneSettings;
  item?: RemoteImContact; expanded?: boolean; batchItems?: RemoteImContact[]; items: RemoteImContact[]; groups: RemoteImContactGroup[];
  personas: PersonaProfile[]; avatars: Record<string, string>; capabilities: QqCapabilities | null;
  clipboard: QqClipboard | null; name: (item: RemoteImContact) => string;
}>();
const emit = defineEmits<{
  'update:clipboard': [value: QqClipboard]; select: [id: string]; move: [ids: string[], group: string];
  close: []; logs: [id: string]; open: [contact: RemoteImContact];
}>();
const { t } = useI18n();
const emptyIds: string[] = [];
const note = ref("");
const ids = ref<string[]>([]);
const batchAction = ref("enable");
const defaults = computed(() => props.draft[props.scene]);
const contacts = computed(() => (props.batchItems ?? props.items).filter((item) => belongsToScene(item, props.channel.id, props.scene)));
const active = computed(() => props.channel.enabled && defaults.value.enabled);
const enabledCount = computed(() => active.value ? contacts.value.filter((item) => qqEnabled(item, defaults.value.contacts[item.id])).length : 0);
const selected = computed(() => props.item);
function toggle() { emit("select", props.expanded ? "" : props.item?.id || ""); }
const owner = computed(() => props.personas.find(persona => persona.id === (override.value.agentId || defaults.value.agentId))?.name);
const override = computed<QqContactOverride>(() => selected.value && defaults.value.contacts[selected.value.id] || {});
const groupOptions = computed(() => [
  { value: "", label: t("config.remoteIm.contactGroupUngrouped") },
  ...props.groups.map((group) => ({ value: group.id, label: group.name })),
]);
const capability = computed(() => {
  if (!props.capabilities) return t("config.remoteIm.qq.unknown");
  if (props.scene === "group") return t(props.capabilities.groupFullMessages ? "config.remoteIm.qq.full" : "config.remoteIm.qq.limited");
  return t(props.capabilities.guildSubscribed ? "config.remoteIm.qq.subscribed" : "config.remoteIm.qq.unsubscribed");
});
const agentPlaceholder = computed(() => {
  const name = props.personas.find((item) => item.id === defaults.value.agentId)?.name || t("config.remoteIm.processingAgentDefault");
  return selected.value ? t("config.remoteIm.qq.inherit", { name }) : t("config.remoteIm.processingAgentDefault");
});
const checked = computed(() => contacts.value.filter(item => ids.value.includes(item.id)));
const canPaste = computed(() => canApplyQqPreferences(props.clipboard, props.channel.id, props.scene, props.items));
const batchOptions = computed(() => [
  { value: "enable", label: t("config.remoteIm.qq.enable") }, { value: "disable", label: t("config.remoteIm.qq.disable") },
  { value: "follow", label: t("config.remoteIm.qq.follow") }, { value: "paste", label: t("config.remoteIm.qq.paste"), disabled: !canPaste.value },
  ...(props.scene === "guild" ? [] : [{ value: "filesOn", label: t("config.remoteIm.allowSendFiles") }, { value: "filesOff", label: t("config.remoteIm.qq.noFiles") }]),
]);
const levels: QqToolAccess[] = ["off", "read", "manage"];
const defaultReply = computed(() => props.scene !== "private" && props.draft[props.scene].replyMode === "direct" ? "direct" : "delegate");
const replyOptions = computed(() => [
  ...(selected.value ? [{ value: "", label: t("config.remoteIm.qq.inherit", { name: t(`config.remoteIm.qq.${defaultReply.value}`) }) }] : []),
  ...["delegate", "direct"].map(value => ({ value, label: t(`config.remoteIm.qq.${value}`) })),
]);
function setReply(value: string | number) {
  if (props.scene === "private") return;
  const replyMode = value === "direct" ? "direct" : "delegate";
  if (selected.value) patch({ replyMode: value === "" ? undefined : replyMode });
  else props.draft[props.scene].replyMode = replyMode;
}
const limit = computed(() => props.scene !== "private" ? props.draft[props.scene].toolAccess : "off");
const toolOptions = computed(() => levels.map((value) => ({ value, label: t(`config.remoteIm.qq.${value}`),
  disabled: !!selected.value && levels.indexOf(value) > levels.indexOf(limit.value) })));
const toolHint = computed(() => {
  if (!selected.value) return t("config.remoteIm.qq.capHint");
  const level = active.value && qqEnabled(selected.value, override.value) ? effectiveAccess(limit.value, override.value.toolAccess) : "off";
  return t("config.remoteIm.qq.effective", { level: t(`config.remoteIm.qq.${level}`) });
});
function patch(values: QqContactOverride) {
  if (!selected.value) return;
  const next = { ...override.value, ...values };
  for (const key of Object.keys(next) as (keyof QqContactOverride)[]) if (next[key] === undefined) delete next[key];
  defaults.value.contacts[selected.value.id] = next;
}
function setAgent(agentId: string) {
  if (selected.value) patch({ agentId }); else defaults.value.agentId = agentId;
}
function setGuidance(event: Event) {
  const value = (event.target as HTMLTextAreaElement).value;
  if (selected.value) patch({ responseGuidance: value || undefined }); else defaults.value.responseGuidance = value;
}
function setFiles(event: Event) {
  const allowSendFiles = (event.target as HTMLInputElement).checked;
  if (selected.value) patch({ allowSendFiles }); else if (props.scene !== "guild") props.draft[props.scene].allowSendFiles = allowSendFiles;
}
function setAccess(value: string | number) {
  const toolAccess = levels.find((level) => level === value);
  if (!toolAccess || props.scene === "private") return;
  if (selected.value) patch({ toolAccess }); else props.draft[props.scene].toolAccess = toolAccess;
}
function copy() {
  if (!selected.value) return;
  emit("update:clipboard", copyQqPreferences(props.scene, selected.value, override.value));
  note.value = t("config.remoteIm.qq.copyHint");
}
function paste() {
  if (!canPaste.value || !props.clipboard || !selected.value) return;
  if (applyQqBatch(props.channel.id, props.scene, contacts.value, [selected.value.id], props.draft, props.clipboard.patch)) note.value = t("config.remoteIm.qq.applied");
}
function followPatch(): QqContactOverride {
  const values: QqContactOverride = { agentId: "", responseGuidance: undefined };
  if (props.scene !== "private") values.replyMode = undefined;
  if (props.scene === "group") Object.assign(values, { activationMode: undefined, activationKeywords: undefined, responseStrategy: undefined });
  return values;
}
function restoreDefaults() {
  patch(followPatch());
  note.value = t("config.remoteIm.qq.applied");
}
function applyBatch() {
  const action = batchAction.value;
  const values: QqContactOverride | undefined = action === "paste" ? (canPaste.value ? props.clipboard?.patch : undefined)
    : action === "follow" ? followPatch() : action === "filesOn" || action === "filesOff" ? { allowSendFiles: action === "filesOn" }
    : { enabled: action === "enable" };
  if (!values || !applyQqBatch(props.channel.id, props.scene, contacts.value, ids.value, props.draft, values)) return;
  emit("close");
  ids.value = [];
  note.value = t("config.remoteIm.qq.applied");
}
</script>

<style scoped>
.qq-row { display:grid; grid-template-columns:auto minmax(0,1fr) auto; align-items:center; gap:4px 12px; padding:10px 16px; }
.qq-row > span { grid-row:span 2; }
.qq-pills { grid-column:2/-1; }
.qq-pills > :is(select,button) { field-sizing:content; max-width:100%; height:23px; font-size:12px; padding-inline:6px; border-radius:6px; border:1px solid color-mix(in srgb,currentColor 15%,transparent); background:var(--color-base-100); cursor:pointer; }
.qq-pills > :disabled { opacity:.6; cursor:default; }
@container (max-width: 30rem) {
  .qq-row { grid-template-columns:auto minmax(0,1fr); padding:10px; gap:6px; }
  .qq-pills { grid-column:1/-1; }
}
</style>
