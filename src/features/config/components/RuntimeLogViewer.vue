<template>
  <div class="grid min-w-0 gap-2">
    <div class="flex min-w-0 flex-wrap items-center gap-2 text-xs">
      <label class="flex items-center gap-1">
        <span class="opacity-60">{{ t("runtimeLogs.level") }}</span>
        <PaiSelect
          :model-value="runtimeLevelFilter"
          :options="runtimeLevelSelectOptions"
          size="xs"
          class="w-28"
          @update:model-value="onRuntimeLevelFilterChange"
        />
      </label>
      <label class="flex items-center gap-1">
        <span class="opacity-60">{{ t("runtimeLogs.module") }}</span>
        <PaiSelect
          :model-value="runtimeModuleFilter"
          :options="runtimeModuleSelectOptions"
          size="xs"
          class="w-44 max-w-full"
          @update:model-value="onRuntimeModuleFilterChange"
        />
      </label>
      <div class="ml-auto flex items-center gap-1">
        <button
          class="btn btn-md bg-base-100"
          type="button"
          :disabled="filteredRuntimeLogs.length === 0"
          @click="copyRuntimeLogs"
        >
          {{ t("common.copy") }}
        </button>
        <button
          class="btn btn-md bg-base-100"
          type="button"
          :disabled="props.loading"
          @click="emit('refresh')"
        >
          {{ t("common.refresh") }}
        </button>
        <button
          class="btn btn-md bg-base-100"
          type="button"
          :disabled="props.entries.length === 0"
          @click="emit('clear')"
        >
          {{ t("common.clear") }}
        </button>
      </div>
    </div>

    <div class="flex min-w-0 flex-wrap items-center gap-2 text-xs text-base-content/60">
      <span>{{ t("runtimeLogs.hint") }}</span>
      <span v-if="copyStatus">{{ copyStatus }}</span>
      <span v-if="props.error" class="break-all text-error">{{ props.error }}</span>
    </div>

    <OverlayScrollArea
      ref="scrollAreaRef"
      class="max-h-[60vh] w-full min-w-0"
      scroller-class="max-h-[60vh] rounded-box border border-base-300 bg-base-100 p-3"
    >
      <pre class="m-0 w-full min-w-0 max-w-full whitespace-pre-wrap break-words text-xs leading-5 [font-family:var(--app-code-font-family)] [overflow-wrap:anywhere]">{{ runtimeLogText }}</pre>
    </OverlayScrollArea>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { useI18n } from "vue-i18n";
import OverlayScrollArea from "../../shared/components/OverlayScrollArea.vue";
import PaiSelect, { type PaiSelectOption } from "../../shared/components/PaiSelect.vue";
import { writeTransportClipboardText } from "../../../services/tauri-api";
import type { RuntimeLogEntry } from "../../../types/app";

type RuntimeLevelFilter = "all" | "info" | "warn" | "error" | "debug" | "trace";

const props = defineProps<{
  entries: RuntimeLogEntry[];
  loading: boolean;
  error: string;
}>();

const emit = defineEmits<{
  (e: "refresh"): void;
  (e: "clear"): void;
}>();

const { t } = useI18n();

const runtimeLevelOptions = ["info", "warn", "error", "debug", "trace"] as const;
const runtimeLevelFilter = ref<RuntimeLevelFilter>("info");
const runtimeModuleFilter = ref("all");
const copyStatus = ref("");
const atBottom = ref(true);

const scrollAreaRef = ref<InstanceType<typeof OverlayScrollArea> | null>(null);
const scroller = shallowRef<HTMLElement | null>(null);
let copyStatusTimer: ReturnType<typeof setTimeout> | null = null;

const runtimeModuleOptions = computed(() => {
  const moduleSet = new Set<string>();
  for (const item of props.entries) {
    const moduleName = extractRuntimeModule(item.message);
    if (moduleName) moduleSet.add(moduleName);
  }
  return Array.from(moduleSet).sort((a, b) => a.localeCompare(b, "zh-CN"));
});

const runtimeLevelSelectOptions = computed<PaiSelectOption[]>(() => [
  { value: "all", label: t("runtimeLogs.all") },
  ...runtimeLevelOptions.map((level) => ({ value: level, label: level.toUpperCase() })),
]);

