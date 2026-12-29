<template>
  <div class="conversation-tab-panel">
    <CollapsibleGroup
      v-for="section in visibleSections"
      :key="section.key"
      :title="section.title"
      :icon="'folder'"
      :avatar-url="sectionAvatarUrl(section)"
      :count="section.rows.length"
      :model-value="isSectionCollapsed(section.key)"
      @update:model-value="toggleSection(section.key)"
      @after-enter="emit('layoutChange')"
      @after-leave="emit('layoutChange')"
    >
      <button
        v-for="row in section.rows"
        :key="row.key"
        type="button"
        class="timer-conversation-row mb-1 flex w-full rounded-field px-3 py-2 text-left outline-none hover:bg-base-200 focus-visible:ring-2 focus-visible:ring-primary disabled:cursor-default"
        :class="[
          isMixedGrouping ? 'items-start gap-2' : 'flex-col gap-1',
          row.conversation?.conversationId === activeConversationId ? 'bg-base-200' : '',
        ]"
        :disabled="!row.conversation"
        :data-conversation-id="row.conversation?.conversationId"
        @click="selectConversation(row)"
      >
        <span
          v-if="isMixedGrouping"
          class="avatar shrink-0"
          :class="row.avatarVisible === false ? 'invisible' : ''"
          aria-hidden="true"
        >
          <span class="flex h-10 w-10 items-center justify-center overflow-hidden rounded-full bg-neutral font-bold text-neutral-content">
            <img
              v-if="rowAvatarUrl(row)"
              :src="rowAvatarUrl(row)"
              :alt="rowAvatarLabel(row)"
              class="h-10 w-10 rounded-full object-cover"
            />
            <span v-else class="text-sm">{{ rowAvatarLabel(row).charAt(0).toUpperCase() || "?" }}</span>
          </span>
        </span>
        <span v-if="isMixedGrouping" class="flex min-w-0 flex-1 flex-col gap-1">
          <span class="w-full truncate text-sm font-medium" :title="row.title">{{ row.title }}</span>
          <span class="w-full truncate text-xs text-base-content/60">{{ row.summary }}</span>
        </span>
        <template v-else>
          <span class="w-full truncate text-sm font-medium" :title="row.title">{{ row.title }}</span>
          <span class="w-full truncate text-xs text-base-content/60">{{ row.summary }}</span>
        </template>
      </button>
    </CollapsibleGroup>
    <button
      v-for="row in unmatchedRows"
      :key="row.key"
      type="button"
      class="timer-conversation-row mb-1 flex w-full flex-col gap-1 rounded-field px-3 py-2 text-left outline-none hover:bg-base-200 focus-visible:ring-2 focus-visible:ring-primary disabled:cursor-default"
      :disabled="!row.conversation"
      :data-conversation-id="row.conversation?.conversationId"
      @click="selectConversation(row)"
    >
      <span class="w-full truncate text-sm font-medium" :title="row.title">{{ row.title }}</span>
      <span class="w-full truncate text-xs text-base-content/60">{{ row.summary }}</span>
    </button>
    <div v-if="visibleSections.length === 0 && unmatchedRows.length === 0" class="px-3 py-4 text-center text-sm text-base-content/60">
      {{ normalizedSearchQuery ? t("chat.timerSidebar.searchEmpty") : t("chat.timerSidebar.empty") }}
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { ChatConversationOverviewItem } from "../../../types/app";
import { timerEntryMessage } from "../utils/timer-entry";
import { timerActiveEntries } from "../composables/use-timer-active-cache";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";
import {
  applyConversationSectionOrder,
  buildAcpConversationSections,
  buildPersonaConversationSections,
  buildRemoteConversationSections,
  buildWorkspaceConversationSections,
  type ConversationSection,
  type ConversationSectionGrouping,
  type ConversationSectionOrderState,
} from "../utils/conversation-sections";
import CollapsibleGroup from "./CollapsibleGroup.vue";

type ConversationRow = {
  key: string;
  title: string;
  conversation?: ChatConversationOverviewItem;
  timerCount: number;
  automationCount: number;
  timerMessages: string[];
  summary: string;
  /** 综合模式下连续同智能体只首条显示头像，其余占位保持左缘对齐 */
  avatarVisible?: boolean;
};

type TimerConversationSection = {
  key: string;
  title: string;
  personaId?: string;
  rows: ConversationRow[];
};

