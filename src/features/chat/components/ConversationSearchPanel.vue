<template>
  <DialogRoot :open="open" @update:open="handleOpenChange">
    <DialogPortal>
      <DialogOverlay class="fixed inset-0 z-50 bg-neutral/30 backdrop-blur-[1px]" />
      <DialogContent
        class="fixed left-1/2 top-[8%] z-50 flex max-h-[84vh] w-[min(92vw,42rem)] -translate-x-1/2 flex-col overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-2xl outline-none"
        @open-auto-focus="handleOpenAutoFocus"
      >
        <DialogTitle class="sr-only">{{ t("chat.conversationSearchPanel.openTitle") }}</DialogTitle>
        <DialogDescription class="sr-only">{{ t("chat.conversationSearchPanel.description") }}</DialogDescription>

        <div class="shrink-0 border-b border-base-300 px-4 pb-2.5 pt-3">
          <div class="flex items-center justify-between gap-2">
            <div class="flex min-w-0 items-center gap-2">
              <span class="truncate text-sm font-medium">{{ t("chat.searchHistory") }}</span>
              <div
                class="join"
                role="group"
                :aria-label="t('chat.conversationSearchPanel.modeLabel')"
              >
                <button
                  type="button"
                  class="btn btn-xs join-item"
                  :class="searchMode === 'title' ? 'btn-primary' : 'btn-ghost'"
                  :aria-pressed="searchMode === 'title'"
                  @click="setMode('title')"
                >
                  {{ t("chat.conversationSearchPanel.modeTitle") }}
                </button>
                <button
                  type="button"
                  class="btn btn-xs join-item"
                  :class="searchMode === 'content' ? 'btn-primary' : 'btn-ghost'"
                  :aria-pressed="searchMode === 'content'"
                  @click="setMode('content')"
                >
                  {{ t("chat.conversationSearchPanel.modeContent") }}
                </button>
              </div>
            </div>
            <DialogClose as-child>
              <button
                type="button"
                class="btn btn-ghost btn-xs h-7 min-h-7 w-7 min-w-7 p-0"
                :title="t('chat.conversationSearchPanel.close')"
                :aria-label="t('chat.conversationSearchPanel.close')"
              >
                <AppIcon name="close" class="h-4 w-4" />
              </button>
            </DialogClose>
          </div>

          <!-- 搜索行 -->
          <div class="join mt-2 w-full">
            <label class="input input-sm join-item grow bg-base-100">
              <AppIcon name="search" class="h-[1em] opacity-50" />
              <input
                ref="inputRef"
                v-model="query"
                type="search"
                required
                :placeholder="placeholderText"
                @keydown.enter.prevent="handleEnter"
                @keydown.esc.prevent="emit('close')"
              />
            </label>
            <button
              v-if="searchMode === 'content'"
              type="button"
              class="btn btn-sm join-item shrink-0"
              :class="query.trim() ? 'btn-primary' : ''"
              :disabled="loading || !query.trim()"
              @click="triggerSearch"
            >
              {{ loading ? t("chat.conversationSearchPanel.searching") : t("chat.conversationSearchPanel.searchAction") }}
            </button>
          </div>

          <!-- 内容模式的筛选行；标题模式沿用旧过滤口径，不带这些筛选 -->
          <div v-if="searchMode === 'content'" class="mt-2 flex flex-wrap items-center gap-1.5">
            <div class="w-28 shrink-0">
              <ConfigValueSelect v-model="sourceMode" size="sm" :options="sourceOptions" />
            </div>
            <div class="w-28 shrink-0">
              <ConfigValueSelect
                v-model="agentId"
                size="sm"
                :options="agentFilterOptions"
                :placeholder="t('chat.conversationSearchPanel.agentAny')"
              />
            </div>
            <div class="w-32 shrink-0">
              <ConfigValueSelect
                v-model="workspacePath"
                size="sm"
                :options="workspaceFilterOptions"
                :placeholder="t('chat.conversationSearchPanel.workspaceAny')"
              />
            </div>
            <div class="w-28 shrink-0">
              <ConfigValueSelect v-model="days" size="sm" :options="timeOptions" />
            </div>
          </div>

          <div v-if="notice || contentError" class="mt-1.5 text-xs text-warning">{{ notice || contentError }}</div>
        </div>

        <OverlayScrollArea class="min-h-0 flex-1" scroller-class="h-full">
          <div class="px-3 py-3">
            <template v-if="searchMode === 'title'">
              <div v-if="!normalizedQuery" class="px-2 py-10 text-center text-sm text-base-content/40">
                {{ t("chat.conversationSearchPanel.titleHint") }}
              </div>
              <div v-else-if="titleMatches.length === 0" class="px-2 py-10 text-center text-sm text-base-content/40">
                {{ t("chat.conversationSearchPanel.empty") }}
              </div>
              <div v-else class="flex flex-col gap-1">
                <button
                  v-for="item in titleMatches"
                  :key="String(item.conversationId || '').trim()"
                  type="button"
                  class="flex w-full items-center gap-3 rounded-lg bg-base-100 px-3 py-2 text-left transition-colors hover:bg-base-200"
                  @click="emit('select', String(item.conversationId || '').trim())"
                >
                  <span class="min-w-0 flex-1 truncate text-sm">{{ conversationTitle(item) }}</span>
                  <span class="shrink-0 text-xs text-base-content/40">{{ formatRecentTime(item.lastMessageAt || item.updatedAt || "") }}</span>
                </button>
              </div>
            </template>

            <template v-else-if="showIdle">
              <div class="px-2 py-10 text-center text-sm text-base-content/40">
                {{ error || t("chat.conversationSearchPanel.idleHint") }}
              </div>
            </template>

            <template v-else-if="loading">
              <div
                class="flex items-center justify-center py-10"
                :aria-label="t('chat.conversationSearchPanel.searching')"
              >
                <AppLoading size="md" class="text-base-content/50" />
              </div>
            </template>

            <template v-else>
              <div v-for="group in hitGroups" :key="group.conversationId" class="flex flex-col gap-1.5 pb-4">
                <button
                  type="button"
                  class="flex items-baseline gap-3 rounded-lg px-2 pb-0.5 text-left"
                  @click="emit('select', group.conversationId)"
                >
                  <span class="min-w-0 flex-1 truncate text-sm font-medium">{{ group.title }}</span>
                  <span class="shrink-0 text-xs text-base-content/40">{{ formatRecentTime(group.time) }}</span>
                </button>
                <button
                  v-for="(hit, index) in group.hits"
                  :key="`${group.conversationId}-${index}`"
                  type="button"
                  class="block w-full rounded-lg bg-base-100 px-3 py-2 text-left text-xs leading-relaxed text-base-content/70 transition-colors hover:text-base-content"
                  @click="emit('select', group.conversationId)"
                >
                  <span class="line-clamp-2"><InlineMarkdownText :text="hit.snippet" /></span>
                </button>
              </div>
              <div v-if="hits.length === 0" class="px-2 py-10 text-center text-sm text-base-content/40">
                {{ error || t("chat.conversationSearchPanel.empty") }}
              </div>
            </template>
          </div>
        </OverlayScrollArea>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import {
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
} from "reka-ui";
import AppIcon from "../../shared/components/AppIcon.vue";
import AppLoading from "../../shared/components/AppLoading.vue";
import { useI18n } from "vue-i18n";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import InlineMarkdownText from "../markdown/InlineMarkdownText.vue";
import ConfigValueSelect from "../../config/components/ConfigValueSelect.vue";
import { formatConversationListTime } from "../utils/conversation-time";
import { formatConversationFallbackTitle, resolveConversationDisplayTitle } from "../utils/conversation-title";
import {
  conversationMatchesTitleSearch,
  type ConversationTitleSearchLabels,
} from "../utils/conversation-title-filter";
import type { ChatConversationOverviewItem } from "../../../types/app";
import {
  useConversationSearch,
  type ConversationSearchAgentOption,
  type ConversationSearchHit,
  type ConversationSearchWorkspaceOption,
} from "../composables/use-conversation-search";

