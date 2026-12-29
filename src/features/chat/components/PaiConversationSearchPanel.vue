<template>
  <DialogRoot :open="open" @update:open="handleOpenChange">
    <DialogPortal>
      <DialogOverlay class="fixed inset-0 z-50 bg-neutral/30 backdrop-blur-[1px]" />
      <DialogContent
        class="fixed left-1/2 top-[8%] z-50 flex h-[84vh] max-h-[84vh] w-[min(92vw,42rem)] -translate-x-1/2 flex-col overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-2xl outline-none"
        @open-auto-focus="handleOpenAutoFocus"
        @pointer-down-outside="handleDialogPointerDownOutside"
      >
        <DialogTitle class="sr-only">{{ t("chat.conversationSearchPanel.openTitle") }}</DialogTitle>
        <DialogDescription class="sr-only">{{ t("chat.conversationSearchPanel.description") }}</DialogDescription>

        <div class="shrink-0 border-b border-base-300 px-4 pb-2.5 pt-3">
          <div class="flex items-center gap-2">
            <div class="join flex min-w-0 flex-1">
              <label class="input input-sm join-item min-w-0 flex-1 bg-base-100">
                <AppIcon name="search" class="h-[1em] opacity-50" />
                <input
                  ref="inputRef"
                  v-model="query"
                  class="min-w-0 w-full"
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
                :class="searchNeedsRefresh ? 'btn-primary' : ''"
                :disabled="loading || !query.trim()"
                @click="triggerSearch"
              >
                {{ loading ? t("chat.conversationSearchPanel.searching") : t("chat.conversationSearchPanel.searchAction") }}
              </button>
            </div>
            <PaiSegmentedControl
              :model-value="searchMode"
              :options="searchModeOptions"
              :full-width="false"
              class="shrink-0"
              size="sm"
              :aria-label="t('chat.conversationSearchPanel.modeLabel')"
              @change="setMode"
            />
            <DropdownMenuRoot>
              <DropdownMenuTrigger as-child>
                <button
                  type="button"
                  class="btn btn-ghost btn-xs h-7 min-h-7 w-7 min-w-7 shrink-0 p-0"
                  :title="sortButtonTitle"
                  :aria-label="t('chat.conversationSearchPanel.sortLabel')"
                >
                  <AppIcon name="list-filter" class="h-4 w-4" />
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuPortal>
                <DropdownMenuContent
                  align="end"
                  :side-offset="6"
                  class="z-[1300] w-40 rounded-box border border-base-300 bg-base-100 p-1 text-base-content shadow-xl"
                >
                  <DropdownMenuRadioGroup v-model="sortMode" class="menu menu-sm w-full p-0">
                    <DropdownMenuRadioItem
                      v-for="option in sortOptions"
                      :key="option.value"
                      :value="option.value"
                      class="flex cursor-pointer items-center gap-2 rounded-field px-3 py-2 text-sm outline-none data-[highlighted]:bg-base-200"
                    >
                      <span class="min-w-0 flex-1">{{ option.label }}</span>
                      <DropdownMenuItemIndicator>
                        <AppIcon name="check" class="h-3 w-3" />
                      </DropdownMenuItemIndicator>
                    </DropdownMenuRadioItem>
                  </DropdownMenuRadioGroup>
                </DropdownMenuContent>
              </DropdownMenuPortal>
            </DropdownMenuRoot>
            <DialogClose as-child>
              <button
                type="button"
                class="btn btn-ghost btn-xs h-7 min-h-7 w-7 min-w-7 shrink-0 p-0"
                :title="t('chat.conversationSearchPanel.close')"
                :aria-label="t('chat.conversationSearchPanel.close')"
              >
                <AppIcon name="close" class="h-4 w-4" />
              </button>
            </DialogClose>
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
              <div v-if="titleMatches.length === 0" class="px-2 py-10 text-center text-sm text-base-content/40">
                {{ t("chat.conversationSearchPanel.empty") }}
              </div>
              <div v-else class="flex flex-col gap-1">
                <button
                  v-for="item in titleMatches"
                  :key="String(item.conversationId || '').trim()"
                  type="button"
                  class="flex w-full items-center gap-2 rounded-lg bg-base-100 px-3 py-2 text-left transition-colors hover:bg-base-200"
                  @click="selectConversation(item)"
                >
                  <span class="min-w-0 truncate text-sm">{{ conversationTitle(item) }}</span>
                  <span
                    v-if="conversationWorkspaceLabel(item)"
                    class="flex min-w-0 max-w-28 shrink-0 items-center gap-1 text-xs text-base-content/65"
                    :title="item.workspaceRootPath || conversationWorkspaceLabel(item)"
                  >
                    <AppIcon name="folder" class="size-3 shrink-0" />
                    <span class="truncate">{{ conversationWorkspaceLabel(item) }}</span>
                  </span>
                  <span
                    v-if="conversationAgentLabel(item)"
                    class="flex min-w-0 max-w-20 shrink-0 items-center gap-1 text-xs text-base-content/45"
                  >
                    <AppIcon name="user" class="size-3 shrink-0" />
                    <span class="truncate">{{ conversationAgentLabel(item) }}</span>
                  </span>
                  <span class="ml-auto shrink-0 text-xs text-base-content/40">{{ formatRecentTime(item.lastMessageAt || item.updatedAt || "") }}</span>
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
              <div v-if="hits.length > 0" class="flex flex-col divide-y divide-base-200/70">
                <button
                  v-for="(hit, index) in sortedHits"
                  :key="`${hit.conversationId}-${index}`"
                  type="button"
                  class="flex w-full flex-col gap-1 rounded-field px-1 py-2.5 text-left transition-colors hover:bg-base-200/60"
                  @click="selectConversation(hit)"
                >
                  <span class="flex min-w-0 items-center gap-2">
                    <span class="min-w-0 truncate text-sm font-medium">
                      <template v-for="(part, partIndex) in highlightSegments(hitTitle(hit))" :key="partIndex">
                        <span v-if="part.hit" class="text-primary">{{ part.text }}</span>
                        <template v-else>{{ part.text }}</template>
                      </template>
                    </span>
                    <span
                      v-if="hitWorkspaceLabel(hit)"
                      class="flex min-w-0 max-w-28 shrink-0 items-center gap-1 text-xs font-normal text-base-content/65"
                      :title="hit.workspacePath || hitWorkspaceLabel(hit)"
                    >
                      <AppIcon name="folder" class="size-3 shrink-0" />
                      <span class="truncate">{{ hitWorkspaceLabel(hit) }}</span>
                    </span>
                    <span
                      v-if="hitAgentLabel(hit)"
                      class="flex min-w-0 max-w-20 shrink-0 items-center gap-1 text-xs font-normal text-base-content/45"
                    >
                      <AppIcon name="user" class="size-3 shrink-0" />
                      <span class="truncate">{{ hitAgentLabel(hit) }}</span>
                    </span>
                    <span class="ml-auto shrink-0 text-xs text-base-content/45">{{ formatRecentTime(hit.conversationUpdatedAt || hit.createdAt) }}</span>
                  </span>
                  <span class="line-clamp-2 break-words text-xs leading-5 text-base-content/65">
                    <template v-for="(part, partIndex) in highlightSegments(stripPreviewMarkdown(hit.snippet))" :key="partIndex">
                      <span v-if="part.hit" class="text-primary">{{ part.text }}</span>
                      <template v-else>{{ part.text }}</template>
                    </template>
                  </span>
                </button>
              </div>
              <div v-else class="px-2 py-10 text-center text-sm text-base-content/45">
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
  DropdownMenuContent,
  DropdownMenuItemIndicator,
  DropdownMenuPortal,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuRoot,
  DropdownMenuTrigger,
} from "reka-ui";
import AppIcon from "../../shared/components/AppIcon.vue";
import AppLoading from "../../shared/components/AppLoading.vue";
import { useI18n } from "vue-i18n";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import { stripPreviewMarkdown } from "../../../utils/chat-message-semantics";
import ConfigValueSelect from "../../config/components/ConfigValueSelect.vue";
import PaiSegmentedControl, { type PaiSegmentedControlOption } from "../../shared/components/PaiSegmentedControl.vue";
import { formatConversationListTime } from "../utils/conversation-time";
import { formatConversationFallbackTitle, resolveConversationDisplayTitle } from "../utils/conversation-title";
import { USER_PERSONA_ID } from "../../shared/builtin-persona-ids";
import {
  conversationMatchesTitleSearch,
  type ConversationTitleSearchLabels,
} from "../utils/conversation-title-filter";
import type { ChatConversationOverviewItem } from "../../../types/app";
import {
  useConversationSearch,
  type ConversationSearchAgentOption,
  type ConversationSearchHit,
  type ConversationSearchSelection,
  type ConversationSearchWorkspaceOption,
} from "../composables/use-conversation-search";

