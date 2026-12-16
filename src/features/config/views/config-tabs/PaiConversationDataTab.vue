<template>
  <SettingsPageShell
    area="data"
    :tabs="conversationDataTabs"
    :tab="viewMode"
    no-scroll
    @update:tab="onConversationDataTabChange"
  >
    <template #actions>
      <div class="flex shrink-0 items-center gap-1">
        <button
          type="button"
          class="btn btn-ghost btn-md btn-square"
          :title="t('archives.refresh')"
          :aria-label="t('archives.refresh')"
          @click="loadArchives()"
        >
          <AppIcon name="refresh-cw" class="size-4" />
        </button>
        <DropdownMenuRoot v-if="viewMode === 'archive'">
          <DropdownMenuTrigger as-child>
            <button
              type="button"
              class="btn btn-ghost btn-md btn-square"
              :title="t('archives.actions')"
              :aria-label="t('archives.actions')"
            >
              <AppIcon name="more-horizontal" class="size-4" />
            </button>
          </DropdownMenuTrigger>
          <DropdownMenuPortal>
            <DropdownMenuContent
              as="ul"
              :data-theme="teleportTheme"
              align="end"
              :side-offset="6"
              class="menu z-[1300] w-48 rounded-box border border-base-300 bg-base-100 p-1 text-base-content shadow-xl"
            >
              <li>
                <DropdownMenuItem as="button" type="button" @select="handleArchiveMenuImport">
                  <AppIcon name="import" class="size-4" />
                  <span>{{ t("archives.importJson") }}</span>
                </DropdownMenuItem>
              </li>
              <li>
                <DropdownMenuItem
                  as="button"
                  type="button"
                  :disabled="!selectedArchiveId"
                  @select="handleArchiveMenuUnarchive"
                >
                  <AppIcon name="undo" class="size-4" />
                  <span>{{ t("archives.unarchive") }}</span>
                </DropdownMenuItem>
              </li>
              <DropdownMenuSeparator as="li" class="my-0.5 h-px bg-base-200" />
              <li>
                <DropdownMenuItem
                  as="button"
                  type="button"
                  :disabled="!selectedArchiveId"
                  @select="handleArchiveMenuExportMarkdown"
                >
                  <AppIcon name="file-down" class="size-4" />
                  <span>{{ t("archives.exportMarkdown") }}</span>
                </DropdownMenuItem>
              </li>
              <li>
                <DropdownMenuItem
                  as="button"
                  type="button"
                  :disabled="!selectedArchiveId"
                  @select="handleArchiveMenuExportJson"
                >
                  <AppIcon name="file-json" class="size-4" />
                  <span>{{ t("archives.exportJson") }}</span>
                </DropdownMenuItem>
              </li>
            </DropdownMenuContent>
          </DropdownMenuPortal>
        </DropdownMenuRoot>
        <button
          type="button"
          class="btn btn-ghost btn-md btn-square text-error"
          :title="t('common.delete')"
          :aria-label="t('common.delete')"
          :disabled="!canDeleteCurrent"
          @click="requestCurrentDelete"
        >
          <AppIcon name="trash" class="size-4" />
        </button>
        <input
          ref="archiveImportInputRef"
          type="file"
          accept=".json,application/json"
          class="hidden"
          @change="onArchiveImportChange"
        />
      </div>
    </template>

    <!-- 线框网格：左列表 | 右消息，全幅铺开，只有发丝分割线，不套圆角卡片 -->
    <div class="grid h-full min-h-0 grid-cols-1 bg-base-200 md:grid-cols-[15rem_minmax(0,1fr)]">
      <!-- 左列：会话列表（reka-ui Listbox） -->
      <section class="flex h-40 min-h-0 flex-col border-b border-base-300 md:h-auto md:border-b-0 md:border-r">
        <OverlayScrollArea class="min-h-0 flex-1" scroller-class="h-full">
          <ListboxRoot
            :model-value="activeSelectedId"
            selection-behavior="replace"
            class="h-full"
            @update:model-value="onSelectActiveListItem"
          >
            <ListboxContent class="flex min-h-full flex-col gap-0.5 p-1 outline-none">
              <ListboxItem
                v-for="item in activeListItems"
                :key="item.key"
                :value="item.key"
                class="flex min-w-0 cursor-pointer items-start gap-2 rounded-field px-2.5 py-2 text-left outline-none transition-colors data-[highlighted]:bg-base-300/60 data-[state=checked]:bg-base-300 data-[state=checked]:font-medium data-[state=checked]:text-primary"
              >
                <span class="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span class="block w-full truncate text-sm">{{ item.title }}</span>
                  <span v-if="item.subtitle" class="block w-full truncate text-xs text-base-content/65">{{ item.subtitle }}</span>
                </span>
                <DropdownMenuRoot v-if="viewMode === 'archive'">
                  <DropdownMenuTrigger as-child>
                    <button
                      type="button"
                      class="btn btn-ghost btn-xs btn-square shrink-0"
                      :title="t('common.more')"
                      :aria-label="t('common.more')"
                      @click.stop
                      @keydown.stop
                    >
                      <AppIcon name="more-horizontal" class="size-4" />
                    </button>
                  </DropdownMenuTrigger>
                  <DropdownMenuPortal>
                    <DropdownMenuContent
                      as="ul"
                      :data-theme="teleportTheme"
                      align="end"
                      :side-offset="4"
                      class="menu z-[1300] w-44 rounded-box border border-base-300 bg-base-100 p-1 text-base-content shadow-xl"
                    >
                      <li>
                        <DropdownMenuItem
                          as="button"
                          type="button"
                          @select="moveArchiveToActive(item.key)"
                        >
                          <AppIcon name="undo" class="size-4" />
                          <span>{{ t("archives.moveToActive") }}</span>
                        </DropdownMenuItem>
                      </li>
                      <li>
                        <DropdownMenuItem
                          as="button"
                          type="button"
                          class="text-error"
                          @select="requestArchiveItemDelete(item.key)"
                        >
                          <AppIcon name="trash" class="size-4" />
                          <span>{{ t("common.delete") }}</span>
                        </DropdownMenuItem>
                      </li>
                    </DropdownMenuContent>
                  </DropdownMenuPortal>
                </DropdownMenuRoot>
              </ListboxItem>
              <div
                v-if="activeListItems.length === 0"
                class="flex flex-1 flex-col items-center justify-center gap-1.5 px-3 py-6 text-center"
              >
                <AppIcon name="inbox" class="size-6 text-base-content/45" />
                <span class="text-sm text-base-content/65">{{ t("archives.emptyList") }}</span>
              </div>
            </ListboxContent>
          </ListboxRoot>
        </OverlayScrollArea>
      </section>

      <!-- 右列：消息记录 -->
      <section class="flex min-h-0 min-w-0 flex-col">
        <OverlayScrollArea ref="messageScrollAreaRef" class="min-h-0 flex-1" scroller-class="h-full">
            <div class="flex min-h-full flex-col">
              <div
                v-if="visibleMessages.length > 0 && activeBlocks.length > 0"
                class="sticky top-0 z-10 flex items-center justify-between gap-2 border-b border-base-300 bg-base-200 px-3 py-2"
              >
                <button
                  type="button"
                  class="btn btn-md btn-ghost"
                  :disabled="!activeHasPrevBlock"
                  @click="focusAdjacentArchiveBlock(-1)"
                >
                  {{ t("archives.prevBlock") }}
                </button>
                <div class="min-w-0 flex-1 text-center">
                  <div class="truncate text-sm">{{ selectedArchiveBlockSummaryLabel }}</div>
                  <div class="truncate text-xs text-base-content/65">{{ selectedArchiveBlockRangeLabel }}</div>
                </div>
                <button
                  type="button"
                  class="btn btn-md btn-ghost"
                  :disabled="!activeHasNextBlock"
                  @click="focusAdjacentArchiveBlock(1)"
                >
                  {{ t("archives.nextBlock") }}
                </button>
              </div>

              <div
                v-if="visibleMessages.length === 0"
                class="flex flex-1 flex-col items-center justify-center gap-2 px-4 py-12 text-center"
              >
                <AppIcon name="inbox" class="size-8 text-base-content/45" />
                <div class="text-sm">{{ t("archives.emptyMessages") }}</div>
                <button
                  v-if="viewMode === 'archive' && archives.length === 0"
                  type="button"
                  class="btn btn-md btn-ghost gap-1.5"
                  @click="triggerArchiveImport"
                >
                  <AppIcon name="import" class="size-4" />
                  <span>{{ t("archives.importJson") }}</span>
                </button>
              </div>

              <div v-else class="flex flex-col divide-y divide-base-content/10">
                <article
                  v-for="m in visibleMessages"
                  :key="m.id"
                  class="flex min-w-0 flex-col gap-2 px-4 py-3"
                >
                  <header class="flex min-w-0 items-center justify-between gap-2 text-xs">
                    <span class="min-w-0 truncate text-base-content/65">{{ speakerLabel(m) }}</span>
                    <time v-if="m.createdAt" class="shrink-0 text-base-content/45">{{ formatDate(m.createdAt) }}</time>
                  </header>

                  <CollapsibleRoot v-if="isCollapsibleArchiveMessage(m)" class="min-w-0">
                    <CollapsibleTrigger
                      class="group flex w-full items-center justify-between gap-2 rounded-field bg-base-300/50 px-3 py-2 text-left text-sm outline-none transition-colors hover:bg-base-300/80"
                    >
                      <span class="min-w-0 truncate">{{ collapsibleArchiveMessageTitle(m) }}</span>
                      <AppIcon name="chevron-down" class="size-4 shrink-0 transition-transform group-data-[state=open]:rotate-180" />
                    </CollapsibleTrigger>
                    <CollapsibleContent>
                      <div class="whitespace-pre-wrap break-words px-3 pb-3 pt-2 text-sm leading-7">
                        {{ messageText(m) }}
                      </div>
                    </CollapsibleContent>
                  </CollapsibleRoot>
                  <div
                    v-else-if="messageText(m)"
                    class="whitespace-pre-wrap break-words text-sm leading-7 text-base-content"
                  >{{ messageText(m) }}</div>

                  <div v-if="messageAttachments(m).length > 0" class="flex flex-wrap items-start gap-x-2 gap-y-1">
                    <button
                      v-for="(file, idx) in messageAttachments(m)"
                      :key="`${m.id}-attachment-${idx}`"
                      type="button"
                      class="btn btn-md btn-ghost max-w-full justify-start gap-1.5"
                      :title="file.path"
                      @click="openAttachment(file.path)"
                    >
                      <AppIcon name="paperclip" class="size-4 shrink-0" />
                      <span class="truncate">{{ file.fileName }}</span>
                    </button>
                  </div>

                  <div v-if="messageImages(m).length > 0" class="flex flex-wrap gap-2">
                    <template v-for="(img, idx) in messageImages(m)" :key="`${m.id}-img-${idx}`">
                      <img
                        v-if="resolvedArchiveImageSrc(m.id, img, idx)"
                        :src="resolvedArchiveImageSrc(m.id, img, idx)"
                        class="max-h-44 max-w-full rounded-box bg-base-300/40 object-contain"
                      />
                      <button
                        v-else-if="img.remoteMediaUrl"
                        type="button"
                        class="btn btn-md h-auto w-28 flex-col gap-1 whitespace-normal bg-base-300/50 py-2 font-normal"
                        :title="img.remoteMediaUrl"
                        :disabled="archiveRemoteImageStatus(m.id, idx) === 'downloading'"
                        @click.stop="downloadArchiveRemoteImage(m, img, idx)"
                      >
                        <AppIcon
                          :name="archiveRemoteImageStatus(m.id, idx) === 'failed' ? 'refresh-cw' : 'download'"
                          class="size-4"
                          aria-hidden="true"
                        />
                        <span class="text-caption leading-tight">{{ archiveRemoteImageDraftText(m.id, idx) }}</span>
                      </button>
                    </template>
                  </div>

                  <div v-if="messageAudios(m).length > 0" class="flex flex-col items-start gap-2">
                    <template v-for="(audio, idx) in messageAudios(m)" :key="`${m.id}-audio-${idx}`">
                      <button
                        v-if="audio.remoteMediaUrl"
                        type="button"
                        class="btn btn-md max-w-64 justify-start gap-2 bg-base-300/50 font-normal"
                        :title="audio.remoteMediaUrl"
                        :disabled="archiveRemoteAudioStatus(m.id, idx) === 'downloading'"
                        @click.stop="downloadArchiveRemoteAudio(m, audio, idx)"
                      >
                        <AppIcon
                          :name="archiveRemoteAudioStatus(m.id, idx) === 'failed' ? 'refresh-cw' : 'download'"
                          class="size-4 shrink-0"
                          aria-hidden="true"
                        />
                        <span class="min-w-0 truncate">{{ audio.name ? audio.name : t("chat.voice", { index: idx + 1 }) }}</span>
                        <span class="shrink-0 text-caption text-base-content/45">{{ archiveRemoteAudioDraftText(m.id, idx) }}</span>
                      </button>
                      <audio
                        v-else
                        :src="archiveAudioSrc(m.id, audio, idx)"
                        controls
                        preload="none"
                        class="max-w-full"
                      />
                    </template>
                  </div>
                </article>
              </div>
            </div>
        </OverlayScrollArea>
      </section>
    </div>

    <AlertDialogRoot :open="deleteConfirmOpen" @update:open="handleDeleteConfirmOpenChange">
      <AlertDialogPortal>
        <AlertDialogOverlay :data-theme="teleportTheme" class="fixed inset-0 z-50 bg-neutral/40 backdrop-blur-[1px]" />
        <AlertDialogContent
          :data-theme="teleportTheme"
          class="fixed left-1/2 top-1/2 z-[60] flex w-[min(92vw,24rem)] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-box border border-base-300 bg-base-100 p-4 text-base-content shadow-2xl outline-none"
        >
          <AlertDialogTitle class="text-sm font-semibold">{{ t("common.delete") }}</AlertDialogTitle>
          <AlertDialogDescription class="whitespace-pre-wrap text-sm text-base-content/80">
            {{ deleteConfirmMessage }}
          </AlertDialogDescription>
          <div class="flex justify-end gap-2">
            <AlertDialogCancel class="btn btn-md btn-ghost">{{ t("common.cancel") }}</AlertDialogCancel>
            <AlertDialogAction class="btn btn-md btn-error" @click="confirmDelete">{{ t("common.confirm") }}</AlertDialogAction>
          </div>
        </AlertDialogContent>
      </AlertDialogPortal>
    </AlertDialogRoot>

    <DialogRoot :open="archiveImportPreviewDialogOpen" @update:open="handleImportDialogOpenChange">
      <DialogPortal>
        <DialogOverlay :data-theme="teleportTheme" class="fixed inset-0 z-50 bg-neutral/40 backdrop-blur-[1px]" />
        <DialogContent
          :data-theme="teleportTheme"
          class="fixed left-1/2 top-1/2 z-[60] flex w-[min(92vw,28rem)] -translate-x-1/2 -translate-y-1/2 flex-col gap-3 rounded-box border border-base-300 bg-base-100 p-4 text-base-content shadow-2xl outline-none"
        >
          <DialogTitle class="text-sm font-semibold">{{ t("archives.importPreviewTitle") }}</DialogTitle>
          <DialogDescription class="sr-only">{{ t("archives.importPreviewTitle") }}</DialogDescription>
          <div v-if="archiveImportPreview" class="flex flex-col gap-1 text-sm">
            <div>{{ t("archives.importPreviewFile", { name: archiveImportPreview.fileName }) }}</div>
            <div>{{ t("archives.importPreviewTotal", { count: archiveImportPreview.total }) }}</div>
            <div>{{ t("archives.importPreviewAdd", { count: archiveImportPreview.imported }) }}</div>
            <div>{{ t("archives.importPreviewReplace", { count: archiveImportPreview.replaced }) }}</div>
            <div class="text-sm text-base-content/65">{{ t("archives.importPreviewHint") }}</div>
          </div>
          <div class="flex justify-end gap-2">
            <button
              type="button"
              class="btn btn-md btn-ghost"
              :disabled="archiveImportRunning"
              @click="closeArchiveImportPreviewDialog"
            >
              {{ t("common.cancel") }}
            </button>
            <button
              type="button"
              class="btn btn-md btn-primary"
              :disabled="archiveImportRunning"
              @click="confirmArchiveImport"
            >
              {{ archiveImportRunning ? t("common.loading") : t("archives.importConfirm") }}
            </button>
          </div>
        </DialogContent>
      </DialogPortal>
    </DialogRoot>
  </SettingsPageShell>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, watchEffect } from "vue";
