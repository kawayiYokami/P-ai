<template>
  <ConfigRowField :label="t('config.remoteIm.qq.boards')" :hint="t('config.remoteIm.qq.boardHint')" stacked>
    <div class="flex flex-wrap items-center justify-between gap-2 text-xs">
      <span v-if="active && !ids.length" class="font-medium">{{ t('config.remoteIm.qq.pendingBoards') }}</span>
      <span v-else>{{ t('config.remoteIm.qq.boardCount', { count: ids.length }) }}</span>
      <button class="btn btn-md btn-ghost" type="button" :disabled="loading" @click="refresh">
        <span v-if="loading" class="loading loading-spinner loading-xs" />{{ t('common.refresh') }}
      </button>
    </div>
    <p v-if="failed" class="text-xs text-error" role="alert">{{ t('config.remoteIm.qq.boardError') }}</p>
    <p v-else-if="!loading && !boards.length" class="text-xs text-base-content/65">{{ t('config.remoteIm.qq.noBoard') }}</p>
    <p v-if="forumSubscribed === false && boards.some(board => board.kind === 10007)" class="text-xs text-base-content bg-warning/20 rounded-field p-2" role="status">
      {{ t('config.remoteIm.qq.forumUnavailable') }}
    </p>
    <div v-if="boards.length" class="-mx-4 divide-y divide-base-300/60 [&>*]:px-4">
      <div v-for="board in boards" :key="board.id" class="flex min-w-0 items-center justify-between gap-2 py-2 text-sm">
        <span class="min-w-0 break-all"># {{ board.name }}</span>
        <select v-if="board.kind === 10007" class="select select-sm w-auto max-w-[60%]" :aria-label="board.name" :data-qq-board="board.id"
          :value="!ids.includes(board.id) ? 'off' : every.includes(board.id) ? 'every' : 'mention'"
          @change="setForum(board.id, ($event.target as HTMLSelectElement).value)">
          <option value="off">{{ t('config.remoteIm.qq.offline') }}</option>
          <option value="mention">{{ t('config.remoteIm.qq.onlyMention') }}</option>
          <option value="every">{{ t('config.remoteIm.qq.everyThread') }}</option>
        </select>
        <label v-else class="flex shrink-0 items-center gap-2 text-xs">
          {{ t(ids.includes(board.id) ? 'config.remoteIm.qq.mention' : 'config.remoteIm.qq.offline') }}
          <input class="toggle toggle-sm" type="checkbox" :data-qq-board="board.id" :aria-label="board.name" :checked="ids.includes(board.id)" @change="toggle(board)" />
        </label>
      </div>
    </div>
    <button v-if="ids.length" type="button" class="btn btn-ghost btn-md justify-self-start" @click="emit('change', [], [])">{{ t('config.remoteIm.qq.removeBoards') }}</button>
  </ConfigRowField>
</template>

<script setup lang="ts">
import { inject, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import ConfigRowField from "../../../components/ConfigRowField.vue";
import { invokeTauri } from "../../../../../services/tauri-api";
import { remoteImTransport, type QqBoard } from "./qq-scenes";

const props = defineProps<{ contactId: string; ids: string[]; every: string[]; forumSubscribed: boolean | null; active: boolean }>();
const emit = defineEmits<{ change: [ids: string[], every: string[]] }>();
const { t } = useI18n();
const invoke = inject(remoteImTransport, null)?.invoke ?? invokeTauri;
const boards = ref<QqBoard[]>([]);
const loading = ref(false);
const failed = ref(false);
async function refresh() {
  loading.value = true;
  failed.value = false;
  try {
    const result = await invoke<QqBoard[]>("qq_official_list_guild_boards", { input: { contactId: props.contactId } });
    boards.value = result.filter(board => board.kind === 0 || board.kind === 10007);
  } catch {
    failed.value = true;
  } finally {
    loading.value = false;
  }
}
function setForum(id: string, mode: string) {
  const ids = props.ids.filter(value => value !== id);
  const every = props.every.filter(value => value !== id);
  if (mode !== "off") ids.push(id);
  if (mode === "every") every.push(id);
  emit("change", ids, every);
}
function toggle(board: QqBoard) {
  emit("change", props.ids.includes(board.id) ? props.ids.filter((id) => id !== board.id) : [...props.ids, board.id], props.every.filter(id => id !== board.id));
}
onMounted(refresh);
</script>
