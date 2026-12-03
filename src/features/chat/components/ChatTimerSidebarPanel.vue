<template>
  <div class="conversation-tab-panel">
    <CollapsibleGroup
      head-opaque
      v-for="section in groupedTimerSections"
      :key="section.key"
      :title="section.title"
      :count="section.items.length"
      :model-value="isTimerSectionCollapsed(section.key)"
      @update:model-value="toggleTimerSection(section.key)"
      @collapse-all="collapseAllTimerSections"
      @after-enter="emit('layoutChange')"
      @after-leave="emit('layoutChange')"
    >
      <TimerListItem
        v-for="timer in section.items"
        :key="timer.id"
        :timer="timer"
        @click="emit('editTimer', timer)"
      />
    </CollapsibleGroup>
    <div v-if="groupedTimerSections.length === 0" class="px-3 py-4 text-center text-sm text-base-content/60">
      {{ normalizedSearchQuery ? t("chat.timerSidebar.searchEmpty") : t("chat.timerSidebar.empty") }}
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { ChatConversationOverviewItem } from "../../../types/app";
import { timerEntryMessage, type TimerEntry } from "../utils/timer-entry";
import { timerActiveEntries } from "../composables/use-timer-active-cache";
import CollapsibleGroup from "./CollapsibleGroup.vue";
import TimerListItem from "./TimerListItem.vue";
import { resolveConversationDisplayTitle } from "../utils/conversation-title";

type TimerSection = {
  key: string;
  title: string;
  items: TimerEntry[];
  order: number;
};

const props = defineProps<{
  conversationItems: ChatConversationOverviewItem[];
  searchQuery: string;
}>();

const emit = defineEmits<{
  (e: "editTimer", timer: TimerEntry): void;
  (e: "layoutChange"): void;
}>();

const { t, locale } = useI18n();
const collapsedTimerSectionKeys = ref<Record<string, boolean>>({});

/**
 * 定时器数据不在本组件里拉：活跃列表由外部在首帧填一次，之后跟随定时器域的变更推送整体替换。组件只读这份缓存，挂载与切页签都不发请求。
 */
const timers = timerActiveEntries;

/** 缓存异步到达会改变高度，面板要量一次滚动几何 */
watch(timers, () => emit("layoutChange"), { flush: "post" });

const normalizedSearchQuery = computed(() =>
  String(props.searchQuery || "").trim().toLocaleLowerCase(),
);

const conversationTitleById = computed(() => {
  const map = new Map<string, string>();
  for (const item of props.conversationItems || []) {
    const conversationId = String(item.conversationId || "").trim();
    if (!conversationId) continue;
    map.set(conversationId, resolveConversationDisplayTitle(item, {
      locale: locale.value,
      untitledLabel: t("chat.untitledConversation"),
      systemNotificationLabel: t("chat.systemPersona"),
    }));
  }
  return map;
});

const conversationOrderById = computed(() => {
  const map = new Map<string, number>();
  (props.conversationItems || []).forEach((item, index) => {
    const conversationId = String(item.conversationId || "").trim();
    if (conversationId && !map.has(conversationId)) {
      map.set(conversationId, index);
    }
  });
  return map;
});

/** 全局定时器没有目标会话，统一挂在「系统通知」那一段：它们就在那里起委托 */
const GLOBAL_SECTION_KEY = "conversation:global";

const groupedTimerSections = computed<TimerSection[]>(() => {
  const query = normalizedSearchQuery.value;
  const sections = new Map<string, TimerSection>();
  for (const timer of timers.value) {
    const conversationId = String(timer.conversationId || "").trim();
    const sectionKey = conversationId ? `conversation:${conversationId}` : GLOBAL_SECTION_KEY;
    // 全局组标题固定取文案，不查会话标题：系统通知会话不在列表里时这一段照样要有名字
    const title = conversationId
      ? conversationTitleById.value.get(conversationId) || t("chat.timerSidebar.unknownConversation")
      : t("chat.timerSidebar.systemConversation");
    if (query && !timerMatchesSearch(timer, title, query)) continue;
    if (!sections.has(sectionKey)) {
      sections.set(sectionKey, {
        key: sectionKey,
        title,
        items: [],
        order: conversationId ? conversationOrderById.value.get(conversationId) ?? 1_000_000 : -1,
      });
    }
    sections.get(sectionKey)?.items.push(timer);
  }
  return Array.from(sections.values())
    .map((section) => ({
      ...section,
      items: section.items.slice().sort(compareTimerForList),
    }))
    .sort((left, right) => left.order - right.order || left.title.localeCompare(right.title, locale.value));
});

/** 搜索同时匹配分组标题与行内文案（推送带预览就用预览） */
function timerMatchesSearch(timer: TimerEntry, sectionTitle: string, query: string): boolean {
  return [sectionTitle, timerEntryMessage(timer)].some((value) =>
    String(value || "").toLocaleLowerCase().includes(query),
  );
}

function timerSortTime(timer: TimerEntry): number {
  const raw = String(timer.nextRunAt || timer.runAt || "").trim();
  if (!raw) return Number.POSITIVE_INFINITY;
  const time = new Date(raw).getTime();
  return Number.isFinite(time) ? time : Number.POSITIVE_INFINITY;
}

function compareTimerForList(left: TimerEntry, right: TimerEntry): number {
  const timeDiff = timerSortTime(left) - timerSortTime(right);
  if (timeDiff !== 0) return timeDiff;
  return String(left.createdAt || "").localeCompare(String(right.createdAt || ""));
}

function isTimerSectionCollapsed(key: string): boolean {
  return !!collapsedTimerSectionKeys.value[key];
}

function toggleTimerSection(key: string) {
  collapsedTimerSectionKeys.value = {
    ...collapsedTimerSectionKeys.value,
    [key]: !collapsedTimerSectionKeys.value[key],
  };
  emit("layoutChange");
}

function collapseAllTimerSections() {
  collapsedTimerSectionKeys.value = groupedTimerSections.value.reduce((next, section) => {
    next[section.key] = true;
    return next;
  }, { ...collapsedTimerSectionKeys.value } as Record<string, boolean>);
  emit("layoutChange");
}
</script>