import { useI18n } from "vue-i18n";
import {
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogOverlay,
  AlertDialogPortal,
  AlertDialogRoot,
  AlertDialogTitle,
  CollapsibleContent,
  CollapsibleRoot,
  CollapsibleTrigger,
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuPortal,
  DropdownMenuRoot,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  ListboxContent,
  ListboxItem,
  ListboxRoot,
} from "reka-ui";
import AppIcon from "../../../shared/components/AppIcon.vue";
import OverlayScrollArea from "../../../shared/components/OverlayScrollArea.vue";
import SettingsPageShell from "../../components/SettingsPageShell.vue";
import {
  downloadChatRemoteMedia,
  onTransportNotification,
  openTransportWorkspaceFile,
  readTransportChatImage,
  readTransportLocalBinaryFile,
  resolveLocalFileUrl,
} from "../../../../services/tauri-api";
import { extractMessageAttachmentFiles, extractMessageAudios, extractMessageImages } from "../../../../utils/chat-message";
import { stripToolcallMarkers } from "../../../../utils/chat-message-semantics";
import { resolveConversationDisplayTitle } from "../../../chat/utils/conversation-title";
import { useArchivesView } from "../../../chat/composables/use-archives-view";
import { useArchiveImport } from "../../../chat/composables/use-archive-import";
import { useTeleportTheme } from "../../../../themes/use-teleport-theme";
import { formatI18nError } from "../../../../utils/error";
import type {
  ChatMessage,
  ChatMessageAudioEntry,
  ChatMessageImageEntry,
  ConversationBlockSummary,
  DelegateConversationSummary,
  MessagePart,
  UnarchivedConversationSummary,
} from "../../../../types/app";

