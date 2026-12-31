<template>
  <div class="grid min-w-0 gap-3">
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
    <p v-if="scene !== 'private'" class="text-xs font-medium">{{ capability }}</p>
    <div class="grid min-w-0 items-start gap-3 @2xl/qq:grid-cols-[minmax(14rem,1fr)_minmax(0,2fr)]">
      <div class="grid min-w-0 gap-2">
        <button type="button" class="btn btn-md justify-start truncate" :class="!selected ? 'bg-base-100' : 'btn-ghost'"
          data-qq="defaults" :aria-pressed="!selected" @click="select('')">
          <AppIcon name="sliders-horizontal" class="size-4" />{{ t('config.remoteIm.qq.defaults') }}
        </button>
        <input v-model="list.query" class="input input-sm w-full" type="search" :placeholder="t(`config.remoteIm.qq.${scene}Search`)" :aria-label="t(`config.remoteIm.qq.${scene}Search`)" />
        <div class="flex min-w-0 items-center gap-1">
          <PaiSelect size="sm" class="min-w-0 flex-1" :model-value="list.group" :options="groupOptions" :aria-label="t('config.remoteIm.contactGroups')" @update:model-value="list.group = String($event)" />
          <button class="btn btn-md btn-ghost btn-square" type="button" :title="t('config.remoteIm.contactGroupCreateTitle')" :aria-label="t('config.remoteIm.contactGroupCreateTitle')" @click="emit('addGroup')"><AppIcon name="plus" class="size-4" /></button>
        </div>
        <slot name="groupActions" :group="activeGroup" />
        <div class="flex flex-wrap items-center justify-between gap-1">
          <label class="flex items-center gap-2 text-xs">
            <input type="checkbox" class="checkbox checkbox-sm" :disabled="!visible.length" :checked="allVisible" :indeterminate="someVisible && !allVisible" @change="toggleAll" />{{ t('config.remoteIm.qq.selectAll') }}
          </label>
          <button type="button" class="btn btn-ghost btn-md" :disabled="!list.checked.length" data-qq="batch" @click="batch = !batch">{{ t('config.remoteIm.batchSettings') }} ({{ list.checked.length }})</button>
        </div>
        <OverlayScrollArea class="max-h-56 @2xl/qq:max-h-96" scroller-class="max-h-56 @2xl/qq:max-h-96">
          <div class="grid min-w-0 gap-1">
            <div v-for="item in visible" :key="item.id" class="flex min-w-0 items-center gap-2 rounded-field px-2.5 py-1.5 hover:bg-base-300/60"
              :class="{ 'bg-base-100': selected?.id === item.id && !batch }">
              <input v-model="list.checked" type="checkbox" class="checkbox checkbox-sm" :value="item.id" :aria-label="name(item)" />
              <button type="button" class="grid min-w-0 flex-1 gap-1 text-left" :data-qq-contact="item.id" :aria-pressed="selected?.id === item.id && !batch" @click="select(item.id)">
                <span class="truncate text-sm font-medium" :title="name(item)">{{ name(item) }}</span>
                <span class="truncate text-xs text-base-content/65">{{ summary(item) }}</span>
              </button>
            </div>
          </div>
        </OverlayScrollArea>
        <p v-if="!visible.length" class="text-xs leading-relaxed text-base-content/65">{{ contacts.length ? t('config.remoteIm.contactsNoMatch') : t(`config.remoteIm.qq.${scene}Empty`) }}</p>
      </div>
      <div class="grid min-w-0 gap-3">
        <ConfigGroup v-if="batch" :title="t('config.remoteIm.batchSettings')">
          <div class="grid min-w-0 gap-3 py-3">
            <p class="text-xs break-words">{{ t('config.remoteIm.qq.targets', { count: checked.length }) }} {{ checked.map(name).join('、') }}</p>
            <PaiSelect size="sm" :model-value="batchAction" :options="batchOptions" @update:model-value="batchAction = String($event)" />
            <p v-if="batchAction === 'paste'" class="text-xs text-base-content/65">{{ t('config.remoteIm.qq.copyHint') }}</p>
            <div class="flex flex-wrap justify-end gap-2">
              <button type="button" class="btn btn-md btn-ghost" @click="batch = false">{{ t('common.cancel') }}</button>
              <button type="button" class="btn btn-md" :disabled="!checked.length || (batchAction === 'paste' && !canPaste)" data-qq="apply" @click="applyBatch">{{ t('config.remoteIm.qq.applyDraft') }}</button>
            </div>
          </div>
        </ConfigGroup>
        <ConfigGroup v-else :title="selected ? name(selected) : t('config.remoteIm.qq.defaults')">
          <template #actions v-if="selected">
            <button v-if="scene === 'guild'" class="btn btn-md btn-ghost" type="button" data-qq="open" @click="emit('open', selected)">{{ t('config.remoteIm.qq.open') }}</button>
            <button class="btn btn-md btn-ghost btn-square" :title="t('config.remoteIm.viewLogs')" :aria-label="t('config.remoteIm.viewLogs')" type="button" @click="emit('logs', selected.id)"><AppIcon name="scroll-text" class="size-4" /></button>
          </template>
          <div class="grid min-w-0 gap-3 py-3">
            <template v-if="selected">
              <ConfigRowField :label="t(`config.remoteIm.qq.${scene}Enable`)">
                <input type="checkbox" class="toggle toggle-sm" data-qq="contact-enabled" :aria-label="t(`config.remoteIm.qq.${scene}Enable`)" :checked="qqEnabled(selected, override)" @change="patch({ enabled: !qqEnabled(selected, override) })" />
              </ConfigRowField>
              <div class="flex flex-wrap items-center gap-1">
                <button type="button" class="btn btn-md btn-ghost" data-qq="copy" :title="t('config.remoteIm.qq.copyHint')" @click="copy">{{ t('config.remoteIm.qq.copy') }}</button>
                <button type="button" class="btn btn-md btn-ghost" data-qq="paste" :disabled="!canPaste" :title="t('config.remoteIm.qq.copyHint')" @click="paste">{{ t('config.remoteIm.qq.paste') }}</button>
                <button type="button" class="btn btn-md btn-ghost" data-qq="follow" @click="restoreDefaults">{{ t('config.remoteIm.qq.follow') }}</button>
              </div>
              <p v-if="note" class="text-xs text-base-content/65" role="status">{{ note }}</p>
            </template>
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
            <PaiQqGroupOptions v-else-if="scene === 'group'" :channel="channel" :group="draft.group" :override="selected ? override : undefined" :full-messages="!!capabilities?.groupFullMessages" @patch="patch" />
            <PaiQqBoards v-else-if="selected" :key="selected.id" :contact-id="selected.id" :ids="override.boardIds || emptyIds" :active="active && qqEnabled(selected, override)" @change="patch({ boardIds: $event })" />
            <ConfigRowField v-if="scene !== 'guild'" :label="t(selected ? 'config.remoteIm.allowSendFiles' : 'config.remoteIm.qq.fileLimit')" :hint="selected && !draft[scene].allowSendFiles ? t('config.remoteIm.qq.fileOff') : ''">
              <input type="checkbox" class="toggle toggle-sm" :aria-label="t('config.remoteIm.allowSendFiles')" :checked="selected ? (override.allowSendFiles ?? selected.allowSendFiles) : draft[scene].allowSendFiles" :disabled="!!selected && !draft[scene].allowSendFiles" @change="setFiles" />
            </ConfigRowField>
            <ConfigRowField v-if="scene !== 'private'" stacked :label="t(selected ? `config.remoteIm.qq.${scene}Tools` : 'config.remoteIm.qq.limit')" :hint="toolHint">
              <PaiSelect size="sm" :options="toolOptions" :model-value="selected ? override.toolAccess || 'read' : draft[scene].toolAccess" @update:model-value="setAccess" />
            </ConfigRowField>
            <template v-if="selected">
              <ConfigRowField stacked :label="t('config.remoteIm.contactGroupLabel')">
                <PaiSelect size="sm" :model-value="selected.groupId || ''" :options="groupOptions.slice(1)" @update:model-value="emit('move', [selected.id], String($event))" />
              </ConfigRowField>
              <slot name="workspace" :item="selected" />
            </template>
          </div>
        </ConfigGroup>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { AppConfig, PersonaProfile, QqContactOverride, QqSceneSettings, QqToolAccess, RemoteImChannelConfig, RemoteImContact, RemoteImContactGroup } from "../../../../../types/app";
