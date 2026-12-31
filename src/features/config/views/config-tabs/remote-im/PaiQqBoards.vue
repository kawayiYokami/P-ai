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
    <div v-for="board in boards" :key="board.id" class="flex min-w-0 items-center justify-between gap-2 py-1 text-sm">
      <span class="min-w-0 break-all"># {{ board.name }}</span>
      <label class="flex shrink-0 items-center gap-2 text-xs">
        {{ t(board.kind !== 0 ? 'config.remoteIm.qq.unsupported' : ids.includes(board.id) ? 'config.remoteIm.qq.mention' : 'config.remoteIm.qq.offline') }}
        <input class="toggle toggle-sm" type="checkbox" :data-qq-board="board.id" :aria-label="board.name" :disabled="board.kind !== 0" :checked="board.kind === 0 && ids.includes(board.id)" @change="toggle(board)" />
      </label>
    </div>
    <button v-if="ids.length" type="button" class="btn btn-ghost btn-md justify-self-start" @click="emit('change', [])">{{ t('config.remoteIm.qq.removeBoards') }}</button>
  </ConfigRowField>
</template>

<script setup lang="ts">
import { inject, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import ConfigRowField from "../../../components/ConfigRowField.vue";
import { invokeTauri } from "../../../../../services/tauri-api";
import { remoteImTransport, type QqBoard } from "./qq-scenes";

const props = defineProps<{ contactId: string; ids: string[]; active: boolean }>();
const emit = defineEmits<{ change: [ids: string[]] }>();
const { t } = useI18n();
const invoke = inject(remoteImTransport, null)?.invoke ?? invokeTauri;
const boards = ref<QqBoard[]>([]);
const loading = ref(false);
const failed = ref(false);
async function refresh() {
  loading.value = true;
  failed.value = false;
  try {
    boards.value = await invoke<QqBoard[]>("qq_official_list_guild_boards", { input: { contactId: props.contactId } });
  } catch {
    failed.value = true;
  } finally {
    loading.value = false;
  }
}
function toggle(board: QqBoard) {
  if (board.kind !== 0) return;
  emit("change", props.ids.includes(board.id) ? props.ids.filter((id) => id !== board.id) : [...props.ids, board.id]);
}
onMounted(refresh);
</script>
