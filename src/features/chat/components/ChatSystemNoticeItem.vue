<template>
  <div
    :data-system-notice-id="noticeId"
    :class="[
      'pai-system-notice-row min-w-0 py-0.5',
      mobileView ? 'pai-system-notice-row-mobile' : (assistantBubbleBackgroundEnabled ? 'px-5' : 'px-8'),
    ]"
  >
    <button
      type="button"
      class="group inline-flex min-h-7 max-w-full items-center gap-1.5 rounded-field -ml-2 px-2 py-1 text-left text-xs transition-colors"
      :class="expanded
        ? 'bg-base-300/55 text-base-content/85'
        : 'text-base-content/55 hover:bg-base-300/60 hover:text-base-content/85'"
      :aria-expanded="expanded"
      data-selection-ignore="true"
      @click="handleToggle"
    >
      <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-current opacity-60" aria-hidden="true" />
      <span class="min-w-0 truncate font-medium">{{ headerLabel }}</span>
      <AppIcon
        name="chevron-right"
        class="pai-system-notice-chevron h-3 w-3 shrink-0 opacity-50 transition-transform duration-150 group-hover:opacity-85"
        :class="{ 'rotate-90 opacity-85': expanded }"
        aria-hidden="true"
      />
    </button>

    <div
      class="pai-system-notice-collapse"
      :class="{ 'is-open': expanded }"
      :inert="!expanded || undefined"
      @transitionend="onCollapseTransitionEnd"
    >
      <div class="pai-system-notice-collapse-inner">
        <div
          v-if="expanded || closing"
          class="mt-1.5 rounded-box border border-base-300 bg-base-100/75 px-3 py-2 text-xs text-base-content/85"
        >
          <AppMarkdownRenderer
            v-if="displayText"
            class="pai-markdown-content max-w-none text-xs leading-relaxed text-base-content/85"
            :text="displayText"
            :is-dark="markdownIsDark"
            :local-image-base-path="currentWorkspaceRootPath"
            @open-image-preview="handleOpenImagePreview"
            @click="handleAssistantLinkClick"
          />
          <div v-else-if="block.attachmentFiles.length === 0" class="text-xs leading-relaxed text-base-content/85">
            {{ headerLabel }}
          </div>

          <div
            v-if="block.attachmentFiles.length > 0"
            class="mt-1.5 flex flex-wrap gap-1.5 text-xs text-base-content/65"
          >
            <span
              v-for="(file, idx) in block.attachmentFiles"
              :key="`${noticeId}-att-${idx}`"
              class="rounded-field bg-base-200 px-2 py-0.5"
            >
              {{ file.fileName }}
            </span>
          </div>

          <div class="mt-2 flex items-center justify-between gap-2 text-xs text-base-content/45">
            <span class="tabular-nums">{{ formattedTime }}</span>
            <div class="flex items-center gap-1">
              <button
                v-if="copyableText"
                type="button"
                class="rounded-field px-1.5 py-0.5 text-xs text-base-content/55 transition-colors hover:bg-base-300/60 hover:text-base-content/85"
                @click.stop="handleCopy"
              >
                {{ copied ? t("chat.systemNotice.copied") : t("common.copy") }}
              </button>
              <button
                type="button"
                class="rounded-field px-1.5 py-0.5 text-xs text-base-content/55 transition-colors hover:bg-base-300/60 hover:text-base-content/85"
                @click.stop="handleToggle"
              >
                {{ t("common.collapse") }}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { ChatMessageBlock } from "../../../types/app";
import { writeTransportClipboardText } from "../../../services/tauri-api";
import { formatIsoToLocalDateTime } from "../../../utils/time";
import { useChatMessageAppearance } from "../../shell/composables/use-chat-message-appearance";
import AppIcon from "../../shared/components/AppIcon.vue";
import { AppMarkdownRenderer } from "../markdown";
import type { MarkdownImagePreviewPayload } from "../markdown/MarkdownImage";
import { formatRecentRelativeTime } from "../../shared/utils/relative-time";
import {
  parseSystemNoticeContent,
  resolveSystemNoticeKind,
  systemNoticeKindI18nKey,
} from "../utils/system-notice-display";

const props = withDefaults(defineProps<{
  noticeId: string;
  block: ChatMessageBlock;
  expanded?: boolean;
  markdownIsDark: boolean;
  currentWorkspaceRootPath?: string;
  mobileView?: boolean;
}>(), {
  expanded: false,
  currentWorkspaceRootPath: "",
  mobileView: false,
});

const emit = defineEmits<{
  (e: "toggle", noticeId: string): void;
  (e: "assistantLinkClick", event: MouseEvent): void;
  (e: "openImagePreview", payload: MarkdownImagePreviewPayload): void;
}>();

const { t } = useI18n();
const { assistantBubbleBackgroundEnabled, chatTimeDisplayMode } = useChatMessageAppearance();

const closing = ref(false);
const copied = ref(false);
let copiedTimer: ReturnType<typeof setTimeout> | null = null;

function prefersReducedMotion(): boolean {
  return typeof window !== "undefined"
    && typeof window.matchMedia === "function"
    && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

watch(() => props.expanded, (nextExpanded, prevExpanded) => {
  if (nextExpanded) {
    closing.value = false;
  } else if (prevExpanded) {
    closing.value = !prefersReducedMotion();
  }
});

onBeforeUnmount(() => {
  if (copiedTimer) {
    clearTimeout(copiedTimer);
    copiedTimer = null;
  }
});

const kindLabel = computed(() => t(systemNoticeKindI18nKey(resolveSystemNoticeKind(props.block))));
const parsedContent = computed(() => parseSystemNoticeContent(props.block));
const headerLabel = computed(() => parsedContent.value.title || kindLabel.value);
const displayText = computed(() => parsedContent.value.body);
const copyableText = computed(() => displayText.value || headerLabel.value);

const formattedTime = computed(() => {
  if (!props.block.createdAt) return "";
  if (chatTimeDisplayMode.value === "absolute") {
    return formatIsoToLocalDateTime(props.block.createdAt, "");
  }
  return formatRecentRelativeTime(props.block.createdAt, Date.now(), t);
});

function handleToggle(): void {
  emit("toggle", props.noticeId);
}

function onCollapseTransitionEnd(event: TransitionEvent): void {
  if (event.target !== event.currentTarget || event.propertyName !== "grid-template-rows") return;
  if (!props.expanded) {
    closing.value = false;
  }
}

function handleOpenImagePreview(payload: MarkdownImagePreviewPayload): void {
  emit("openImagePreview", payload);
}

function handleAssistantLinkClick(event: MouseEvent): void {
  emit("assistantLinkClick", event);
}

async function handleCopy(): Promise<void> {
  const text = copyableText.value;
  if (!text) return;
  try {
    await writeTransportClipboardText(text);
    copied.value = true;
    if (copiedTimer) clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => {
      copied.value = false;
      copiedTimer = null;
    }, 1500);
  } catch {
    copied.value = false;
  }
}
</script>

<style scoped>
.pai-system-notice-row.pai-system-notice-row-mobile {
  padding-inline: 0.5rem;
}

.pai-system-notice-collapse {
  display: grid;
  grid-template-rows: 0fr;
  transition: grid-template-rows 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.pai-system-notice-collapse.is-open {
  grid-template-rows: 1fr;
}

.pai-system-notice-collapse-inner {
  min-height: 0;
  overflow: clip;
}

@media (prefers-reduced-motion: reduce) {
  .pai-system-notice-collapse,
  .pai-system-notice-chevron {
    transition: none;
  }
}
</style>
