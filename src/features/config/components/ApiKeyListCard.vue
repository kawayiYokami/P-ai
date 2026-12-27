<template>
  <ConfigGroup :title="title" flush>
    <template #actions>
      <div class="flex items-center gap-1.5">
        <button
          class="btn btn-sm btn-square btn-ghost"
          type="button"
          :title="visible ? t('config.api.hideApiKeys') : t('config.api.showApiKeys')"
          :aria-label="visible ? t('config.api.hideApiKeys') : t('config.api.showApiKeys')"
          @click="toggleVisibility"
        >
          <AppIcon :name="visible ? 'eye-off' : 'eye'" class="size-4" />
        </button>
        <button class="btn btn-sm btn-primary" type="button" @click="openAdd">
          <AppIcon name="plus" class="size-4" />
          <span>{{ t("config.api.addApiKey") }}</span>
        </button>
      </div>
    </template>

    <div v-if="adding" class="grid gap-2 border-b border-base-300/60 px-3.5 py-3">
      <div class="text-xs text-base-content/60">{{ t("config.api.apiKeyTextareaHint") }}</div>
      <textarea
        ref="addTextareaRef"
        v-model="addDraft"
        class="textarea textarea-bordered min-h-24 w-full resize-y font-mono text-sm leading-6"
        :placeholder="t('config.api.apiKeyTextareaPlaceholder')"
        spellcheck="false"
        autocomplete="off"
        autocapitalize="off"
        rows="3"
        @keydown.ctrl.enter.prevent="confirmAdd"
        @keydown.meta.enter.prevent="confirmAdd"
      ></textarea>
      <div class="flex justify-end gap-1.5">
        <button class="btn btn-sm btn-ghost" type="button" @click="cancelAdd">{{ t("common.cancel") }}</button>
        <button class="btn btn-sm btn-primary" type="button" :disabled="pendingAddKeys.length === 0" @click="confirmAdd">
          {{ t("common.confirm") }}
        </button>
      </div>
    </div>

    <div v-if="localKeys.length === 0" class="px-3.5 py-6 text-center text-xs text-base-content/50">
      {{ t("config.api.noApiKey") }}
    </div>
    <div v-else class="divide-y divide-base-300/60">
      <div v-for="(key, index) in localKeys" :key="index" class="flex items-center gap-2 px-3.5 py-2">
        <template v-if="hasAnyStatus">
          <button
            v-if="statusFor(key)"
            type="button"
            class="shrink-0 cursor-pointer leading-none"
            :title="t('config.api.testConnectionReReportTitle')"
            @click="emit('click-status', key.trim())"
          >
            <span v-if="statusFor(key)?.status === 'success'" class="status status-success"></span>
            <span v-else class="status status-error"></span>
          </button>
          <span v-else class="inline-block size-2 shrink-0 rounded-full bg-base-300/70"></span>
        </template>
        <input
          :value="displayValue(key)"
          class="input input-ghost input-sm min-w-0 flex-1 border-0 bg-transparent px-0 font-mono text-sm focus:outline-none"
          :class="{ 'api-key-masked': masked }"
          :readonly="masked && !supportsTextSecurity"
          spellcheck="false"
          autocomplete="off"
          autocapitalize="off"
          @input="onKeyInput(index, $event)"
          @blur="normalizeLocalKeys"
          @keydown.enter.prevent="normalizeLocalKeys"
        />
        <button
          class="btn btn-sm btn-square btn-ghost text-error/80 hover:bg-error/10 hover:text-error"
          type="button"
          :title="t('common.delete')"
          :aria-label="t('common.delete')"
          @click="removeKey(index)"
        >
          <AppIcon name="trash" class="size-4" />
        </button>
      </div>
    </div>
  </ConfigGroup>
</template>

<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import AppIcon from "../../shared/components/AppIcon.vue";
import { useI18n } from "vue-i18n";
import ConfigGroup from "./ConfigGroup.vue";

export type ApiKeyConnectionStatus = {
  status: "success" | "failed";
  latencyMs?: number;
  error?: string;
};

const props = withDefaults(defineProps<{
  title: string;
  modelValue: string[];
  connectionTestKeyStatus?: Record<string, ApiKeyConnectionStatus>;
}>(), {
  connectionTestKeyStatus: undefined,
});

const emit = defineEmits<{
  "update:modelValue": [value: string[]];
  "click-status": [apiKey: string];
}>();

const { t } = useI18n();

// input 没有 password 类型，用 CSS 把文本画成圆点；不支持该 CSS 的浏览器退回只读掩码视图。
const supportsTextSecurity = typeof CSS !== "undefined"
  && typeof CSS.supports === "function"
  && CSS.supports("-webkit-text-security", "disc");

const visible = ref(false);
const masked = computed(() => !visible.value);
const localKeys = ref<string[]>(splitKeys((props.modelValue || []).join("\n")));
const adding = ref(false);
const addDraft = ref("");
const addTextareaRef = ref<HTMLTextAreaElement | null>(null);

function splitKeys(text: string): string[] {
  const seen = new Set<string>();
  const keys: string[] = [];
  for (const line of text.split(/\r?\n/)) {
    const key = line.trim();
    if (!key || seen.has(key)) continue;
    seen.add(key);
    keys.push(key);
  }
  return keys;
}

function sameKeys(left: string[], right: string[]): boolean {
  return left.length === right.length && left.every((key, index) => key === right[index]);
}

const normalizedKeys = computed(() => splitKeys(localKeys.value.join("\n")));

const hasAnyStatus = computed(() => Object.keys(props.connectionTestKeyStatus ?? {}).length > 0);

const pendingAddKeys = computed(() => {
  const existing = new Set(normalizedKeys.value);
  return splitKeys(addDraft.value).filter((key) => !existing.has(key));
});

function emitLocalKeys(next: string[]) {
  if (!sameKeys(next, props.modelValue)) emit("update:modelValue", next);
}

function onKeyInput(index: number, event: Event) {
  localKeys.value[index] = (event.target as HTMLInputElement).value;
  emitLocalKeys(normalizedKeys.value);
}

function normalizeLocalKeys() {
  const next = splitKeys(localKeys.value.join("\n"));
  localKeys.value = next;
  emitLocalKeys(next);
}

function removeKey(index: number) {
  localKeys.value.splice(index, 1);
  normalizeLocalKeys();
}

function openAdd() {
  if (adding.value) {
    addTextareaRef.value?.focus();
    return;
  }
  adding.value = true;
  addDraft.value = "";
  void nextTick(() => addTextareaRef.value?.focus());
}

function cancelAdd() {
  adding.value = false;
  addDraft.value = "";
}

function confirmAdd() {
  if (pendingAddKeys.value.length === 0) return;
  const next = [...normalizedKeys.value, ...pendingAddKeys.value];
  localKeys.value = next;
  emitLocalKeys(next);
  adding.value = false;
  addDraft.value = "";
}

function toggleVisibility() {
  visible.value = !visible.value;
}

function displayValue(key: string): string {
  if (!masked.value || supportsTextSecurity || !key) return key;
  return "•".repeat(Math.min(key.trim().length, 40));
}

function statusFor(key: string): ApiKeyConnectionStatus | undefined {
  const trimmed = key.trim();
  if (!trimmed) return undefined;
  return props.connectionTestKeyStatus?.[trimmed];
}

watch(() => props.modelValue, (value) => {
  const incoming = splitKeys((value || []).join("\n"));
  if (!sameKeys(incoming, normalizedKeys.value)) localKeys.value = incoming;
});
</script>

<style scoped>
.api-key-masked {
  -webkit-text-security: disc;
}
</style>
