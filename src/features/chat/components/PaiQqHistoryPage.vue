<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="flex shrink-0 flex-wrap items-center justify-center gap-1 py-1 text-xs text-base-content/75">
      <button type="button" class="btn btn-ghost btn-md btn-square" :title="t('common.previousPage')" :aria-label="t('common.previousPage')"
        :disabled="loading || !page?.hasPrevBlock || !previous" @click="load({ blockId: previous?.blockId })">
        <AppIcon name="chevron-left" class="size-4" />
      </button>
      <span v-if="page && index >= 0" class="tabular-nums">{{ t('common.pageOf', { page: index + 1, total: page.blocks.length }) }}</span>
      <button type="button" class="btn btn-ghost btn-md btn-square" :title="t('common.nextPage')" :aria-label="t('common.nextPage')"
        :disabled="loading || !page?.hasNextBlock || !next" @click="load({ blockId: next?.blockId })">
        <AppIcon name="chevron-right" class="size-4" />
      </button>
      <button type="button" class="btn btn-ghost btn-md btn-square" :title="t('common.refresh')" :aria-label="t('common.refresh')"
        :disabled="loading" @click="load(failed ? lastRequest : {})">
        <AppIcon name="refresh-cw" class="size-4" />
      </button>
    </div>
    <div v-if="loading" role="status" class="flex items-center justify-center gap-2 py-3 text-sm">
      <span class="loading loading-spinner loading-xs" />{{ t('common.loading') }}
    </div>
    <p v-else-if="failed" role="alert" class="px-3 py-2 text-center text-sm text-error">{{ t(lastRequest.anchorMessageId ? 'chat.qqTrack.locateError' : 'chat.qqTrack.error') }}</p>
    <p v-else-if="missing" role="status" class="px-3 py-2 text-center text-sm">{{ t('chat.qqTrack.missing') }}</p>
    <p v-else-if="!rows.length" role="status" class="px-3 py-2 text-center text-sm text-base-content/70">{{ t('chat.qqTrack.empty') }}</p>
    <OverlayScrollArea ref="scrollArea" class="min-h-0 flex-1" scroller-class="h-full px-3">
      <article v-for="row in rows" :key="row.id" :data-message-id="row.id"
        :aria-current="row.id === lastRequest.anchorMessageId ? 'true' : undefined"
        class="flex flex-col gap-1 rounded-field px-3 py-2 text-sm wrap-anywhere aria-current:bg-primary/10 aria-current:ring-1 aria-current:ring-primary/60 aria-current:ring-inset">
        <header class="flex flex-wrap items-baseline gap-x-2">
          <bdi class="font-medium">{{ row.source }}</bdi>
          <time class="text-xs text-base-content/65">{{ row.time }}</time>
        </header>
        <p class="whitespace-pre-wrap">{{ row.text || t('chat.emptyMessage') }}</p>
      </article>
    </OverlayScrollArea>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, watch } from "vue";
import { useI18n } from "vue-i18n";
import { invokeTauri } from "../../../services/tauri-api";
import type { ArchiveBlockPage } from "../../../types/app";
import { assistantTextFromStreamBlocks } from "../../../utils/chat-message-semantics";
import { formatIsoToLocalDateTime } from "../../../utils/time";
import AppIcon from "../../shared/components/AppIcon.vue";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import { qqSourceLabel } from "../composables/use-qq-message-tracks";

const props = defineProps<{ contactId: string; anchor: string }>();
const { t } = useI18n();
const scrollArea = ref<InstanceType<typeof OverlayScrollArea> | null>(null);
const page = shallowRef<ArchiveBlockPage>();
const index = computed(() => page.value?.blocks.findIndex(b => b.blockId === page.value?.selectedBlockId) ?? -1);
const previous = computed(() => page.value?.blocks[index.value - 1]);
const next = computed(() => index.value < 0 ? undefined : page.value?.blocks[index.value + 1]);
const rows = computed(() => (page.value?.messages || []).map(message => {
  const meta = message.providerMeta;
  const origin = meta?.origin as Record<string, unknown> | undefined;
  const bot = message.role === "assistant";
  const sender = bot ? t("chat.qqTrack.bot") : String(origin?.sender_name || meta?.senderName || t("chat.qqTrack.member"));
  const parts = message.parts.map(part => part.type === "text" ? part.text : `[${part.name || t("chat.qqTrack.media")}]`);
  return {
    id: message.id,
    source: qqSourceLabel(meta, sender),
    time: formatIsoToLocalDateTime(message.createdAt, ""),
    text: parts.join("\n") || (bot ? assistantTextFromStreamBlocks(message.contentBlocks) : ""),
  };
}));
const loading = ref(false);
const failed = ref(false);
type Request = { blockId?: number; anchorMessageId?: string };
const lastRequest = shallowRef<Request>({});
const missing = computed(() => lastRequest.value.anchorMessageId && !rows.value.some(row => row.id === lastRequest.value.anchorMessageId));

async function load(request: Request) {
  lastRequest.value = request;
  loading.value = true;
  failed.value = false;
  try {
    const result = await invokeTauri<ArchiveBlockPage>("remoteIm.conversation.blockPage", {
      input: { contactId: props.contactId, track: "history", ...request },
    });
    if (lastRequest.value !== request) return;
    page.value = result;
  } catch {
    if (lastRequest.value === request) failed.value = true;
    return;
  } finally {
    if (lastRequest.value === request) loading.value = false;
  }
  await nextTick();
  const el = scrollArea.value?.scrollerRef;
  if (!el || lastRequest.value !== request) return;
  const target = el.querySelector<HTMLElement>('[aria-current="true"]');
  if (target) target.scrollIntoView({ block: "center" });
  else el.scrollTop = request.blockId === undefined ? el.scrollHeight : 0;
}
watch(() => props.anchor, id => void load(id ? { anchorMessageId: id } : {}), { immediate: true });
</script>