const props = defineProps<{
  userAlias: string;
  personaNameMap?: Record<string, string>;
  currentTheme: string;
  setStatusAction: (text: string, tone?: "default" | "error" | "success", sticky?: boolean) => void;
}>();

const { t, locale } = useI18n();
const tr = (key: string, params?: Record<string, unknown>) => t(key, params as never);
const teleportTheme = useTeleportTheme(() => props.currentTheme);

type ConversationDataViewMode = "current" | "delegate" | "archive" | "remoteIm";
type ConversationDataListItem = {
  key: string;
  title: string;
  subtitle: string;
};

const conversationDataTabs = computed<Array<{ key: ConversationDataViewMode; label: string }>>(() => [
  { key: "current", label: t("archives.currentUnarchived") },
  { key: "delegate", label: t("archives.delegateConversations") },
  { key: "archive", label: t("archives.archivedMessages") },
  { key: "remoteIm", label: t("archives.remoteImMessages") },
]);

const viewMode = ref<ConversationDataViewMode>("archive");

function onConversationDataTabChange(key: string) {
  viewMode.value = key as ConversationDataViewMode;
}

function setStatus(text: string) {
  props.setStatusAction(text);
}

function setStatusError(key: string, error: unknown) {
  props.setStatusAction(formatI18nError(tr, key, error), "error");
}

