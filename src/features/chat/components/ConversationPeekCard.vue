<template>
  <div
    class="rounded-box border border-base-300 bg-base-100 px-3 py-2 text-base-content shadow-lg"
  >
    <template v-if="lines.length > 0">
      <div
        v-for="(line, index) in lines"
        :key="index"
        class="line-clamp-3 whitespace-pre-wrap break-words text-sm leading-relaxed text-base-content/75"
        :class="index > 0 ? 'mt-1.5' : ''"
      >
        <strong v-if="line.speaker" class="font-medium text-base-content/55">{{ line.speaker }}：</strong><InlineMarkdownText :text="line.text" />
      </div>
    </template>
    <div v-else class="text-sm leading-relaxed text-base-content/55">
      {{ emptyText || t("chat.conversationNoPreview") }}
    </div>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import InlineMarkdownText from "../markdown/InlineMarkdownText.vue";

export type ConversationPeekLine = {
  speaker?: string;
  text: string;
};

defineProps<{
  lines: ConversationPeekLine[];
  emptyText?: string;
}>();

const { t } = useI18n();
</script>