const props = defineProps<{
  conversationItems: ChatConversationOverviewItem[];
  activeConversationId?: string;
  searchQuery?: string;
  /** 本地会话的「综合 / 项目 / 智能体」分组依据，与本地 tab 分类区段共用同一份偏好 */
  grouping?: ConversationSectionGrouping;
  personaNameMap?: Record<string, string>;
  personaAvatarUrlMap?: Record<string, string>;
  /** 本地与远程页签各自保存的自定义区段顺序，与侧栏分类区段拖动结果一致 */
  sectionOrders?: ConversationSectionOrderState;
}>();
const emit = defineEmits<{
  (e: "select", payload: Pick<ChatConversationOverviewItem, "conversationId" | "kind" | "remoteContactId">): void;
  (e: "layoutChange"): void;
}>();
const { t, locale } = useI18n();
const normalizedSearchQuery = computed(() => String(props.searchQuery || "").trim().toLocaleLowerCase());
const collapsedSectionKeys = ref<Record<string, boolean>>({});
const grouping = computed<ConversationSectionGrouping>(() => props.grouping ?? "project");
const isMixedGrouping = computed(() => grouping.value === "mixed");

function conversationKind(item: ChatConversationOverviewItem): string {
  return String(item.kind || "local_unarchived").trim();
}

/** 本地会话：走本地 tab 的分类规则；远程联系人会话与 ACP 会话按远程 tab 的渠道/目录规则。 */
function isLocalConversation(item: ChatConversationOverviewItem): boolean {
  const kind = conversationKind(item);
  return kind !== "remote_im_contact" && kind !== "acp_session";
}

const localConversationItems = computed(() => props.conversationItems.filter(isLocalConversation));
const remoteConversationItems = computed(() => props.conversationItems.filter((item) => conversationKind(item) === "remote_im_contact"));
const acpConversationItems = computed(() => props.conversationItems.filter((item) => conversationKind(item) === "acp_session"));

/** 与侧栏分类区段同一套分组：本地按综合/项目/智能体，远程按渠道、ACP 按工作目录，并沿用已保存的区段顺序。 */
const groupedSections = computed<ConversationSection[]>(() => {
  const localSections = grouping.value === "agent"
    ? buildPersonaConversationSections(localConversationItems.value, {
      fallbackTitle: t("chat.unknownPersona"),
      personaNameMap: props.personaNameMap,
      locale: locale.value,
    })
    : buildWorkspaceConversationSections(localConversationItems.value, {
      defaultWorkspaceTitle: t("chat.defaultWorkspace"),
      locale: locale.value,
      pinnedFirst: true,
    });
  const orderedLocal = applyConversationSectionOrder(localSections, props.sectionOrders?.local || []).sections;
  const savedContactOrder = props.sectionOrders?.contact || [];
  const remoteSections = buildRemoteConversationSections(remoteConversationItems.value, {
    fallbackTitle: t("chat.otherConversations"),
    locale: locale.value,
    pinnedFirst: true,
  });
  const acpSections = buildAcpConversationSections(acpConversationItems.value, {
    fallbackTitle: t("chat.acpUnknownWorkspace"),
    locale: locale.value,
    pinnedFirst: true,
  });
  return [
    ...orderedLocal,
    ...applyConversationSectionOrder(remoteSections, savedContactOrder).sections,
    ...applyConversationSectionOrder(acpSections, savedContactOrder).sections,
  ];
});

/** 智能体分组头显示人格头像，其余分组沿用文件夹图标。 */
function sectionAvatarUrl(section: TimerConversationSection): string | undefined {
  const personaId = String(section.personaId || "").trim();
  if (!personaId) return undefined;
  return String(props.personaAvatarUrlMap?.[personaId] || "").trim() || undefined;
}

function rowAvatarLabel(row: ConversationRow): string {
  const agentId = String(row.conversation?.agentId || "").trim();
  if (!agentId) return row.title || t("chat.untitledConversation");
  return String(props.personaNameMap?.[agentId] || agentId);
}

function rowAvatarUrl(row: ConversationRow): string {
  const agentId = String(row.conversation?.agentId || "").trim();
  return agentId ? String(props.personaAvatarUrlMap?.[agentId] || "") : "";
}