import AgentPersonaSelect from "../../../../shared/components/AgentPersonaSelect.vue";
import AppIcon from "../../../../shared/components/AppIcon.vue";
import PaiSelect from "../../../../shared/components/PaiSelect.vue";
import OverlayScrollArea from "../../../../shared/components/OverlayScrollArea.vue";
import ConfigGroup from "../../../components/ConfigGroup.vue";
import ConfigRowField from "../../../components/ConfigRowField.vue";
import PaiQqGroupOptions from "./PaiQqGroupOptions.vue";
import PaiQqBoards from "./PaiQqBoards.vue";
import { applyQqBatch, belongsToScene, canApplyQqPreferences, copyQqPreferences, effectiveAccess, qqEnabled,
  type QqCapabilities, type QqClipboard, type QqListState, type QqScene } from "./qq-scenes";

const props = defineProps<{
  scene: QqScene; channel: RemoteImChannelConfig; config: AppConfig; draft: QqSceneSettings;
  list: QqListState; items: RemoteImContact[]; groups: RemoteImContactGroup[];
  personas: PersonaProfile[]; avatars: Record<string, string>; capabilities: QqCapabilities | null;
  clipboard: QqClipboard | null; name: (item: RemoteImContact) => string;
}>();
const emit = defineEmits<{
  'update:clipboard': [value: QqClipboard]; select: [id: string]; move: [ids: string[], group: string];
  addGroup: []; logs: [id: string]; open: [contact: RemoteImContact];
}>();
const { t } = useI18n();
const emptyIds: string[] = [];
const note = ref("");
const batch = ref(false);
const batchAction = ref("enable");
const defaults = computed(() => props.draft[props.scene]);
const contacts = computed(() => props.items.filter((item) => belongsToScene(item, props.channel.id, props.scene)));
const active = computed(() => props.channel.enabled && defaults.value.enabled);
const enabledCount = computed(() => active.value ? contacts.value.filter((item) => qqEnabled(item, defaults.value.contacts[item.id])).length : 0);
const selected = computed(() => contacts.value.find((item) => item.id === props.list.selectedId));
const override = computed<QqContactOverride>(() => selected.value && defaults.value.contacts[selected.value.id] || {});
const groupOptions = computed(() => [
  { value: "*", label: t("config.remoteIm.qq.allGroups") }, { value: "", label: t("config.remoteIm.contactGroupUngrouped") },
  ...props.groups.map((group) => ({ value: group.id, label: group.name })),
]);
const activeGroup = computed(() => props.groups.find((group) => group.id === props.list.group));
const capability = computed(() => {
  if (!props.capabilities) return t("config.remoteIm.qq.unknown");
  if (props.scene === "group") return t(props.capabilities.groupFullMessages ? "config.remoteIm.qq.full" : "config.remoteIm.qq.limited");
  return t(props.capabilities.guildSubscribed ? "config.remoteIm.qq.subscribed" : "config.remoteIm.qq.unsubscribed");
});
const agentPlaceholder = computed(() => {
  const name = props.personas.find((item) => item.id === defaults.value.agentId)?.name || t("config.remoteIm.processingAgentDefault");
  return selected.value ? t("config.remoteIm.qq.inherit", { name }) : t("config.remoteIm.processingAgentDefault");
});
const visible = computed(() => {
  const query = props.list.query.toLocaleLowerCase().trim();
  return contacts.value.filter((item) => {
    if (props.list.group !== "*" && (item.groupId || "") !== props.list.group) return false;
    const id = defaults.value.contacts[item.id]?.agentId || defaults.value.agentId;
    const agent = props.personas.find((persona) => persona.id === id)?.name;
    return [props.name(item), item.remoteContactName, item.remoteContactId, agent].some((part) => part?.toLocaleLowerCase().includes(query));
  });
});
const checked = computed(() => contacts.value.filter((item) => props.list.checked.includes(item.id)));
const someVisible = computed(() => visible.value.some((item) => props.list.checked.includes(item.id)));
const allVisible = computed(() => !!visible.value.length && visible.value.every((item) => props.list.checked.includes(item.id)));
const canPaste = computed(() => canApplyQqPreferences(props.clipboard, props.channel.id, props.scene, contacts.value));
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
function summary(item: RemoteImContact) {
  const record = defaults.value.contacts[item.id];
  if (!qqEnabled(item, record)) return t("config.remoteIm.qq.offline");
  if (!active.value) return t("config.remoteIm.qq.paused");
  if (props.scene === "guild") return record?.boardIds?.length ? t("config.remoteIm.qq.boardCount", { count: record.boardIds.length }) : t("config.remoteIm.qq.pendingBoards");
  if (props.scene === "group") return t(`config.remoteIm.qq.${record?.activationMode || props.draft.group.activationMode}`);
  return t("config.remoteIm.qq.direct");
}
function select(id: string) {
  batch.value = false;
  note.value = "";
  props.list.selectedId = id;
}
watch(() => selected.value?.id, (id) => emit("select", id || ""), { immediate: true });
function toggleAll() {
  const ids = new Set(visible.value.map((item) => item.id));
  props.list.checked = allVisible.value ? props.list.checked.filter((id) => !ids.has(id)) : [...new Set([...props.list.checked, ...ids])];
}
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
  if (!values || !applyQqBatch(props.channel.id, props.scene, contacts.value, props.list.checked, props.draft, values)) return;
  batch.value = false;
  props.list.checked = [];
  note.value = t("config.remoteIm.qq.applied");
}
</script>
