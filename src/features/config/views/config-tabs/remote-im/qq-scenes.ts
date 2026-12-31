import { computed, ref, watch, type InjectionKey, type Ref } from "vue";
import type { QqContactOverride, QqSceneSettings, QqToolAccess, RemoteImChannelConfig, RemoteImContact } from "../../../../../types/app";
import type { invokeTauri } from "../../../../../services/tauri-api";
import { createQqSceneSettings } from "./helpers";

export const qqSceneKeys = ["private", "group", "guild"] as const;
export type QqScene = typeof qqSceneKeys[number];
export type QqCapabilities = { guildSubscribed: boolean; groupFullMessages: boolean };
export type QqBoard = { id: string; name: string; kind: number };
export type QqClipboard = { channelId: string; scene: QqScene; sourceId: string; patch: QqContactOverride };
export type QqListState = { query: string; group: string; selectedId: string; checked: string[] };
export const remoteImTransport: InjectionKey<{
  invoke: typeof invokeTauri;
  openConversation: (conversationId: string, contactId: string) => Promise<void>;
}> = Symbol("remote-im-settings");

export function isQqScene(key: string): key is QqScene {
  return qqSceneKeys.some((scene) => scene === key);
}

export function belongsToScene(contact: RemoteImContact, channelId: string, scene: QqScene) {
  return contact.channelId === channelId && contact.platform === "qq_official" && contact.remoteContactType === scene;
}

export function qqEnabled(contact: RemoteImContact, override?: QqContactOverride) {
  return override?.enabled ?? (contact.allowReceive && contact.allowSend);
}

export function effectiveAccess(limit: QqToolAccess, requested?: QqToolAccess): QqToolAccess {
  if (requested === "off" || limit === "off") return "off";
  return limit === "manage" && requested === "manage" ? "manage" : "read";
}

/** Only copy preferences. No grant, board, binding or workspace can travel with a template. */
export function copyQqPreferences(scene: QqScene, source: RemoteImContact, settings: QqContactOverride): QqClipboard {
  const patch: QqContactOverride = { agentId: settings.agentId || "", responseGuidance: settings.responseGuidance };
  if (scene !== "private") patch.replyMode = settings.replyMode;
  if (scene === "group") {
    patch.activationMode = settings.activationMode;
    patch.activationKeywords = settings.activationKeywords?.slice();
    patch.responseStrategy = settings.responseStrategy;
  }
  return { scene, sourceId: source.id, channelId: source.channelId, patch };
}

export function canApplyQqPreferences(clipboard: QqClipboard | null, channelId: string, scene: QqScene, contacts: RemoteImContact[]) {
  return !!clipboard && clipboard.channelId === channelId && clipboard.scene === scene &&
    contacts.some((item) => item.id === clipboard.sourceId && belongsToScene(item, channelId, scene));
}

/** Validate the complete selection before touching any draft, including after a list reload. */
export function applyQqBatch(channelId: string, scene: QqScene, contacts: RemoteImContact[], ids: string[],
  settings: QqSceneSettings, patch: QqContactOverride) {
  const eligible = new Set(contacts.filter((item) => belongsToScene(item, channelId, scene)).map((item) => item.id));
  if (!ids.length || ids.some((id) => !eligible.has(id))) return false;
  const fields: (keyof QqContactOverride)[] = ["agentId", "responseGuidance", "enabled"];
  if (scene !== "private") fields.push("replyMode");
  if (scene === "group") fields.push("activationMode", "activationKeywords", "responseStrategy");
  if (scene !== "guild") fields.push("allowSendFiles");
  if (Object.keys(patch).some((key) => !fields.some((field) => field === key))) return false;
  const records = settings[scene].contacts;
  for (const id of ids) records[id] = clone({ ...records[id], ...patch });
  return true;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value));
}

function newList(): QqListState {
  return { query: "", group: "*", selectedId: "", checked: [] };
}

export function useQqSceneDrafts(channel: Ref<RemoteImChannelConfig | null | undefined>, saveConfig: () => boolean | Promise<boolean>) {
  const draft = ref(createQqSceneSettings());
  const saved = ref(createQqSceneSettings());
  const lists = ref({ private: newList(), group: newList(), guild: newList() });
  const clipboard = ref<QqClipboard | null>(null);
  const busy = ref(false);
  const dirty = computed(() => qqSceneKeys.filter((key) => JSON.stringify(saved.value[key]) !== JSON.stringify(draft.value[key])));
  function reset() {
    const value = channel.value?.qqScenes ?? createQqSceneSettings();
    draft.value = clone(value);
    saved.value = clone(value);
  }
  watch(() => channel.value?.platform === "qq_official" ? channel.value.id : null, () => {
    reset();
    lists.value = { private: newList(), group: newList(), guild: newList() };
    clipboard.value = null;
  }, { immediate: true });

  // Unsubmitted scenes live outside AppConfig so unrelated saves (including connection toggles) cannot publish them.
  async function save(keys: readonly QqScene[]) {
    const target = channel.value;
    if (!target || target.platform !== "qq_official" || busy.value) return false;
    const previous = target.qqScenes;
    const next = clone(previous ?? createQqSceneSettings());
    for (const key of keys) Object.assign(next[key], clone(draft.value[key]));
    busy.value = true;
    target.qqScenes = next;
    let success = false;
    try {
      success = await saveConfig();
      if (!success || channel.value?.id !== target.id) return false;
      for (const key of keys) Object.assign(saved.value[key], clone(next[key]));
      return true;
    } finally {
      if (!success) target.qqScenes = previous;
      busy.value = false;
    }
  }
  return { draft, lists, clipboard, dirty, busy, saved, reset, save };
}