const {
  archives,
  archiveBlocks,
  archiveMessages,
  selectedArchiveId,
  selectedArchiveBlockId,
  archiveHasPrevBlock,
  archiveHasNextBlock,
  unarchivedConversations,
  unarchivedBlocks,
  unarchivedMessages,
  selectedUnarchivedConversationId,
  selectedUnarchivedBlockId,
  unarchivedHasPrevBlock,
  unarchivedHasNextBlock,
  delegateConversations,
  delegateBlocks,
  delegateMessages,
  selectedDelegateConversationId,
  selectedDelegateBlockId,
  delegateHasPrevBlock,
  delegateHasNextBlock,
  remoteImContactConversations,
  remoteImContactBlocks,
  remoteImContactMessages,
  selectedRemoteImContactId,
  selectedRemoteImContactBlockId,
  remoteImHasPrevBlock,
  remoteImHasNextBlock,
  selectUnarchivedConversation,
  selectUnarchivedConversationBlock,
  selectDelegateConversation,
  selectDelegateConversationBlock,
  selectRemoteImContactConversation,
  selectRemoteImContactConversationBlock,
  loadArchives,
  applyUnarchivedConversationOverviewItemUpdated,
  selectArchive,
  selectArchiveBlock,
  deleteUnarchivedConversation,
  deleteDelegateConversation,
  deleteRemoteImContactConversation,
  deleteArchive,
  unarchiveArchive,
  exportArchive,
  buildArchiveImportPreview,
  importArchivePayload,
} = useArchivesView({
  t: tr,
  setStatus,
  setStatusError,
});

const {
  archiveImportPreviewDialogOpen,
  archiveImportPreview,
  archiveImportRunning,
  closeArchiveImportPreviewDialog,
  prepareArchiveImport,
  confirmArchiveImport,
} = useArchiveImport({
  buildArchiveImportPreview,
  importArchivePayload,
  setStatusError,
});

const ARCHIVE_FOCUS_REQUEST_STORAGE_KEY = "easy_call.archives.focus_request.v1";
const ARCHIVE_FOCUS_REQUEST_TTL_MS = 30_000;
const archiveImageDataUrlCache = new Map<string, string>();
const archiveImagePendingCache = new Map<string, Promise<string>>();
const archiveResolvedImageMap = ref<Record<string, string>>({});
/** 远程草稿的运行态：缺省=未下载，downloading=请求中，failed=失败可重试 */
const archiveRemoteMediaState = ref<Record<string, "downloading" | "failed">>({});
/** 语音草稿下载成功后的替换条目，key 同 archiveAudioKey */
const archiveRemoteAudioOverrides = ref<Record<string, ChatMessageAudioEntry>>({});
const archiveResolvedAudioMap = ref<Record<string, string>>({});
const messageScrollAreaRef = ref<{ scrollerRef?: HTMLElement | null } | null>(null);
const archiveImportInputRef = ref<HTMLInputElement | null>(null);

const deleteConfirmOpen = ref(false);
const deleteConfirmMessage = ref("");
let pendingDeleteAction: (() => void) | null = null;

const activeMessageSource = computed(() =>
  viewMode.value === "current"
    ? unarchivedMessages.value
    : viewMode.value === "delegate"
      ? delegateMessages.value
      : viewMode.value === "remoteIm"
        ? remoteImContactMessages.value
        : archiveMessages.value,
);
const visibleMessages = computed(() =>
  activeMessageSource.value.filter(isArchiveDialogueMessage),
);
const selectedArchiveBlockSummary = computed(() =>
  archiveBlocks.value.find((item) => item.blockId === selectedArchiveBlockId.value) ?? null,
);
const selectedUnarchivedBlockSummary = computed(() =>
  unarchivedBlocks.value.find((item) => item.blockId === selectedUnarchivedBlockId.value) ?? null,
);
const selectedDelegateBlockSummary = computed(() =>
  delegateBlocks.value.find((item) => item.blockId === selectedDelegateBlockId.value) ?? null,
);
const selectedRemoteImBlockSummary = computed(() =>
  remoteImContactBlocks.value.find((item) => item.blockId === selectedRemoteImContactBlockId.value) ?? null,
);
const activeBlocks = computed(() =>
  viewMode.value === "current"
    ? unarchivedBlocks.value
    : viewMode.value === "delegate"
      ? delegateBlocks.value
      : viewMode.value === "remoteIm"
        ? remoteImContactBlocks.value
        : archiveBlocks.value,
);
const activeSelectedBlockId = computed(() =>
  viewMode.value === "current"
    ? selectedUnarchivedBlockId.value
    : viewMode.value === "delegate"
      ? selectedDelegateBlockId.value
      : viewMode.value === "remoteIm"
        ? selectedRemoteImContactBlockId.value
        : selectedArchiveBlockId.value,
);
const activeHasPrevBlock = computed(() =>
  viewMode.value === "current"
    ? !!unarchivedHasPrevBlock.value
    : viewMode.value === "delegate"
      ? !!delegateHasPrevBlock.value
      : viewMode.value === "remoteIm"
        ? !!remoteImHasPrevBlock.value
        : !!archiveHasPrevBlock.value,
);
const activeHasNextBlock = computed(() =>
  viewMode.value === "current"
    ? !!unarchivedHasNextBlock.value
    : viewMode.value === "delegate"
      ? !!delegateHasNextBlock.value
      : viewMode.value === "remoteIm"
        ? !!remoteImHasNextBlock.value
        : !!archiveHasNextBlock.value,
);
const activeSelectedBlockSummary = computed(() =>
  viewMode.value === "current"
    ? selectedUnarchivedBlockSummary.value
    : viewMode.value === "delegate"
      ? selectedDelegateBlockSummary.value
      : viewMode.value === "remoteIm"
        ? selectedRemoteImBlockSummary.value
        : selectedArchiveBlockSummary.value,
);
const selectedArchiveBlockSummaryLabel = computed(() => {
  const block = activeSelectedBlockSummary.value;
  if (!block) return "";
  return t("archives.blockSummary", {
    id: block.blockId + 1,
    count: block.messageCount,
  });
});
const selectedArchiveBlockRangeLabel = computed(() => {
  const block = activeSelectedBlockSummary.value;
  if (!block) return "";
  const startRaw = formatDate(block.firstCreatedAt || "");
  const endRaw = formatDate(block.lastCreatedAt || "");
  const start = startRaw === "-" ? "" : startRaw;
  const end = endRaw === "-" ? "" : endRaw;
  if (start && end && start !== end) {
    return `${start} - ${end}`;
  }
  return start || end || "";
});
const activeListItems = computed<ConversationDataListItem[]>(() => {
  if (viewMode.value === "current") {
    return unarchivedConversations.value.map((item) => ({
      key: String(item.conversationId || "").trim(),
      title: conversationDisplayTitle(item),
      subtitle: formatDate(item.lastMessageAt || item.updatedAt),
    }));
  }
  if (viewMode.value === "delegate") {
    return delegateConversations.value.map((item) => ({
      key: String(item.conversationId || "").trim(),
      title: conversationDisplayTitle(item),
      subtitle: formatDate(item.archivedAt || item.lastMessageAt || item.updatedAt),
    }));
  }
  if (viewMode.value === "remoteIm") {
    return remoteImContactConversations.value.map((item) => ({
      key: String(item.contactId || "").trim(),
      title: String(item.contactDisplayName || ""),
      subtitle: formatDate(item.lastMessageAt || item.updatedAt),
    }));
  }
  return archives.value.map((item) => ({
    key: String(item.archiveId || "").trim(),
    title: String(item.title || ""),
    subtitle: item.archivedAt ? formatDate(item.archivedAt) : "",
  }));
});
const activeSelectedId = computed(() => {
  if (viewMode.value === "current") return String(selectedUnarchivedConversationId.value || "");
  if (viewMode.value === "delegate") return String(selectedDelegateConversationId.value || "");
  if (viewMode.value === "remoteIm") return String(selectedRemoteImContactId.value || "");
  return String(selectedArchiveId.value || "");
});
const selectedCurrentConversationSummary = computed(() =>
  unarchivedConversations.value.find(
    (item) => String(item.conversationId || "").trim() === String(selectedUnarchivedConversationId.value || "").trim(),
  ) ?? null,
);
const canDeleteCurrent = computed(() => {
  if (viewMode.value === "archive") return !!selectedArchiveId.value;
  if (viewMode.value === "delegate") return !!selectedDelegateConversationId.value;
  if (viewMode.value === "remoteIm") return !!selectedRemoteImContactId.value;
  return !!selectedUnarchivedConversationId.value && !selectedCurrentConversationSummary.value?.isSystemNotificationConversation;
});