type SearchMode = "title" | "content";

const props = withDefaults(defineProps<{
  open: boolean;
  conversations?: ChatConversationOverviewItem[];
  agentOptions?: ConversationSearchAgentOption[];
  workspaceOptions?: ConversationSearchWorkspaceOption[];
  notice?: string;
}>(), {
  conversations: () => [],
  agentOptions: () => [],
  workspaceOptions: () => [],
  notice: "",
});

const emit = defineEmits<{
  (e: "close"): void;
  (e: "select", conversationId: string): void;
}>();

const { t, locale } = useI18n();
const inputRef = ref<HTMLInputElement | null>(null);
const searchMode = ref<SearchMode>("content");
const { query, sourceMode, agentId, workspacePath, days, hits, loading, error, searched, search } = useConversationSearch();
const contentError = error;

const normalizedQuery = computed(() => String(query.value || "").trim().toLocaleLowerCase());

const placeholderText = computed(() => (
  searchMode.value === "title"
    ? t("chat.conversationSearchPanel.titlePlaceholder")
    : t("chat.conversationSearchPanel.placeholder")
));

const titleSearchLabels = computed<ConversationTitleSearchLabels>(() => ({
  locale: locale.value,
  untitledLabel: t("chat.untitledConversation"),
  systemNotificationLabel: t("chat.systemPersona"),
  noPreviewLabel: t("chat.conversationNoPreview"),
  previewPdfLabel: t("chat.previewPdf"),
  previewImageLabel: t("chat.previewImage"),
  previewAudioLabel: t("chat.previewAudio"),
  previewAttachmentLabel: t("chat.previewAttachment"),
}));

