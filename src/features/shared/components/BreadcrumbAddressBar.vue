<template>
  <div
    ref="wrapperRef"
    class="min-w-0 flex-1"
    :class="{ 'cursor-text': switchable && !isEditing }"
    @click="onWrapperClick"
  >
    <div
      v-if="!isEditing"
      class="flex min-h-8 items-center rounded-field border border-base-300 bg-base-200/30 px-2.5 py-1"
      :class="switchable ? 'hover:border-base-content/25 hover:bg-base-200/60' : ''"
    >
      <div v-if="breadcrumbs.length === 0" class="truncate font-mono text-xs opacity-70">
        {{ t("fileReader.drive") }}
      </div>
      <div v-else ref="crumbsHost" class="flex min-w-0 flex-1 items-center gap-1 overflow-hidden text-xs">
        <template v-if="hiddenCount > 0">
          <span class="shrink-0 text-base-content/50">…</span>
          <AppIcon name="chevron-right" class="size-3 shrink-0 text-base-content/45" />
        </template>
        <template v-for="(item, index) in visibleBreadcrumbs" :key="item.path">
          <AppIcon
            v-if="index > 0 || hiddenCount > 0"
            name="chevron-right"
            class="size-3 shrink-0 text-base-content/45"
          />
          <button
            type="button"
            class="link link-hover min-w-0 shrink-0 truncate font-mono"
            :class="[item.isLast ? 'max-w-[14rem]' : 'max-w-[10rem]', item.isLast ? 'font-semibold text-base-content' : 'text-base-content/65']"
            :title="item.path"
            @click.stop="emit('navigate', item.path)"
          >
            {{ item.name }}
          </button>
        </template>
      </div>
      <span v-if="switchable" class="ml-2 shrink-0 text-xs opacity-30">✎</span>
    </div>
    <div v-else class="join w-full">
      <input
        ref="inputRef"
        v-model="editValue"
        class="input input-bordered input-sm join-item min-w-0 flex-1 font-mono"
        type="text"
        :placeholder="placeholder ?? t('fileReader.pathPlaceholder')"
        @keydown.enter.prevent="submitEdit"
        @keydown.esc.prevent="cancelEdit"
        @blur="onInputBlur"
      />
      <button type="button" class="btn btn-md join-item" :disabled="!editValue.trim()" @click="submitEdit">
        {{ t("fileReader.go") }}
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "./AppIcon.vue";

const { t } = useI18n();

const props = withDefaults(
  defineProps<{
    path: string;
    placeholder?: string;
    switchable?: boolean;
    disabled?: boolean;
  }>(),
  {
    placeholder: undefined,
    switchable: true,
    disabled: false,
  },
);

const emit = defineEmits<{
  (e: "navigate", path: string): void;
  (e: "submit", path: string): void;
}>();

const isEditing = ref(false);
const editValue = ref("");
const inputRef = ref<HTMLInputElement | null>(null);
const wrapperRef = ref<HTMLElement | null>(null);
const crumbsHost = ref<HTMLElement | null>(null);
const hiddenCount = ref(0);

const breadcrumbs = computed(() => {
  const p = String(props.path || "").trim();
  if (!p) return [] as Array<{ name: string; path: string }>;
  const normalized = p.replace(/\\/g, "/");
  if (/^[A-Za-z]:\/?$/.test(normalized)) {
    return [{ name: normalized.replace(/\/$/, "") || normalized, path: normalized }];
  }
  const parts = normalized.split("/").filter(Boolean);
  const isAbsolute = normalized.startsWith("/");
  const isWindows = /^[A-Za-z]:/.test(normalized);
  let accum = "";
  const result: Array<{ name: string; path: string }> = [];
  if (isAbsolute && !isWindows) {
    result.push({ name: "/", path: "/" });
    accum = "";
  }
  for (let i = 0; i < parts.length; i += 1) {
    const name = parts[i];
    if (isWindows && i === 0 && /^[A-Za-z]:$/.test(name)) {
      accum = `${name}/`;
      result.push({ name, path: accum });
    } else if (isWindows && i === 0) {
      accum = name;
      result.push({ name, path: accum });
    } else {
      if (accum === "/" || accum === "") {
        accum = isAbsolute ? `/${name}` : name;
      } else if (accum.endsWith("/")) {
        accum = `${accum}${name}`;
      } else {
        accum = `${accum}/${name}`;
      }
      result.push({ name, path: accum });
    }
  }
  return result;
});

const visibleBreadcrumbs = computed(() =>
  breadcrumbs.value
    .slice(hiddenCount.value)
    .map((crumb, index, list) => ({ ...crumb, isLast: index === list.length - 1 })),
);

let fitSeq = 0;
let resizeObserver: ResizeObserver | null = null;

async function fitCrumbs() {
  const seq = ++fitSeq;
  hiddenCount.value = 0;
  await nextTick();
  if (seq !== fitSeq) return;
  const host = crumbsHost.value;
  if (!host) return;
  while (hiddenCount.value < breadcrumbs.value.length - 1 && host.scrollWidth > host.clientWidth + 1) {
    hiddenCount.value += 1;
    await nextTick();
    if (seq !== fitSeq) return;
  }
}

onMounted(() => {
  if (wrapperRef.value) {
    resizeObserver = new ResizeObserver(() => {
      void fitCrumbs();
    });
    resizeObserver.observe(wrapperRef.value);
  }
  void fitCrumbs();
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  resizeObserver = null;
});

watch(
  () => [props.path, isEditing.value],
  () => {
    void nextTick(() => fitCrumbs());
  },
);

function enterEdit() {
  if (!props.switchable || props.disabled) return;
  if (isEditing.value) return;
  editValue.value = String(props.path || "").trim();
  isEditing.value = true;
  void nextTick(() => {
    inputRef.value?.focus();
    inputRef.value?.select();
  });
}

function submitEdit() {
  const next = String(editValue.value || "").trim();
  isEditing.value = false;
  if (!next && !String(props.path || "").trim()) return;
  emit("submit", next);
}

function cancelEdit() {
  isEditing.value = false;
  editValue.value = String(props.path || "").trim();
}

function onInputBlur() {
  // 稍微延迟让按钮点击先生效，避免 blur 抢先关闭
  window.setTimeout(() => {
    if (!isEditing.value) return;
    // 失焦自动取消，不触发提交，避免误跳
    cancelEdit();
  }, 150);
}

function onWrapperClick(event: MouseEvent) {
  if (isEditing.value) return;
  if (!props.switchable || props.disabled) return;
  // 点击面包屑按钮已 stopPropagation，这里只处理空白区域
  const target = event.target as HTMLElement | null;
  if (target?.closest("button")) return;
  enterEdit();
}

watch(
  () => props.path,
  () => {
    if (!isEditing.value) {
      editValue.value = String(props.path || "").trim();
    }
  },
);

// 外部可通过点击空白进入编辑，暴露方法以便父组件主动进入
defineExpose({
  enterEdit,
  isEditing,
});
</script>