function onSelectActiveListItem(value: unknown) {
  const id = String(value || "").trim();
  if (!id) return;
  if (viewMode.value === "current") {
    void selectUnarchivedConversation(id);
    return;
  }
  if (viewMode.value === "delegate") {
    void selectDelegateConversation(id);
    return;
  }
  if (viewMode.value === "remoteIm") {
    void selectRemoteImContactConversation(id);
    return;
  }
  void selectArchive(id);
}

function scrollMessagesToBottom() {
  void nextTick(() => {
    const scroller = messageScrollAreaRef.value?.scrollerRef;
    if (!scroller) return;
    scroller.scrollTop = scroller.scrollHeight;
    requestAnimationFrame(() => {
      scroller.scrollTop = scroller.scrollHeight;
    });
  });
}

function focusAdjacentArchiveBlock(step: -1 | 1) {
  const currentIndex = activeBlocks.value.findIndex((item) => item.blockId === activeSelectedBlockId.value);
  if (currentIndex < 0) return;
  const next = activeBlocks.value[currentIndex + step];
  if (!next) return;
  if (viewMode.value === "current") {
    void selectUnarchivedConversationBlock(next.blockId);
    return;
  }
  if (viewMode.value === "delegate") {
    void selectDelegateConversationBlock(next.blockId);
    return;
  }
  if (viewMode.value === "remoteIm") {
    void selectRemoteImContactConversationBlock(next.blockId);
    return;
  }
  void selectArchiveBlock(next.blockId);
}

function readPendingArchiveFocusRequest(): { conversationId: string; viewMode: "current" | "delegate" } | null {
  if (typeof window === "undefined") return null;
  const raw = window.localStorage.getItem(ARCHIVE_FOCUS_REQUEST_STORAGE_KEY);
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const conversationId = String(parsed.conversationId || "").trim();
    const createdAt = Number(parsed.createdAt || 0);
    const requestViewMode = String(parsed.viewMode || "").trim();
    if (!conversationId) return null;
    if (!Number.isFinite(createdAt) || Date.now() - createdAt > ARCHIVE_FOCUS_REQUEST_TTL_MS) {
      window.localStorage.removeItem(ARCHIVE_FOCUS_REQUEST_STORAGE_KEY);
      return null;
    }
    if (requestViewMode !== "current" && requestViewMode !== "delegate") {
      window.localStorage.removeItem(ARCHIVE_FOCUS_REQUEST_STORAGE_KEY);
      return null;
    }
    return {
      conversationId,
      viewMode: requestViewMode,
    };
  } catch {
    window.localStorage.removeItem(ARCHIVE_FOCUS_REQUEST_STORAGE_KEY);
    return null;
  }
}

function applyPendingArchiveFocusRequest() {
  const pending = readPendingArchiveFocusRequest();
  if (!pending) return false;
  if (pending.viewMode === "delegate") {
    if (!delegateConversations.value.some((item) => String(item.conversationId || "").trim() === pending.conversationId)) {
      return false;
    }
    viewMode.value = pending.viewMode;
    if (typeof window !== "undefined") {
      window.localStorage.removeItem(ARCHIVE_FOCUS_REQUEST_STORAGE_KEY);
    }
    void selectDelegateConversation(pending.conversationId);
    return true;
  }
  if (!unarchivedConversations.value.some((item) => String(item.conversationId || "").trim() === pending.conversationId)) {
    return false;
  }
  viewMode.value = pending.viewMode;
  if (typeof window !== "undefined") {
    window.localStorage.removeItem(ARCHIVE_FOCUS_REQUEST_STORAGE_KEY);
  }
  void selectUnarchivedConversation(pending.conversationId);
  return true;
}

watch(
  () => [
    viewMode.value,
    selectedArchiveId.value,
    selectedUnarchivedConversationId.value,
    selectedDelegateConversationId.value,
    selectedRemoteImContactId.value,
    selectedArchiveBlockId.value,
    selectedUnarchivedBlockId.value,
    selectedRemoteImContactBlockId.value,
    visibleMessages.value.length,
    visibleMessages.value.length > 0 ? visibleMessages.value[visibleMessages.value.length - 1]?.id || "" : "",
  ],
  () => {
    scrollMessagesToBottom();
  },
  { flush: "post" },
);