const runtimeModuleSelectOptions = computed<PaiSelectOption[]>(() => [
  { value: "all", label: t("runtimeLogs.all") },
  ...runtimeModuleOptions.value.map((moduleName) => ({ value: moduleName, label: moduleName })),
]);

function onRuntimeLevelFilterChange(value: string | number) {
  runtimeLevelFilter.value = String(value) as RuntimeLevelFilter;
}

function onRuntimeModuleFilterChange(value: string | number) {
  runtimeModuleFilter.value = String(value);
}

const filteredRuntimeLogs = computed(() =>
  props.entries.filter((item) => {
    if (runtimeLevelFilter.value !== "all"
      && String(item.level || "").trim().toLowerCase() !== runtimeLevelFilter.value) return false;
    if (runtimeModuleFilter.value !== "all" && extractRuntimeModule(item.message) !== runtimeModuleFilter.value) return false;
    return true;
  }),
);

const runtimeLogText = computed(() => {
  if (props.loading && props.entries.length === 0) {
    return t("runtimeLogs.loading");
  }
  if (filteredRuntimeLogs.value.length === 0) {
    return t("runtimeLogs.empty");
  }
  return filteredRuntimeLogs.value.map(formatRuntimeLogLine).join("\n");
});

watch(runtimeModuleOptions, (modules) => {
  if (runtimeModuleFilter.value !== "all" && !modules.includes(runtimeModuleFilter.value)) {
    runtimeModuleFilter.value = "all";
  }
});

watch([runtimeLevelFilter, runtimeModuleFilter], () => {
  copyStatus.value = "";
});

watch(runtimeLogText, async () => {
  if (!atBottom.value) return;
  await nextTick();
  scrollToBottom();
});

watch(
  () => scrollAreaRef.value?.scrollerRef ?? null,
  (el) => bindScroller(el),
);

onMounted(async () => {
  await nextTick();
  bindScroller(scrollAreaRef.value?.scrollerRef ?? null);
  await nextTick();
  scrollToBottom();
});

onBeforeUnmount(() => {
  bindScroller(null);
  if (copyStatusTimer) clearTimeout(copyStatusTimer);
  copyStatusTimer = null;
});

function bindScroller(el: HTMLElement | null) {
  if (scroller.value === el) return;
  scroller.value?.removeEventListener("scroll", handleScroll);
  scroller.value = el;
  el?.addEventListener("scroll", handleScroll, { passive: true });
}

function handleScroll() {
  const el = scroller.value;
  if (!el) return;
  atBottom.value = el.scrollHeight - el.scrollTop - el.clientHeight <= 24;
}

function scrollToBottom() {
  const el = scroller.value;
  if (el) el.scrollTop = el.scrollHeight;
}

function extractRuntimeModule(message: string): string | null {
  const text = String(message || "").trim();
  if (!text.startsWith("[")) return null;
  const matched = text.match(/^\[([^\]]+)\]/);
  return matched?.[1]?.trim() || null;
}

function formatRuntimeLogTime(value: string): string {
  const raw = String(value || "").trim();
  if (!raw) return "";
  const date = new Date(raw);
  if (Number.isNaN(date.getTime())) {
    return raw.replace("T", " ").replace(/(\.\d+)?Z?$/, "");
  }
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

function formatRuntimeLogLine(item: RuntimeLogEntry): string {
  const parts = [`[${formatRuntimeLogTime(item.createdAt)}]`, String(item.level || "").toUpperCase(), item.message];
  if (item.repeat > 1) parts.push(`x${item.repeat}`);
  return parts.join(" ");
}

function flashCopyStatus(text: string) {
  copyStatus.value = text;
  if (copyStatusTimer) clearTimeout(copyStatusTimer);
  copyStatusTimer = setTimeout(() => {
    copyStatus.value = "";
    copyStatusTimer = null;
  }, 2400);
}

async function copyRuntimeLogs() {
  const text = filteredRuntimeLogs.value.map(formatRuntimeLogLine).join("\n");
  if (!text) {
    flashCopyStatus(t("runtimeLogs.noCopyableLogs"));
    return;
  }
  try {
    await writeTransportClipboardText(text);
    flashCopyStatus(t("runtimeLogs.copied", { count: filteredRuntimeLogs.value.length }));
  } catch {
    flashCopyStatus(t("runtimeLogs.copyFailed"));
  }
}
</script>
