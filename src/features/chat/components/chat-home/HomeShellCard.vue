<template>
  <CardShell
    :col-span="colSpan"
    :row-span="rowSpan"
    tone="success"
    :icon="urlItems.length ? 'server' : 'square-terminal'"
    :label="urlItems.length ? t('chat.homePanel.serverLabel') : t('chat.homePanel.shellLabel')"
  >
    <template #trailing>
      <button
        v-if="interruptible"
        type="button"
        class="btn btn-ghost btn-xs btn-circle ml-auto -my-0.5 shrink-0 ecall-home-chip border border-base-300 text-base-content/60 hover:text-error"
        :title="t('chat.homePanel.shellInterrupt')"
        :aria-label="t('chat.homePanel.shellInterrupt')"
        @click.stop="emit('interrupt')"
      >
        <AppIcon name="square" class="size-3" />
      </button>
    </template>
    <!--
      后台服务登记了可访问地址时，内容区就是这份地址列表：一行一个地址，点一行用外部浏览器打开。
      此时不再显示命令与描述——这一格要留给地址，多一行文字就会把地址挤出裁切线。
    -->
    <ul
      v-if="urlItems.length"
      class="my-auto flex min-w-0 flex-col"
      :class="urlItems.length <= 2 ? 'gap-1.5' : 'gap-0.5'"
    >
      <li v-for="item in urlItems" :key="item.url" class="min-w-0">
        <button
          type="button"
          class="group/url ecall-home-chip flex w-full min-w-0 items-center gap-1.5 rounded-md px-1.5 text-caption text-base-content/80 transition-all hover:text-primary active:scale-[0.99] focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary/50"
          :class="urlItems.length <= 2 ? 'h-7' : 'h-5.5'"
          :title="item.url"
          @click.stop="handleOpenUrl(item)"
        >
          <AppIcon
            name="external-link"
            class="size-3 shrink-0 text-base-content/45 transition-colors group-hover/url:text-primary"
            aria-hidden="true"
          />
          <span class="min-w-0 flex-1 truncate text-left">{{ item.text }}</span>
        </button>
      </li>
    </ul>
    <template v-else>
      <span class="line-clamp-2 text-sm leading-snug text-base-content/85">{{ description || command }}</span>
      <span
        v-if="starterAvatarUrl || starterName"
        class="mt-1 flex min-w-0 items-center gap-1.5"
      >
        <img
          v-if="starterAvatarUrl && starterName"
          :src="starterAvatarUrl"
          :alt="starterName"
          class="h-3.5 w-3.5 shrink-0 rounded-full object-cover"
        />
        <span
          v-if="starterName"
          class="min-w-0 truncate text-xs text-base-content/45"
          :title="starterName"
        >{{ starterName }}</span>
      </span>
    </template>
    <div
      v-if="footerLeadingText || elapsedText || (urlItems.length && (starterAvatarUrl || starterName))"
      class="mt-auto flex min-w-0 items-center justify-between gap-2 border-t border-base-content/5 pt-1.5 text-caption text-base-content/50"
    >
      <span
        v-if="urlItems.length && (starterAvatarUrl || starterName)"
        class="flex min-w-0 flex-1 items-center gap-1.5"
      >
        <img
          v-if="starterAvatarUrl && starterName"
          :src="starterAvatarUrl"
          :alt="starterName"
          class="h-3.5 w-3.5 shrink-0 rounded-full object-cover"
        />
        <span
          v-if="starterName"
          class="min-w-0 truncate text-base-content/50"
          :title="starterName"
        >{{ starterName }}</span>
      </span>
      <span v-else class="min-w-0 flex-1 truncate font-mono" :title="footerLeadingText || undefined">{{ footerLeadingText }}</span>
      <span
        v-if="elapsedText"
        class="ecall-home-num inline-flex shrink-0 items-center gap-1.5 font-mono text-base-content/65"
        :title="elapsedTitle"
      >
        <span class="relative flex size-2 shrink-0 items-center justify-center" aria-hidden="true">
          <span class="absolute inline-flex size-full animate-ping rounded-full bg-success/75 opacity-75" />
          <span class="relative inline-flex size-1.5 rounded-full bg-success" />
        </span>
        <span>{{ elapsedText }}</span>
      </span>
    </div>
  </CardShell>
</template>

<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import { openTransportExternalUrl } from "../../../../services/tauri-api";
import CardShell from "./CardShell.vue";
import { formatElapsedChinese, formatElapsedTimer } from "./elapsed-format";