watch(
  () => [unarchivedConversations.value, delegateConversations.value],
  () => {
    applyPendingArchiveFocusRequest();
  },
  { immediate: true },
);

function handleStorageChange(event: StorageEvent) {
  if (event.key !== ARCHIVE_FOCUS_REQUEST_STORAGE_KEY) return;
  applyPendingArchiveFocusRequest();
}

function handleWindowFocus() {
  applyPendingArchiveFocusRequest();
}

function handleVisibilityChange() {
  if (typeof document !== "undefined" && document.visibilityState !== "visible") return;
  applyPendingArchiveFocusRequest();
}

let unlistenConversationOverviewUpdated: (() => void) | null = null;
let unlistenConversationOverviewItemUpdated: (() => void) | null = null;

onMounted(() => {
  void loadArchives();
  applyPendingArchiveFocusRequest();
  scrollMessagesToBottom();
  unlistenConversationOverviewUpdated = onTransportNotification("conversation.overviewUpdated", () => {
    void loadArchives();
  });
  unlistenConversationOverviewItemUpdated = onTransportNotification<Record<string, any> | null | undefined>(
    "conversation.overviewItemUpdated",
    (payload) => {
      applyUnarchivedConversationOverviewItemUpdated(payload);
    },
  );
  if (typeof window !== "undefined") {
    window.addEventListener("storage", handleStorageChange);
    window.addEventListener("focus", handleWindowFocus);
  }
  if (typeof document !== "undefined") {
    document.addEventListener("visibilitychange", handleVisibilityChange);
  }
});

onBeforeUnmount(() => {
  unlistenConversationOverviewUpdated?.();
  unlistenConversationOverviewUpdated = null;
  unlistenConversationOverviewItemUpdated?.();
  unlistenConversationOverviewItemUpdated = null;
  if (typeof window !== "undefined") {
    window.removeEventListener("storage", handleStorageChange);
    window.removeEventListener("focus", handleWindowFocus);
  }
  if (typeof document !== "undefined") {
    document.removeEventListener("visibilitychange", handleVisibilityChange);
  }
});

function triggerArchiveImport() {
  if (archiveImportInputRef.value) {
    archiveImportInputRef.value.value = "";
    archiveImportInputRef.value.click();
  }
}

function handleArchiveMenuImport() {
  triggerArchiveImport();
}

function moveArchiveToActive(archiveId: string) {
  if (!archiveId) return;
  void unarchiveArchive(archiveId);
}

function requestArchiveItemDelete(archiveId: string) {
  if (!archiveId) return;
  requestDeleteConfirm(t("archives.deleteConfirm"), () => {
    void deleteArchive(archiveId);
  });
}

function handleArchiveMenuUnarchive() {
  if (selectedArchiveId.value) void unarchiveArchive(selectedArchiveId.value);
}

function handleArchiveMenuExportMarkdown() {
  if (selectedArchiveId.value) void exportArchive({ format: "markdown" });
}

function handleArchiveMenuExportJson() {
  if (selectedArchiveId.value) void exportArchive({ format: "json" });
}

function onArchiveImportChange(event: Event) {
  const input = event.target as HTMLInputElement | null;
  const file = input?.files?.[0];
  if (!file) return;
  void prepareArchiveImport(file);
}

function handleImportDialogOpenChange(open: boolean) {
  if (open) return;
  closeArchiveImportPreviewDialog();
}

function requestDeleteConfirm(message: string, action: () => void) {
  deleteConfirmMessage.value = message;
  pendingDeleteAction = action;
  deleteConfirmOpen.value = true;
}

function handleDeleteConfirmOpenChange(open: boolean) {
  deleteConfirmOpen.value = open;
  if (!open) pendingDeleteAction = null;
}

function confirmDelete() {
  const action = pendingDeleteAction;
  pendingDeleteAction = null;
  deleteConfirmOpen.value = false;
  action?.();
}

function requestCurrentDelete() {
  if (viewMode.value === "archive") {
    const archiveId = selectedArchiveId.value;
    if (!archiveId) return;
    requestDeleteConfirm(t("archives.deleteConfirm"), () => {
      void deleteArchive(archiveId);
    });
    return;
  }
  if (viewMode.value === "delegate") {
    const conversationId = selectedDelegateConversationId.value;
    if (!conversationId) return;
    requestDeleteConfirm(t("archives.deleteDelegateConfirm"), () => {
      void deleteDelegateConversation(conversationId);
    });
    return;
  }
  if (viewMode.value === "remoteIm") {
    const contactId = selectedRemoteImContactId.value;
    if (!contactId) return;
    requestDeleteConfirm(t("archives.deleteUnarchivedConfirm"), () => {
      void deleteRemoteImContactConversation(contactId);
    });
    return;
  }
  const conversationId = selectedUnarchivedConversationId.value;
  if (!conversationId) return;
  requestDeleteConfirm(t("archives.deleteUnarchivedConfirm"), () => {
    void deleteUnarchivedConversation(conversationId);
  });
}

function messageText(msg: ChatMessage): string {
  const partText = msg.parts
    .filter((p): p is Extract<MessagePart, { type: "text" }> => p.type === "text")
    .map((p) => p.text)
    .join("\n");
  const extraBlocks = Array.isArray(msg.extraTextBlocks) ? msg.extraTextBlocks.join("\n") : "";
  return stripToolcallMarkers(
    [partText, extraBlocks]
      .map((item) => String(item || "").trim())
      .filter((item) => item.length > 0)
      .join("\n"),
  );
}

function isContextOrganizationMessage(msg: ChatMessage): boolean {
  if (msg.role !== "user") return false;
  return messageText(msg).trimStart().startsWith("[上下文整理]");
}

function isDelegateTaskMessage(msg: ChatMessage): boolean {
  return messageText(msg).trimStart().toLowerCase().startsWith("<delegate task>");
}

function isCollapsibleArchiveMessage(msg: ChatMessage): boolean {
  return isContextOrganizationMessage(msg) || isDelegateTaskMessage(msg);
}

function collapsibleArchiveMessageTitle(msg: ChatMessage): string {
  if (isDelegateTaskMessage(msg)) return "<delegate task>";
  const firstLine = messageText(msg)
    .split(/\r?\n/)
    .map((line) => line.trim())
    .find((line) => !!line);
  return firstLine || "[上下文整理]";
}

function isArchiveDialogueMessage(msg: ChatMessage): boolean {
  if (msg.role !== "user" && msg.role !== "assistant") return false;
  return !!messageText(msg)
    || messageAttachments(msg).length > 0
    || messageImages(msg).length > 0;
}

