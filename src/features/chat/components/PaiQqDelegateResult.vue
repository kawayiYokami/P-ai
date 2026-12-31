<template>
  <article :data-message-id="block.id" class="flex min-w-0 flex-col gap-1 px-4 py-2 text-sm wrap-anywhere">
    <header class="flex flex-wrap items-baseline gap-x-2 gap-y-1">
      <span class="font-medium">{{ t('chat.qqTrack.result') }}</span>
      <bdi class="text-base-content/75">{{ source }}</bdi>
      <span class="text-xs font-medium" :class="delivery === 'failed' ? 'text-error' : delivery === 'sent' ? 'text-success' : 'text-base-content'">
        {{ t(`chat.qqTrack.${delivery}`) }}
      </span>
      <time class="text-xs text-base-content/65">{{ formatIsoToLocalDateTime(block.createdAt, '') }}</time>
    </header>
    <blockquote v-if="question" class="border-s-2 border-base-content/30 ps-3 whitespace-pre-wrap text-base-content/80" :class="{ 'line-clamp-3': !expanded && long }">{{ question }}</blockquote>
    <p v-if="answer" class="whitespace-pre-wrap" :class="{ 'line-clamp-4': !expanded && long }">{{ answer }}</p>
    <p v-if="reason" class="whitespace-pre-wrap text-base-content/80" :class="{ 'line-clamp-3': !expanded && long }">{{ reason }}</p>
    <div v-if="long || (canLocate && originalId)" class="flex flex-wrap items-center gap-1">
      <button v-if="long" type="button" class="btn btn-ghost btn-md" :aria-expanded="expanded" @click="expanded = !expanded">
        {{ t(expanded ? 'common.collapse' : 'common.expand') }}
      </button>
      <button v-if="canLocate && originalId" type="button" class="btn btn-ghost btn-md gap-1.5" @click="emit('locate', originalId)">
        <AppIcon name="history" class="size-4" />{{ t('chat.qqTrack.original') }}
      </button>
    </div>
  </article>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ChatMessageBlock } from "../../../types/app";
import { formatIsoToLocalDateTime } from "../../../utils/time";
import AppIcon from "../../shared/components/AppIcon.vue";
import { qqSourceLabel } from "../composables/use-qq-message-tracks";

const props = defineProps<{ block: ChatMessageBlock; canLocate: boolean }>();
const emit = defineEmits<{ locate: [messageId: string] }>();
const { t } = useI18n();
const expanded = ref(false);
const meta = computed(() => props.block.providerMeta);
const originalId = computed(() => String(meta.value?.historyMessageId || "").trim());
const source = computed(() => qqSourceLabel(meta.value, String(meta.value?.senderName || t("chat.qqTrack.member"))));
const delivery = computed(() => {
  const state = meta.value?.delivery;
  return state === "sent" || state === "failed" ? state : "unknown";
});
const question = computed(() => String(meta.value?.question || ""));
const answer = computed(() => String(meta.value?.answer || ""));
const reason = computed(() => String(meta.value?.reason || ""));
const long = computed(() => [question.value, answer.value, reason.value].some(text => text.length > 140 || text.split("\n").length > 3));
</script>