/** 地址行上限：后端最多登记 4 个，多出来的按契约不该出现，这里也只画 4 行。 */
const MAX_URL_ROWS = 4;

type ShellUrlItem = { url: string; label: string; text: string };

const props = withDefaults(defineProps<{
  description?: string;
  command?: string;
  startedAt?: string;
  /** 后台服务登记的可访问地址；老快照没有这个字段 */
  urls?: { url: string; label: string }[];
  /** 运行中允许强制打断；为 true 时右上角常驻打断按钮 */
  interruptible?: boolean;
  /** 由容器统一驱动的时钟，避免每张卡片各起一个定时器 */
  nowMs?: number;
  /** 占几列：宿主 ChatHomePanel 算好下发 */
  colSpan?: number;
  /** 占几行：宿主 ChatHomePanel 算好下发 */
  rowSpan?: number;
  /** 发起这条后台命令的人格头像；系统发起的任务没有，就不渲染 */
  starterAvatarUrl?: string;
  /** 发起者角色名，在内容区第二行可见展示（小头像旁的昵称） */
  starterName?: string;
}>(), {
  description: "",
  command: "",
  startedAt: "",
  urls: () => [],
  interruptible: false,
  nowMs: 0,
  colSpan: 1,
  rowSpan: 1,
  starterAvatarUrl: "",
  starterName: "",
});

const emit = defineEmits<{
  (e: "interrupt"): void;
  /** 地址打不开：交给磁贴墙现有提示通道说一句，不静默 */
  (e: "openFailed", message: string): void;
}>();

const { t } = useI18n();

/**
 * 地址行的显示文本：优先用途标签；标签为空时退回 host（去掉 scheme 与末尾斜杠）。
 * 超长不在这里裁——交给 CSS 截断，完整地址在 `title` 上。
 */
function hostOf(url: string): string {
  try {
    return new URL(url).host || url;
  } catch {
    return url.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "").replace(/\/+$/, "");
  }
}

const urlItems = computed<ShellUrlItem[]>(() => {
  const seen = new Set<string>();
  const items: ShellUrlItem[] = [];
  for (const entry of props.urls || []) {
    const url = String(entry?.url || "").trim();
    // 空地址与重复地址都不画：同一条地址画两行只会让人以为起了两个服务
    if (!url || seen.has(url)) continue;
    seen.add(url);
    const label = String(entry?.label || "").trim();
    items.push({ url, label, text: label || hostOf(url) });
    if (items.length >= MAX_URL_ROWS) break;
  }
  return items;
});

/** 交给宿主能力层开外部浏览器；返回 false 或抛错都算没打开，走提示通道说一声。 */
async function handleOpenUrl(item: ShellUrlItem): Promise<void> {
  try {
    if (await openTransportExternalUrl(item.url)) return;
  } catch (error) {
    console.warn("[首页磁贴] 打开服务地址失败", { url: item.url, error });
  }
  emit("openFailed", t("chat.homePanel.shellUrlOpenFailed", { target: item.text }));
}

const footerLeadingText = computed(() => {
  if (urlItems.value.length > 0) return "";
  return props.description ? props.command : "";
});

const elapsedMs = computed(() => {
  const startedMs = Date.parse(String(props.startedAt || ""));
  const nowMs = Number(props.nowMs || 0);
  if (!Number.isFinite(startedMs) || startedMs <= 0 || !nowMs) return null;
  return Math.max(0, nowMs - startedMs);
});

const elapsedText = computed(() => {
  if (elapsedMs.value === null) return "";
  return formatElapsedTimer(elapsedMs.value);
});

const elapsedTitle = computed(() => {
  if (elapsedMs.value === null) return "";
  return `已运行 ${formatElapsedChinese(elapsedMs.value)}`;
});
</script>

<style scoped>
.ecall-home-num {
  font-variant-numeric: tabular-nums;
}

/* 卡内次级面：底色取与卡面相反的那一档，悬停再推一格。
   磁贴墙没下发变量时退回原来的 base-200 档，独立使用时外观不变。 */
.ecall-home-chip {
  background-color: var(--ecall-home-layer, color-mix(in oklab, var(--color-base-200) 90%, transparent));
}

.ecall-home-chip:hover {
  background-color: var(--ecall-home-layer-hover, var(--color-base-300));
}
</style>