function remoteImOriginOfMessage(msg: ChatMessage): {
  senderName?: string;
  remoteContactName?: string;
} | null {
  const origin = (msg as ChatMessage & {
    remoteImOrigin?: {
      senderName?: string;
      remoteContactName?: string;
    };
  }).remoteImOrigin;
  return origin && typeof origin === "object" ? origin : null;
}

function speakerLabel(msg: ChatMessage): string {
  const remoteImOrigin = remoteImOriginOfMessage(msg);
  if (remoteImOrigin) {
    const senderName = String(remoteImOrigin.senderName || "").trim();
    const remoteContactName = String(remoteImOrigin.remoteContactName || "").trim();
    return senderName || remoteContactName || "IM";
  }
  const speakerId = String(msg.speakerAgentId || "").trim();
  if (speakerId) {
    return props.personaNameMap?.[speakerId] || speakerId;
  }
  if (msg.role === "user") {
    return String(props.userAlias || "").trim() || t("archives.roleUser");
  }
  return String(msg.role || "").trim() || "-";
}

function messageAttachments(msg: ChatMessage): Array<{ fileName: string; path: string; mime?: string }> {
  return extractMessageAttachmentFiles(msg);
}

function openAttachment(path: string) {
  if (!path.trim()) return;
  void openTransportWorkspaceFile(path).catch((error) => {
    console.warn("[归档附件] 打开失败", { path, error });
  });
}

function formatDate(value?: string): string {
  if (!value) return "-";
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return value;
  return d.toLocaleString(locale.value);
}

function conversationDisplayTitle(
  item: UnarchivedConversationSummary | DelegateConversationSummary,
): string {
  return resolveConversationDisplayTitle(item, {
    locale: locale.value,
    untitledLabel: t("chat.untitledConversation"),
    systemNotificationLabel: t("chat.systemPersona"),
  });
}

function messageImages(msg: ChatMessage): ChatMessageImageEntry[] {
  return extractMessageImages(msg);
}

function messageAudios(msg: ChatMessage): ChatMessageAudioEntry[] {
  return extractMessageAudios(msg).map(
    (audio, index) => archiveRemoteAudioOverrides.value[archiveAudioKey(msg.id, index)] ?? audio,
  );
}

function archiveAudioKey(messageId: string, index: number): string {
  return `${String(messageId || "").trim()}::audio::${index}`;
}

function archiveAudioSrc(
  messageId: string,
  audio: ChatMessageAudioEntry,
  index: number,
): string {
  const bytesBase64 = String(audio.bytesBase64 || "").trim();
  // 以 @ 开头的是引用而非内联数据（`@remote:` 未物化 / `@media:` `@download:` 旧引用），拼出来是坏 URI
  if (bytesBase64 && !bytesBase64.startsWith("@")) return `data:${audio.mime};base64,${bytesBase64}`;
  return String(archiveResolvedAudioMap.value[archiveAudioKey(messageId, index)] || "").trim();
}

async function readArchiveAudioSource(audio: { mime: string; mediaRef?: string }): Promise<string> {
  const mediaRef = String(audio.mediaRef || "").trim();
  if (!mediaRef || mediaRef.startsWith("@")) return "";
  try {
    const result = await readTransportLocalBinaryFile<{ mime?: string; bytesBase64?: string }>({ path: mediaRef });
    const bytesBase64 = String(result?.bytesBase64 || "").trim();
    const mime = String(result?.mime || audio.mime || "audio/mpeg").trim();
    if (bytesBase64) return `data:${mime};base64,${bytesBase64}`;
  } catch (error) {
    const fallback = resolveLocalFileUrl(mediaRef);
    if (fallback) return fallback;
    console.warn("[归档音频] 读取失败", { path: mediaRef, error });
    return "";
  }
  return resolveLocalFileUrl(mediaRef);
}

function archiveImageKey(messageId: string, index: number): string {
  return `${String(messageId || "").trim()}::${index}`;
}

async function readArchiveImageDataUrl(
  image: { mime: string; bytesBase64?: string; mediaRef?: string },
): Promise<string> {
  const mime = String(image.mime || "").trim() || "image/webp";
  const bytesBase64 = String(image.bytesBase64 || "").trim();
  if (bytesBase64 && !bytesBase64.startsWith("@")) return `data:${mime};base64,${bytesBase64}`;
  const mediaRef = String(image.mediaRef || "").trim();
  if (!mediaRef) return "";
  const cacheKey = `${mime}::${mediaRef}`;
  const cached = archiveImageDataUrlCache.get(cacheKey);
  if (cached) return cached;
  const pending = archiveImagePendingCache.get(cacheKey);
  if (pending) return pending;
  const legacyMarker = mediaRef.startsWith("@media:") || mediaRef.startsWith("@download:");
  const task = readTransportChatImage({
    ...(legacyMarker ? { mediaRef } : { path: mediaRef }),
    mime,
  })
    .then((result) => {
      const dataUrl = String(result?.dataUrl || "").trim();
      if (dataUrl) archiveImageDataUrlCache.set(cacheKey, dataUrl);
      archiveImagePendingCache.delete(cacheKey);
      return dataUrl;
    })
    .catch((error) => {
      archiveImagePendingCache.delete(cacheKey);
      throw error;
    });
  archiveImagePendingCache.set(cacheKey, task);
  return task;
}

watchEffect(() => {
  for (const message of visibleMessages.value) {
    const images = messageImages(message);
    images.forEach((image, index) => {
      // 未下载的远程媒体只渲染草稿，等用户点击，任何自动路径都不下载
      if (image.remoteMediaUrl) return;
      const key = archiveImageKey(message.id, index);
      if (archiveResolvedImageMap.value[key]) return;
      void readArchiveImageDataUrl(image)
        .then((dataUrl) => {
          if (!dataUrl) return;
          archiveResolvedImageMap.value = {
            ...archiveResolvedImageMap.value,
            [key]: dataUrl,
          };
        })
        .catch((error) => {
          console.warn("[归档图片] 懒加载失败", {
            messageId: message.id,
            mediaRef: image.mediaRef,
            error,
          });
        });
    });
    messageAudios(message).forEach((audio, index) => {
      if (audio.bytesBase64 || !audio.mediaRef) return;
      const key = archiveAudioKey(message.id, index);
      if (archiveResolvedAudioMap.value[key]) return;
      void readArchiveAudioSource(audio).then((src) => {
        if (!src) return;
        archiveResolvedAudioMap.value = {
          ...archiveResolvedAudioMap.value,
          [key]: src,
        };
      });
    });
  }
});