const titleMatches = computed<ChatConversationOverviewItem[]>(() => {
  const keyword = normalizedQuery.value;
  if (!keyword) return [];
  return props.conversations
    .filter((item) => !item.isSystemNotificationConversation)
    .filter((item) => conversationMatchesTitleSearch(item, keyword, titleSearchLabels.value))
    .sort((left, right) => conversationTimeValue(right) - conversationTimeValue(left));
});

const sourceOptions = computed<Array<{ value: string; label: string }>>(() => [
  { value: "localConversation", label: t("chat.conversationSearchPanel.sourceLocal") },
  { value: "contact", label: t("chat.conversationSearchPanel.sourceContact") },
]);

const timeOptions = computed<Array<{ value: string; label: string }>>(() => [
  { value: "0", label: t("chat.conversationSearchPanel.timeAny") },
  { value: "7", label: t("chat.conversationSearchPanel.time7d") },
  { value: "30", label: t("chat.conversationSearchPanel.time30d") },
  { value: "90", label: t("chat.conversationSearchPanel.time90d") },
  { value: "365", label: t("chat.conversationSearchPanel.time365d") },
]);

const agentFilterOptions = computed<Array<{ value: string; label: string }>>(() => props.agentOptions
  .filter((item) => String(item.name || "").trim() && item.name !== item.id)
  .map((item) => ({ value: item.id, label: item.name })));

const workspaceFilterOptions = computed<Array<{ value: string; label: string }>>(() => props.workspaceOptions
  .map((item) => ({ value: item.path, label: item.label })));

const showIdle = computed(() => !searched.value);

type HitGroup = { conversationId: string; title: string; time: string; hits: ConversationSearchHit[] };

const HITS_PER_GROUP = 3;

const hitGroups = computed<HitGroup[]>(() => {
  const groups = new Map<string, HitGroup>();
  for (const hit of hits.value) {
    const id = String(hit.conversationId || "").trim();
    if (!id) continue;
    const existing = groups.get(id);
    if (existing) {
      if (existing.hits.length < HITS_PER_GROUP) existing.hits.push(hit);
      continue;
    }
    groups.set(id, { conversationId: id, title: hitTitle(hit), time: hit.createdAt, hits: [hit] });
  }
  return Array.from(groups.values());
});

watch(
  () => props.open,
  async (open) => {
    if (!open) return;
    await nextTick();
    inputRef.value?.focus();
  },
);

function handleOpenChange(value: boolean) {
  if (!value) emit("close");
}

function handleOpenAutoFocus(event: Event) {
  event.preventDefault();
  void nextTick(() => inputRef.value?.focus());
}

function setMode(mode: SearchMode) {
  if (searchMode.value === mode) return;
  searchMode.value = mode;
  error.value = "";
  void nextTick(() => inputRef.value?.focus());
}

function handleEnter() {
  if (searchMode.value === "content") void search();
}

function triggerSearch() {
  void search();
}

function conversationTimeValue(item: ChatConversationOverviewItem): number {
  return Date.parse(String(item.updatedAt || item.lastMessageAt || "").trim()) || 0;
}

function conversationTitle(item: ChatConversationOverviewItem): string {
  return resolveConversationDisplayTitle(item, {
    locale: locale.value,
    untitledLabel: t("chat.untitledConversation"),
    systemNotificationLabel: t("chat.systemPersona"),
  });
}

function hitTitle(hit: ConversationSearchHit): string {
  const conversationId = String(hit.conversationId || "").trim();
  const candidates = [hit.conversationTitle, hit.conversationSummaryTitle];
  for (const value of candidates) {
    const raw = String(value || "").trim();
    if (raw && raw !== conversationId) return raw;
  }
  // 会话本身没有标题时，跟侧栏一样退到最近活动时间，而不是把一堆会话都显示成「未命名会话」。
  const fallback = formatConversationFallbackTitle(hit.conversationUpdatedAt, locale.value);
  return fallback || t("chat.untitledConversation");
}

function formatRecentTime(raw: string): string {
  const value = String(raw || "").trim();
  if (!value) return "";
  return formatConversationListTime(value, locale.value);
}
</script>