type SearchMode = "title" | "content";
type SearchSortMode = "name" | "time" | "project" | "agent";
type SearchSortValues = { name: string; time: number; project: string; agent: string };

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
  (e: "select", selection: ConversationSearchSelection): void;
}>();

function selectConversation(selection: ConversationSearchSelection) {
  emit("select", {
    conversationId: selection.conversationId,
    parentConversationId: selection.parentConversationId,
    conversationKind: selection.conversationKind,
  });
}

const { t, locale } = useI18n();
const inputRef = ref<HTMLInputElement | null>(null);
const searchMode = ref<SearchMode>("title");
const sortMode = ref<SearchSortMode>("time");
const sortOptions = computed<Array<{ value: SearchSortMode; label: string }>>(() => [
  { value: "name", label: t("chat.conversationSearchPanel.sortName") },
  { value: "time", label: t("chat.conversationSearchPanel.sortTime") },
  { value: "project", label: t("chat.conversationSearchPanel.sortProject") },
  { value: "agent", label: t("chat.conversationSearchPanel.sortAgent") },
]);
const sortButtonTitle = computed(() => `${t("chat.conversationSearchPanel.sortLabel")}: ${sortOptions.value.find((option) => option.value === sortMode.value)?.label}`);
const sortCollator = computed(() => new Intl.Collator(locale.value, { numeric: true, sensitivity: "base" }));
const searchModeOptions = computed<Array<PaiSegmentedControlOption<SearchMode>>>(() => [
  { value: "title", label: t("chat.conversationSearchPanel.modeTitle") },
  { value: "content", label: t("chat.conversationSearchPanel.modeContent") },
]);
const { query, sourceMode, agentId, workspacePath, days, hits, loading, error, searched, searchNeedsRefresh, search } = useConversationSearch();
const contentError = error;