/** 当前视图对应的会话 id：远程图片下载命令需要它来定位消息 */
function archiveActiveConversationId(): string {
  if (viewMode.value === "remoteIm") {
    const contactId = String(selectedRemoteImContactId.value || "").trim();
    const target = (remoteImContactConversations.value || []).find(
      (item) => String(item.contactId || "").trim() === contactId,
    );
    return String(target?.conversationId || "").trim();
  }
  if (viewMode.value === "delegate") return String(selectedDelegateConversationId.value || "").trim();
  if (viewMode.value === "archive") return String(selectedArchiveId.value || "").trim();
  return String(selectedUnarchivedConversationId.value || "").trim();
}

function archiveRemoteImageStatus(messageId: string, index: number): "idle" | "downloading" | "failed" {
  return archiveRemoteMediaState.value[archiveImageKey(messageId, index)] || "idle";
}

function archiveRemoteImageDraftText(messageId: string, index: number): string {
  const status = archiveRemoteImageStatus(messageId, index);
  if (status === "downloading") return t("chat.messageItem.remoteMediaDownloading");
  if (status === "failed") return t("chat.messageItem.remoteMediaDownloadFailed");
  return t("chat.messageItem.remoteMediaNotDownloaded");
}

function archiveRemoteAudioStatus(messageId: string, index: number): "idle" | "downloading" | "failed" {
  return archiveRemoteMediaState.value[archiveAudioKey(messageId, index)] || "idle";
}

function archiveRemoteAudioDraftText(messageId: string, index: number): string {
  const status = archiveRemoteAudioStatus(messageId, index);
  if (status === "downloading") return t("chat.messageItem.remoteMediaDownloading");
  if (status === "failed") return t("chat.messageItem.remoteMediaDownloadFailed");
  return t("chat.messageItem.remoteMediaNotDownloaded");
}

/** 语音草稿点击：与图片同一条命令，成功后换成可播放的条目 */
async function downloadArchiveRemoteAudio(
  message: ChatMessage,
  audio: ChatMessageAudioEntry,
  index: number,
) {
  const key = archiveAudioKey(message.id, index);
  if (archiveRemoteMediaState.value[key] === "downloading") return;
  const conversationId = archiveActiveConversationId();
  const partIndex = audio.partIndex;
  if (!conversationId || partIndex === undefined) {
    console.warn("[归档语音] 远程语音缺少定位信息，无法下载", {
      conversationId,
      messageId: message.id,
      partIndex,
    });
    archiveRemoteMediaState.value = { ...archiveRemoteMediaState.value, [key]: "failed" };
    return;
  }
  archiveRemoteMediaState.value = { ...archiveRemoteMediaState.value, [key]: "downloading" };
  try {
    const result = await downloadChatRemoteMedia({
      conversationId,
      messageId: message.id,
      partIndex,
    });
    const part = (result?.part || {}) as {
      mime?: string;
      bytesBase64?: string;
      bytes_base64?: string;
      path?: string;
    };
    const mime = String(part.mime || audio.mime || "audio/webm").trim() || "audio/webm";
    const bytes = String(part.bytesBase64 || part.bytes_base64 || "").trim();
    const path = String(part.path || "").trim();
    const nextEntry: ChatMessageAudioEntry = bytes && !bytes.startsWith("@")
      ? { mime, bytesBase64: bytes, mediaRef: undefined, name: audio.name }
      : { mime, mediaRef: path, bytesBase64: undefined, name: audio.name };
    if (!nextEntry.bytesBase64 && !nextEntry.mediaRef) {
      throw new Error("下载完成但没有可播放的语音数据");
    }
    archiveRemoteAudioOverrides.value = { ...archiveRemoteAudioOverrides.value, [key]: nextEntry };
    const nextState = { ...archiveRemoteMediaState.value };
    delete nextState[key];
    archiveRemoteMediaState.value = nextState;
  } catch (error) {
    console.warn("[归档语音] 远程语音下载失败", { conversationId, messageId: message.id, partIndex, error });
    archiveRemoteMediaState.value = { ...archiveRemoteMediaState.value, [key]: "failed" };
  }
}

/** 只有用户点击草稿才会走到这里；失败留在草稿上，不会变成裂图 */
async function downloadArchiveRemoteImage(
  message: ChatMessage,
  image: ChatMessageImageEntry,
  index: number,
) {
  const key = archiveImageKey(message.id, index);
  if (archiveRemoteMediaState.value[key] === "downloading") return;
  const conversationId = archiveActiveConversationId();
  const partIndex = image.partIndex;
  if (!conversationId || partIndex === undefined) {
    console.warn("[归档图片] 远程图片缺少定位信息，无法下载", {
      conversationId,
      messageId: message.id,
      partIndex,
    });
    archiveRemoteMediaState.value = { ...archiveRemoteMediaState.value, [key]: "failed" };
    return;
  }
  archiveRemoteMediaState.value = { ...archiveRemoteMediaState.value, [key]: "downloading" };
  try {
    const result = await downloadChatRemoteMedia({
      conversationId,
      messageId: message.id,
      partIndex,
    });
    const part = (result?.part || {}) as { mime?: string; bytesBase64?: string; bytes_base64?: string; path?: string };
    const mime = String(part.mime || image.mime || "image/webp").trim() || "image/webp";
    const bytes = String(part.bytesBase64 || part.bytes_base64 || "").trim();
    let src = "";
    if (bytes && !bytes.startsWith("@")) {
      src = `data:${mime};base64,${bytes}`;
    } else if (String(part.path || "").trim()) {
      src = await readArchiveImageDataUrl({ mime, mediaRef: String(part.path || "").trim() });
    }
    if (!src) throw new Error("下载完成但没有可显示的图片数据");
    archiveResolvedImageMap.value = { ...archiveResolvedImageMap.value, [key]: src };
    const nextState = { ...archiveRemoteMediaState.value };
    delete nextState[key];
    archiveRemoteMediaState.value = nextState;
  } catch (error) {
    console.warn("[归档图片] 远程图片下载失败", { conversationId, messageId: message.id, partIndex, error });
    archiveRemoteMediaState.value = { ...archiveRemoteMediaState.value, [key]: "failed" };
  }
}

function resolvedArchiveImageSrc(
  messageId: string,
  image: { mime: string; bytesBase64?: string; mediaRef?: string },
  index: number,
): string {
  const direct = String(image.bytesBase64 || "").trim();
  if (direct) return `data:${image.mime};base64,${direct}`;
  return String(archiveResolvedImageMap.value[archiveImageKey(messageId, index)] || "").trim();
}
</script>
