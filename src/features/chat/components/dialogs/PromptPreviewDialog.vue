<template>
  <div class="modal-box w-[90vw] max-w-none h-[90vh] flex min-h-0 flex-col overflow-hidden p-4">
    <h3 class="font-semibold text-sm mb-2 shrink-0">{{ title }}</h3>
    <div v-if="mode !== 'system'" class="mb-2 flex shrink-0 gap-2">
      <button class="btn btn-md" :class="mode === 'chat' ? 'btn-primary' : 'bg-base-200 border-base-300'" @click="emit('selectMode', 'chat')">
        {{ chatText }}
      </button>
      <button class="btn btn-md" :class="mode === 'compaction' ? 'btn-primary' : 'bg-base-200 border-base-300'" @click="emit('selectMode', 'compaction')">
        {{ compactionText }}
      </button>
      <button class="btn btn-md" :class="mode === 'archive' ? 'btn-primary' : 'bg-base-200 border-base-300'" @click="emit('selectMode', 'archive')">
        {{ archiveText }}
      </button>
    </div>
    <div class="mb-2 flex shrink-0 items-center gap-2">
      <div class="join shrink-0" role="radiogroup">
        <button
          type="button"
          role="radio"
          class="join-item btn btn-md"
          :class="conversationScope === 'local' ? 'btn-primary' : 'bg-base-200 border-base-300'"
          :aria-checked="conversationScope === 'local'"
          @click="emit('selectScope', 'local')"
        >
          {{ localScopeText }}
        </button>
        <button
          type="button"
          role="radio"
          class="join-item btn btn-md"
          :class="conversationScope === 'remote' ? 'btn-primary' : 'bg-base-200 border-base-300'"
          :aria-checked="conversationScope === 'remote'"
          @click="emit('selectScope', 'remote')"
        >
          {{ remoteScopeText }}
        </button>
        <button
          type="button"
          role="radio"
          class="join-item btn btn-md"
          :class="conversationScope === 'delegate' ? 'btn-primary' : 'bg-base-200 border-base-300'"
          :aria-checked="conversationScope === 'delegate'"
          @click="emit('selectScope', 'delegate')"
        >
          {{ delegateScopeText }}
        </button>
      </div>
      <div class="text-xs opacity-70 whitespace-nowrap">{{ conversationText }}</div>
      <PaiSelect
        class="w-full"
        size="sm"
        :model-value="selectedConversationId"
        :options="conversationSelectOptions"
        @update:model-value="onConversationChange"
      />
    </div>
    <div v-if="loading" class="text-sm opacity-70">{{ loadingText }}</div>
    <div v-else-if="!mode" class="flex flex-1 items-center justify-center text-sm opacity-70 whitespace-pre-line">
      {{ emptyHint }}
    </div>
    <div v-else class="flex flex-1 min-h-0 flex-col gap-2">
      <div v-if="mode !== 'system'" class="text-xs opacity-70">
        {{ latestInputLengthText }}: {{ latestUserText.length }} |
        {{ imagesText }}: {{ latestImages }} |
        {{ audiosText }}: {{ latestAudios }}
      </div>
      <textarea
        class="textarea textarea-bordered textarea-sm w-full flex-1 min-h-0 resize-none font-mono text-sm leading-6"
        readonly
        :value="text"
      ></textarea>
    </div>
    <div class="modal-action shrink-0">
      <button class="btn btn-md" @click="emit('close')">{{ closeText }}</button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from "vue";
import PaiSelect, { type PaiSelectOption } from "../../../shared/components/PaiSelect.vue";
import type { PromptPreviewConversationScope, RequestPreviewMode } from "../../composables/use-prompt-preview";

const props = defineProps<{
  mode: RequestPreviewMode | "system" | null;
  conversationScope: PromptPreviewConversationScope;
  loading: boolean;
  title: string;
  loadingText: string;
  emptyHint: string;
  chatText: string;
  compactionText: string;
  archiveText: string;
  localScopeText: string;
  remoteScopeText: string;
  delegateScopeText: string;
  latestInputLengthText: string;
  imagesText: string;
  audiosText: string;
  closeText: string;
  conversationText: string;
  selectedConversationId: string;
  conversationOptions: Array<{ conversationId: string; title: string }>;
  latestUserText: string;
  latestImages: number;
  latestAudios: number;
  text: string;
}>();

const emit = defineEmits<{
  close: [];
  selectMode: [mode: RequestPreviewMode];
  selectScope: [scope: PromptPreviewConversationScope];
  selectConversation: [conversationId: string];
}>();

function onConversationChange(value: string | number) {
  emit("selectConversation", String(value ?? ""));
}

const conversationSelectOptions = computed<PaiSelectOption[]>(() =>
  props.conversationOptions.map((item) => ({
    value: item.conversationId,
    label: item.title || item.conversationId,
  })),
);
</script>