const normalizedQuery = computed(() => String(query.value || "").trim().toLocaleLowerCase());
const highlightRegexSource = computed(() => {
  const terms = Array.from(new Set(normalizedQuery.value.split(/\s+/).filter(Boolean)));
  if (terms.length === 0) return "";
  return terms
    .sort((left, right) => right.length - left.length)
    .map((term) => term.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
    .join("|");
});

type HighlightSegment = { text: string; hit: boolean };

function highlightSegments(text: string): HighlightSegment[] {
  const raw = String(text || "");
  if (!raw) return [];
  const source = highlightRegexSource.value;
  if (!source) return [{ text: raw, hit: false }];
  const hitPattern = new RegExp(`^(?:${source})$`, "i");
  return raw
    .split(new RegExp(`(${source})`, "gi"))
    .filter((part) => part !== "")
    .map((part) => ({ text: part, hit: hitPattern.test(part) }));
}

const placeholderText = computed(() => (
  searchMode.value === "title"
    ? t("chat.conversationSearchPanel.titlePlaceholder")
    : t("chat.conversationSearchPanel.placeholder")
));

const titleSearchLabels = computed<ConversationTitleSearchLabels>(() => ({
  locale: locale.value,
  untitledLabel: t("chat.untitledConversation"),
  draftLabel: t("chat.draftRecipientDefaultTitle"),
  systemNotificationLabel: t("chat.systemPersona"),
  noPreviewLabel: t("chat.conversationNoPreview"),
  previewPdfLabel: t("chat.previewPdf"),
  previewImageLabel: t("chat.previewImage"),
  previewAudioLabel: t("chat.previewAudio"),
  previewAttachmentLabel: t("chat.previewAttachment"),
}));

const titleMatches = computed<ChatConversationOverviewItem[]>(() => {
  const keyword = normalizedQuery.value;
  return props.conversations
    .filter((item) => !keyword || (!item.isSystemNotificationConversation
      && conversationMatchesTitleSearch(item, keyword, titleSearchLabels.value)))
    .map((item) => ({
      item,
      name: conversationTitle(item),
      time: conversationTimeValue(item),
      project: conversationWorkspaceLabel(item),
      agent: conversationAgentLabel(item),
    }))
    .sort(compareSearchSortValues)
    .map(({ item }) => item);
});

const sortedHits = computed(() => hits.value
  .map((hit) => ({
    hit,
    name: hitTitle(hit),
    time: Date.parse(hit.conversationUpdatedAt || hit.createdAt) || 0,
    project: hitWorkspaceLabel(hit),
    agent: hitAgentLabel(hit),
  }))
  .sort(compareSearchSortValues)
  .map(({ hit }) => hit));

function compareSearchSortValues(left: SearchSortValues, right: SearchSortValues): number {
  let order = 0;
  switch (sortMode.value) {
    case "name":
      order = sortCollator.value.compare(left.name, right.name);
      break;
    case "time":
      order = right.time - left.time;
      break;
    case "project":
      order = sortCollator.value.compare(left.project, right.project);
      break;
    case "agent":
      order = sortCollator.value.compare(left.agent, right.agent);
      break;
  }
  return order || right.time - left.time || sortCollator.value.compare(left.name, right.name);
}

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

watch(
  () => props.open,
  async (open) => {
    if (!open) return;
    searchMode.value = "title";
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

function handleDialogPointerDownOutside(event: unknown) {
  const customEvent = event as { detail?: { originalEvent?: Event }; preventDefault?: () => void };
  const originalTarget = customEvent.detail?.originalEvent?.target;
  if (originalTarget instanceof Element && originalTarget.closest("[data-pai-dropdown-panel]")) {
    customEvent.preventDefault?.();
  }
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
    draftLabel: t("chat.draftRecipientDefaultTitle"),
    systemNotificationLabel: t("chat.systemPersona"),
  });
}

function conversationWorkspaceLabel(item: ChatConversationOverviewItem): string {
  const path = String(item.workspaceRootPath || "").trim();
  const known = path ? workspaceLabelByPath.value.get(path) : "";
  const label = String(item.workspaceLabel || "").trim() || known;
  if (label) return label;
  if (!path) return "";
  const normalized = path.replace(/[\\/]+$/, "");
  const segments = normalized.split(/[\\/]+/).filter(Boolean);
  return segments[segments.length - 1] || path;
}

function conversationAgentLabel(item: ChatConversationOverviewItem): string {
  const agentId = String(item.agentId || "").trim();
  if (!agentId) return "";
  const known = agentLabelById.value.get(agentId);
  if (known) return known;
  if (agentId === USER_PERSONA_ID) return t("archives.roleUser");
  return agentId;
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

const agentLabelById = computed(() => new Map(props.agentOptions.map((item) => [item.id, item.name])));
const workspaceLabelByPath = computed(() => new Map(props.workspaceOptions.map((item) => [item.path, item.label])));

function hitAgentLabel(hit: ConversationSearchHit): string {
  const agentId = String(hit.agentId || "").trim();
  if (!agentId) return "";
  const known = agentLabelById.value.get(agentId);
  if (known) return known;
  if (agentId === USER_PERSONA_ID) return t("archives.roleUser");
  return agentId;
}

function hitWorkspaceLabel(hit: ConversationSearchHit): string {
  const name = String(hit.workspaceName || "").trim();
  if (name) return name;
  const path = String(hit.workspacePath || "").trim();
  if (!path) return "";
  const known = workspaceLabelByPath.value.get(path);
  if (known) return known;
  const normalized = path.replace(/[\\/]+$/, "");
  const segments = normalized.split(/[\\/]+/).filter(Boolean);
  return segments[segments.length - 1] || path;
}
</script>
