<template>
  <div
    data-quick-phrase-panel
    class="flex flex-col overflow-hidden rounded-box border border-base-300 bg-base-100 text-base-content shadow-xl"
  >
    <div class="flex items-center justify-between gap-2 border-b border-base-300/70 px-2.5 py-1.5">
      <span class="text-caption font-medium text-base-content/70">{{ t("chat.quickPhrases.title") }}</span>
      <span class="shrink-0 text-caption text-base-content/45">{{ t("chat.quickPhrases.hint") }}</span>
    </div>

    <!-- 新增与编辑共用同一张表单：两条流程要填的是同一组字段，分开写只会让两处校验走岔。 -->
    <form
      v-if="formOpen"
      class="flex flex-col gap-1.5 p-2"
      data-quick-phrase-form
      @submit.prevent="submitForm"
    >
      <input
        v-model="formName"
        type="text"
        class="input input-xs w-full"
        data-quick-phrase-name
        :placeholder="t('chat.quickPhrases.namePlaceholder')"
        @keydown.enter.prevent="submitForm"
      />
      <textarea
        v-model="formPrompt"
        rows="2"
        class="textarea textarea-xs w-full resize-none"
        data-quick-phrase-prompt
        :placeholder="t('chat.quickPhrases.promptPlaceholder')"
      />
      <div class="flex items-center gap-1">
        <button
          type="submit"
          class="btn btn-primary btn-xs"
          data-quick-phrase-save
          :disabled="!formPrompt.trim()"
        >{{ t("chat.quickPhrases.save") }}</button>
        <button
          type="button"
          class="btn btn-ghost btn-xs"
          data-quick-phrase-cancel
          @click="closeForm"
        >{{ t("chat.quickPhrases.cancel") }}</button>
        <button
          v-if="editingId"
          type="button"
          class="btn btn-ghost btn-xs ml-auto text-error"
          data-quick-phrase-delete
          @click="removeEditing"
        >{{ t("chat.quickPhrases.delete") }}</button>
      </div>
    </form>

    <template v-else>
      <div class="max-h-56 overflow-y-auto overscroll-contain p-1">
        <div
          v-for="(item, index) in phrases"
          :key="item.id"
          class="group flex items-center gap-1 rounded-lg pr-1 transition-colors"
          :class="index === activeIndex ? 'bg-base-200' : 'hover:bg-base-200/80'"
        >
          <button
            type="button"
            class="flex min-w-0 flex-1 flex-col items-start gap-0.5 px-2 py-1 text-left"
            :data-quick-phrase-option-index="index"
            @click="emit('select', index)"
          >
            <span class="max-w-full truncate text-xs leading-4">{{ item.name || item.prompt }}</span>
            <span
              v-if="item.name && item.name !== item.prompt"
              class="max-w-full truncate text-caption leading-4 text-base-content/55"
            >{{ item.prompt }}</span>
          </button>
          <button
            type="button"
            class="btn btn-ghost btn-xs btn-circle shrink-0 text-base-content/50 opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100"
            :data-quick-phrase-edit="item.id"
            :title="t('chat.quickPhrases.edit')"
            :aria-label="t('chat.quickPhrases.edit')"
            @click.stop="startEdit(item)"
          >
            <AppIcon name="edit" class="h-3 w-3" />
          </button>
        </div>
        <div
          v-if="phrases.length === 0"
          class="px-2.5 py-3 text-xs text-base-content/60"
          data-quick-phrase-empty
        >{{ t("chat.quickPhrases.empty") }}</div>
      </div>

      <div class="border-t border-base-300/70 p-1">
        <button
          type="button"
          class="flex w-full items-center gap-1.5 rounded-lg px-2 py-1 text-xs text-base-content/70 transition-colors hover:bg-base-200/80"
          data-quick-phrase-create
          @click="startCreate"
        >
          <AppIcon name="plus" class="h-3 w-3 shrink-0" />
          <span class="truncate">{{ t("chat.quickPhrases.create") }}</span>
        </button>
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../shared/components/AppIcon.vue";
import type { QuickPhrase, QuickPhraseDraft } from "../composables/use-chat-quick-phrases";

/**
 * 快捷短语面板：输入框里按 Tab 弹出。
 *
 * 这一层只管展示与表单，存取与合并都在 `useChatQuickPhrases` 里——
 * 面板拿到的是最终列表，改完只发事件，不自己写盘。
 */
withDefaults(
  defineProps<{
    phrases: QuickPhrase[];
    activeIndex?: number;
  }>(),
  { activeIndex: 0 },
);

const emit = defineEmits<{
  (event: "select", index: number): void;
  (event: "create", draft: QuickPhraseDraft): void;
  (event: "update", payload: { id: string } & QuickPhraseDraft): void;
  (event: "remove", id: string): void;
}>();

const { t } = useI18n();

const editingId = ref("");
const creating = ref(false);
const formName = ref("");
const formPrompt = ref("");

const formOpen = computed(() => creating.value || Boolean(editingId.value));

function startCreate() {
  editingId.value = "";
  creating.value = true;
  formName.value = "";
  formPrompt.value = "";
}

function startEdit(item: QuickPhrase) {
  creating.value = false;
  editingId.value = item.id;
  formName.value = item.name;
  formPrompt.value = item.prompt;
}

function closeForm() {
  creating.value = false;
  editingId.value = "";
  formName.value = "";
  formPrompt.value = "";
}

function submitForm() {
  const prompt = formPrompt.value.trim();
  if (!prompt) return;
  const draft: QuickPhraseDraft = { name: formName.value.trim(), prompt };
  if (editingId.value) {
    emit("update", { id: editingId.value, ...draft });
  } else {
    emit("create", draft);
  }
  closeForm();
}

function removeEditing() {
  const id = editingId.value;
  closeForm();
  if (id) emit("remove", id);
}

defineExpose({ startCreate, startEdit, closeForm });
</script>
