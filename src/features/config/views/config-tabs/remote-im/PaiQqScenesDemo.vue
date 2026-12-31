<template>
  <div class="grid min-w-0 gap-2">
    <div class="flex flex-wrap items-center gap-3 text-xs">
      <label class="flex items-center gap-1"><input v-model="narrow" type="checkbox" class="checkbox checkbox-sm" />窄屏</label>
      <label class="flex items-center gap-1"><input v-model="capabilities.guildSubscribed" type="checkbox" class="checkbox checkbox-sm" />频道已订阅</label>
      <label class="flex items-center gap-1"><input v-model="capabilities.groupFullMessages" type="checkbox" class="checkbox checkbox-sm" />群消息全量</label>
      <label class="flex items-center gap-1"><input v-model="fail" type="checkbox" class="checkbox checkbox-sm" />模拟同步失败</label>
      <button type="button" class="btn btn-md" @click="reload">回读已保存设置</button>
      <span role="status" data-qq-demo="status">{{ status }}</span>
    </div>
    <div class="relative h-[720px] min-w-0 overflow-hidden rounded-box bg-base-200" :style="{ width: narrow ? 'min(390px, 100%)' : '100%' }" data-qq-demo="surface">
      <RemoteImTab :key="generation" :config="config" :personas="personas" :persona-avatar-url-map="avatars" :save-config-action="save" :set-status-action="setStatus" />
    </div>
    <p class="text-xs text-base-content/65">仅合成数据。点击「南风机器人」进入设置；同步、会话和保存均在内存模拟，回读会放弃未保存的草稿。</p>
  </div>
</template>

<script setup lang="ts">
import { provide, reactive, ref } from "vue";
import type { AppConfig, PersonaProfile, RemoteImChannelConfig, RemoteImContact } from "../../../../../types/app";
import RemoteImTab from "../RemoteImTab.vue";
import { createQqSceneSettings } from "./helpers";
import { remoteImTransport } from "./qq-scenes";

const status = ref("");
const narrow = ref(false);
const fail = ref(false);
const generation = ref(0);
const avatars = {};
const capabilities = reactive({ guildSubscribed: true, forumSubscribed: true, groupFullMessages: false });
const personas: PersonaProfile[] = [
  { id: "jade", name: "小玉", systemPrompt: "", createdAt: "", updatedAt: "" },
  { id: "sun", name: "黎明", systemPrompt: "", createdAt: "", updatedAt: "" },
];
const qqScenes = createQqSceneSettings();
qqScenes.private.agentId = "jade";
qqScenes.private.responseGuidance = "先确认对方的需求，再给出简短建议。";
qqScenes.group.agentId = "sun";
qqScenes.group.responseGuidance = "只回答与活动有关的问题。";
qqScenes.guild.agentId = "jade";
qqScenes.guild.responseGuidance = "解答使用问题，收集功能反馈。";
qqScenes.guild.contacts["guild-1"] = { enabled: true, boardIds: ["101"], toolAccess: "read" };
qqScenes.guild.contacts["guild-2"] = { enabled: true, boardIds: [], toolAccess: "off" };
const channel: RemoteImChannelConfig = {
  id: "demo-qq", name: "南风机器人", platform: "qq_official", enabled: true, qqScenes,
  credentials: { appId: "demo", appSecret: "example", sandbox: true }, receiveFiles: true, streamingSend: false,
  showToolCalls: false, filterMarkdown: false, allowSendFiles: false,
};
const config = ref({ remoteImChannels: [channel], apiProviders: [], apiConfigs: [], shellWorkspaces: [] } as unknown as AppConfig);
let saved = JSON.stringify(config.value);
const contacts = [
  ["private-1", "林语"], ["private-2", "青禾"], ["group-1", "南风活动群"], ["group-2", "开发者交流群"],
  ["guild-1", "南风开发者社区"], ["guild-2", "创作工坊"], ["guild-3", "读书会"],
].map(([id, name]) => ({
  id, channelId: channel.id, platform: channel.platform, remoteContactType: id.split("-")[0], remoteContactId: id,
  remoteContactName: name, remarkName: "", boundConversationId: `demo-chat-${id}`, groupId: id.endsWith("1") ? "demo-team" : "",
  allowSend: id.endsWith("1"), allowReceive: id.endsWith("1"), allowSendFiles: false, activationMode: "never", activationKeywords: [],
  shellWorkspaces: [], muteKeywords: [], unmuteKeywords: [], patienceSeconds: 60, muteDurationSeconds: 600,
  activationCooldownSeconds: 0, blockedMessagePrefixes: [],
} as RemoteImContact));
const groups = [{ id: "demo-team", name: "日常", channelId: channel.id, sortOrder: 1 }];
function setStatus(value: string) { status.value = value; }
function save() {
  saved = JSON.stringify(config.value);
  return true;
}
function reload() {
  config.value = JSON.parse(saved);
  generation.value++;
  setStatus("已从内存回读");
}
async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const input = args?.input as { contactId: string; contactIds: string[]; groupId: string; name: string; shellWorkspaces: RemoteImContact['shellWorkspaces'] };
  switch (command) {
    case "remote_im_restart_channel":
    case "remote_im_get_channel_status": return { connected: config.value.remoteImChannels[0]?.enabled } as T;
    case "remote_im_list_contacts": return structuredClone(contacts) as T;
    case "remote_im_list_contact_groups": return structuredClone(groups) as T;
    case "remote_im_set_contact_group":
      for (const item of contacts) if (input.contactIds.includes(item.id)) item.groupId = input.groupId;
      return true as T;
    case "remote_im_create_contact_group": groups.push({ id: crypto.randomUUID(), channelId: channel.id, name: input.name, sortOrder: groups.length + 1 }); return true as T;
    case "remote_im_delete_contact_group": {
      const index = groups.findIndex((group) => group.id === input.groupId);
      if (index >= 0) groups.splice(index, 1);
      const detached = contacts.filter((item) => item.groupId === input.groupId);
      for (const item of detached) item.groupId = "";
      return { detachedContactCount: detached.length } as T;
    }
    case "remote_im_rename_contact_group": {
      const group = groups.find((item) => item.id === input.groupId);
      if (group) group.name = input.name;
      return true as T;
    }
    case "remote_im_update_contact_workspace": {
      const contact = contacts.find((item) => item.id === input.contactId);
      if (contact) contact.shellWorkspaces = input.shellWorkspaces;
      return true as T;
    }
    case "qq_official_scene_status": return capabilities as T;
    case "remoteIm.contact.conversationModel": return { conversationExists: true, conversationId: `demo-chat-${input.contactId}` } as T;
    case "qq_official_list_guild_boards":
      if (fail.value) throw new Error("模拟子频道同步失败");
      return [{ id: "101", name: "使用答疑", kind: 0 }, { id: "102", name: "功能反馈", kind: 0 }, { id: "103", name: "语音讨论", kind: 2 }, { id: "104", name: "问题反馈论坛", kind: 10007 }] as T;
    case "qq_official_sync_channel_contacts":
      if (fail.value) throw new Error("模拟连接中断");
      return { channelId: channel.id, totalGuilds: 3, createdContacts: 0, existingContacts: 3, failedContacts: 0, groups: 2 } as T;
    case "remote_im_get_channel_logs":
    case "remote_im_get_contact_logs": return [] as T;
    default: throw new Error(`离线演示未启用 ${command}`);
  }
}
provide(remoteImTransport, { invoke, async openConversation(id) { setStatus(`已模拟打开 ${id}`); } });
</script>