/** 每个已知会话一行；找不到会话的定时（未知会话、无系统会话的全局定时）收进 unmatched。 */
const rowContent = computed(() => {
  const rows = new Map<string, ConversationRow>();
  for (const item of props.conversationItems) {
    const key = String(item.conversationId || "").trim();
    if (!key || rows.has(key)) continue;
    rows.set(key, {
      key,
      title: resolveConversationDisplayTitle(item, {
        locale: locale.value,
        untitledLabel: t("chat.untitledConversation"),
        draftLabel: t("chat.draftRecipientDefaultTitle"),
        systemNotificationLabel: t("chat.timerSidebar.systemConversation"),
      }),
      conversation: item,
      timerCount: 0,
      automationCount: item.automationCount ?? 0,
      timerMessages: [],
      summary: "",
    });
  }
  const unmatched = new Map<string, ConversationRow>();
  const systemConversation = props.conversationItems.find((item) =>
    item.isSystemNotificationConversation || item.isMainConversation || item.conversationKind === "system_notification",
  );
  for (const timer of timerActiveEntries.value) {
    const conversationId = String(timer.conversationId || "").trim();
    let row: ConversationRow | undefined;
    if (!conversationId) {
      const key = String(systemConversation?.conversationId || "").trim() || "conversation:global";
      row = rows.get(key) || unmatched.get(key);
      if (!row) {
        row = {
          key,
          title: t("chat.timerSidebar.systemConversation"),
          timerCount: 0,
          automationCount: 0,
          timerMessages: [],
          summary: "",
        };
        unmatched.set(key, row);
      }
    } else {
      row = rows.get(conversationId);
      if (!row) {
        row = unmatched.get(conversationId);
        if (!row) {
          row = {
            key: conversationId,
            title: t("chat.timerSidebar.unknownConversation"),
            timerCount: 0,
            automationCount: 0,
            timerMessages: [],
            summary: "",
          };
          unmatched.set(row.key, row);
        }
      }
    }
    row.timerCount += 1;
    row.timerMessages.push(timerEntryMessage(timer));
  }
  return { rows, unmatched };
});

function hasTask(row: ConversationRow): boolean {
  return row.timerCount > 0 || row.automationCount > 0;
}

function finalizeRow(row: ConversationRow): ConversationRow {
  return {
    ...row,
    summary: t("chat.timerSidebar.summary", { timers: row.timerCount, automations: row.automationCount }),
  };
}

function rowMatchesQuery(row: ConversationRow, query: string): boolean {
  return [row.title, row.summary, ...row.timerMessages].some((text) => text.toLocaleLowerCase().includes(query));
}

const visibleSections = computed<TimerConversationSection[]>(() => {
  const { rows } = rowContent.value;
  const query = normalizedSearchQuery.value;
  const sections: TimerConversationSection[] = [];
  for (const section of groupedSections.value) {
    const matched = section.items
      .map((item) => rows.get(String(item.conversationId || "").trim()))
      .filter((row): row is ConversationRow => !!row && hasTask(row))
      .map(finalizeRow)
      .filter((row) => !query || rowMatchesQuery(row, query));
    if (matched.length === 0) continue;
    if (isMixedGrouping.value) {
      // 综合模式与本地行一致：同组内连续同一智能体只首条显示头像；未绑定智能体的会话各显各的
      let previousAvatarKey: string | undefined;
      for (const row of matched) {
        const agentId = String(row.conversation?.agentId || "").trim();
        const avatarKey = agentId || `conversation:${row.key}`;
        row.avatarVisible = avatarKey !== previousAvatarKey;
        previousAvatarKey = avatarKey;
      }
    }
    sections.push({ key: section.key, title: section.title, personaId: section.personaId, rows: matched });
  }
  return sections;
});

const unmatchedRows = computed<ConversationRow[]>(() => {
  const query = normalizedSearchQuery.value;
  return Array.from(rowContent.value.unmatched.values())
    .filter(hasTask)
    .map(finalizeRow)
    .filter((row) => !query || rowMatchesQuery(row, query));
});

watch([visibleSections, unmatchedRows], () => emit("layoutChange"), { flush: "post" });

function isSectionCollapsed(key: string): boolean {
  return !!collapsedSectionKeys.value[key];
}

function toggleSection(key: string) {
  collapsedSectionKeys.value = {
    ...collapsedSectionKeys.value,
    [key]: !collapsedSectionKeys.value[key],
  };
  emit("layoutChange");
}

function selectConversation(row: ConversationRow) {
  if (!row.conversation) return;
  emit("select", {
    conversationId: row.conversation.conversationId,
    kind: row.conversation.kind,
    remoteContactId: row.conversation.remoteContactId,
  });
}
</script>
