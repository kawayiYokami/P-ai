<template>
  <EcallDropdown
    v-model="usagePanelOpen"
    teleport
    placement="top"
    :match-trigger-width="false"
    root-class="w-auto min-w-0"
    panel-class="w-80"
  >
    <template #trigger="{ toggle }">
      <button
        type="button"
        data-usage-ring-trigger
        class="btn btn-sm btn-ghost btn-square h-7 min-h-7 w-7"
        :title="t('chat.contextUsageTitle', { percent: normalizedChatUsagePercent })"
        @click="toggle"
      >
        <svg class="h-5 w-5 -rotate-90" viewBox="0 0 36 36">
          <circle
            cx="18"
            cy="18"
            r="14"
            fill="none"
            stroke="currentColor"
            stroke-width="4"
            class="opacity-20"
          />
          <circle
            cx="18"
            cy="18"
            r="14"
            fill="none"
            stroke="currentColor"
            stroke-width="4"
            stroke-linecap="round"
            :stroke-dasharray="ringCircumference"
            :stroke-dashoffset="ringDashoffset"
          />
        </svg>
      </button>
    </template>
    <template #default="{ close }">
      <div class="flex w-80 flex-col gap-2 p-3">
        <div class="flex h-2 overflow-hidden rounded-full bg-base-300">
          <span
            v-for="row in usageRows"
            :key="row.key"
            class="h-full"
            :style="{ width: `${usagePercentOf(row.tokens)}%`, backgroundColor: row.color }"
          />
        </div>
        <ul class="flex flex-col gap-1">
          <li v-for="row in usageRows" :key="row.key" class="flex items-center gap-2 text-xs">
            <span class="h-2 w-2 shrink-0 rounded-full" :style="{ backgroundColor: row.color }" />
            <span class="min-w-0 flex-1 truncate">{{ row.label }}</span>
            <span class="shrink-0 tabular-nums text-base-content/70">{{ formatPanelTokens(row.tokens) }}</span>
            <span class="w-9 shrink-0 text-right tabular-nums text-base-content/50">{{ usagePercentOf(row.tokens) }}%</span>
          </li>
        </ul>
        <div class="flex items-center justify-between text-xs text-base-content/70">
          <span>{{ t("dialogs.trim.breakdownContextWindow") }}</span>
          <span class="tabular-nums">{{ formatPanelTokens(usageWindowTokens) }}</span>
        </div>
        <div class="flex items-center justify-between gap-2">
          <button
            v-if="!externalAgentSession"
            type="button"
            data-preview-prompt
            class="btn btn-sm btn-ghost btn-square"
            :title="t('chat.contextUsagePreviewPrompt')"
            :aria-label="t('chat.contextUsagePreviewPrompt')"
            @click="close(); openPromptPreview()"
          >
            <AppIcon name="search" class="h-4 w-4" />
          </button>
          <button
            v-if="externalAgentSession"
            type="button"
            class="btn btn-sm gap-1 ml-auto"
            :disabled="clearContextDisabled || clearing"
            :title="t('chat.contextClearTitle')"
            @click="close(); handleClearExternalContext()"
          >
            <AppIcon name="rotate-ccw" class="h-3.5 w-3.5" />
            {{ t("chat.contextClear") }}
          </button>
          <!-- 整理会话走的是本地压缩链路，外部智能体没有这条链路，入口随模式一并收起 -->
          <button
            v-if="!externalAgentSession"
            type="button"
            class="btn btn-sm gap-1"
            @click="close(); emit('trim-conversation')"
          >
            <AppIcon name="arrow-shrink" class="h-3.5 w-3.5" />
            {{ t("chat.contextUsageCompact") }}
          </button>
        </div>
      </div>
    </template>
  </EcallDropdown>
  <PromptPreviewDialog
    v-if="!externalAgentSession"
    :open="promptPreviewOpen"
    :title="personaName"
    :model="promptPreviewModelLabel"
    :messages="promptPreviewMessages"
    :tools="promptPreviewTools"
    :loading="promptPreviewLoading"
    :message-tokens="usageBreakdown?.messageTokens"
    :context-window-tokens="usageWindowTokens"
    :error-text="promptPreviewError"
    @close="promptPreviewOpen = false"
  />
</template>

<script setup lang="ts">
import { computed, inject, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../../../shared/components/AppIcon.vue";
import EcallDropdown from "../../../shared/components/EcallDropdown.vue";
import PromptPreviewDialog from "../prompt-preview/PromptPreviewDialog.vue";
import { parseJsonLoosely, parseRequestPreview, type PreviewMessage, type PreviewTool } from "../prompt-preview/prompt-preview";
import { useConversationMaintenanceDialog } from "../../composables/use-conversation-maintenance-dialog";
import { useExternalContextClear } from "../../composables/use-external-context-clear";
import { formatApiConfigOptionLabel } from "../../../config/utils/api-config-display";
import { invokeTauri } from "../../../../services/tauri-api";
import type { ApiConfigItem, ChatConversationOverviewItem } from "../../../../types/app";
import { CHAT_USAGE_PERCENT_KEY } from "./chat-context-usage-key";

const props = withDefaults(defineProps<{
  chatUsagePercent?: number;
  activeConversationId?: string;
  conversationCallPrimaryApiConfigId?: string;
  activeModelId?: string;
  chatModelOptions?: ApiConfigItem[];
  unarchivedConversationItems?: ChatConversationOverviewItem[];
  defaultCreateConversationAgentId?: string;
  personaName?: string;
  /** 外部 CLI 会话：提示词由 CLI 自己拼，预览与本地压缩都不适用，整组入口随模式切换。
   *  必填：漏传会直接编译报错，而不是静默走本地分支。 */
  externalAgentSession: boolean;
  /** 会话忙（流式中 / 冻结）时清空会与写回抢同一把锁，入口置灰 */
  clearContextDisabled?: boolean;
}>(), {
  chatUsagePercent: 0,
  activeConversationId: "",
  conversationCallPrimaryApiConfigId: "",
  activeModelId: "",
  chatModelOptions: () => [],
  unarchivedConversationItems: () => [],
  defaultCreateConversationAgentId: "",
  personaName: "",
  clearContextDisabled: false,
});

const emit = defineEmits<{
  (e: "trim-conversation"): void;
}>();

const { t } = useI18n();

const injectedChatUsagePercent = inject(CHAT_USAGE_PERCENT_KEY, null);
const effectiveChatUsagePercent = computed(() =>
  Number(injectedChatUsagePercent ? injectedChatUsagePercent.value : (props.chatUsagePercent || 0)),
);

const usagePanelOpen = ref(false);

const RING_RADIUS = 14;
const ringCircumference = 2 * Math.PI * RING_RADIUS;

const normalizedChatUsagePercent = computed(() =>
  Math.min(100, Math.max(0, Math.round(effectiveChatUsagePercent.value))),
);

const ringDashoffset = computed(
  () => ringCircumference * (1 - normalizedChatUsagePercent.value / 100),
);

const usageMaintenance = useConversationMaintenanceDialog({
  t,
  currentConversationId: computed(() => String(props.activeConversationId || "").trim()),
  conversationSummaries: computed(() => props.unarchivedConversationItems || []),
  chatUsagePercent: effectiveChatUsagePercent,
  trimCompactNow: async () => {
    emit("trim-conversation");
  },
  trimNow: async () => {
    emit("trim-conversation");
  },
  deleteConversation: () => undefined,
  setStatus: () => undefined,
  setStatusError: () => undefined,
});

const usageBreakdown = computed(
  () => usageMaintenance.trimCompactionPreview.value?.tokenBreakdown,
);
const usageWindowTokens = computed(() =>
  Math.max(0, Number(usageBreakdown.value?.contextWindowTokens) || 0),
);

const COMPACTION_THRESHOLD_RATIO = 0.9;

type UsageRow = { key: string; label: string; tokens: number | undefined; color: string };

const usageRows = computed<UsageRow[]>(() => {
  const breakdown = usageBreakdown.value;
  // 外部智能体：ACP 只给 used / size，没有系统提示词、工具 schema、正文这些分项。
  // 整块换成总量与剩余，不显示任何一个拿不到数的分项行。
  if (props.externalAgentSession) {
    const windowTokens = usageWindowTokens.value;
    const usedTokens = Math.max(0, Number(breakdown?.providerPromptTokens) || 0);
    return [
      {
        key: "used",
        label: t("dialogs.trim.breakdownUsed"),
        tokens: usedTokens,
        color: "var(--color-primary)",
      },
      {
        key: "available",
        label: t("dialogs.trim.breakdownAvailable"),
        tokens: Math.max(0, windowTokens - usedTokens),
        color: "var(--color-base-300)",
      },
    ];
  }
  const rows: UsageRow[] = [
    {
      key: "system",
      label: t("dialogs.trim.breakdownSystem"),
      tokens: breakdown?.systemTokens,
      color: "var(--color-primary)",
    },
    {
      key: "tools",
      label: t("dialogs.trim.breakdownTools"),
      tokens: breakdown?.toolsTokens,
      color: "var(--color-secondary)",
    },
    {
      key: "message",
      label: t("dialogs.trim.breakdownMessage"),
      tokens: breakdown?.messageTokens,
      color: "var(--color-accent)",
    },
  ];
  const windowTokens = usageWindowTokens.value;
  if (windowTokens <= 0) return rows;
  const usedTokens = rows.reduce((sum, row) => sum + Math.max(0, Number(row.tokens) || 0), 0);
  const reservedTokens = Math.round(windowTokens * (1 - COMPACTION_THRESHOLD_RATIO));
  rows.push({
    key: "reserved",
    label: t("dialogs.trim.breakdownReserved"),
    tokens: reservedTokens,
    color: "var(--color-warning)",
  });
  rows.push({
    key: "available",
    label: t("dialogs.trim.breakdownAvailable"),
    tokens: Math.max(0, windowTokens - usedTokens - reservedTokens),
    color: "var(--color-base-300)",
  });
  return rows;
});

function formatUsageTokens(value: number | undefined): string {
  if (value === undefined || !Number.isFinite(value)) return "—";
  const rounded = Math.round(value);
  if (rounded >= 1000) {
    const k = rounded / 1000;
    return `~${Number.isInteger(k) ? String(k) : k.toFixed(1).replace(/\.0$/, "")}K`;
  }
  return `~${rounded.toLocaleString("en-US")}`;
}

function formatExternalUsageTokens(value: number | undefined): string {
  if (value === undefined || !Number.isFinite(value)) return "—";
  const rounded = Math.round(value);
  if (rounded >= 1024 * 1000) {
    const m = rounded / (1024 * 1024);
    return `~${Number.isInteger(m) ? String(m) : m.toFixed(1).replace(/\.0$/, "")}M`;
  }
  if (rounded >= 1024) {
    const k = rounded / 1024;
    return `~${Number.isInteger(k) ? String(k) : k.toFixed(1).replace(/\.0$/, "")}K`;
  }
  return `~${rounded.toLocaleString("en-US")}`;
}

function formatPanelTokens(value: number | undefined): string {
  return props.externalAgentSession ? formatExternalUsageTokens(value) : formatUsageTokens(value);
}

function usagePercentOf(value: number | undefined): number {
  const windowTokens = usageWindowTokens.value;
  if (windowTokens <= 0) return 0;
  return Math.min(100, Math.max(0, Math.round((Math.max(0, Number(value) || 0) / windowTokens) * 100)));
}

watch(usagePanelOpen, async (open) => {
  if (open) await usageMaintenance.openTrimActionDialog();
});

const { clearing, clearExternalContext } = useExternalContextClear({
  t,
  currentConversationId: computed(() => String(props.activeConversationId || "").trim()),
});

async function handleClearExternalContext() {
  const cleared = await clearExternalContext();
  if (cleared) {
    usageMaintenance.closeTrimActionDialog();
  }
}

const promptPreviewOpen = ref(false);
const promptPreviewLoading = ref(false);
const promptPreviewError = ref("");
const promptPreviewMessages = ref<PreviewMessage[]>([]);
const promptPreviewTools = ref<PreviewTool[]>([]);

const promptPreviewModelLabel = computed(() => {
  const optionId = String(props.activeModelId || "").trim();
  const matched = (props.chatModelOptions || []).find((item) => String(item.id || "").trim() === optionId);
  if (!matched) return optionId;
  return formatApiConfigOptionLabel(matched, t, { providerMaxCharacters: 2 });
});

const activeConversationAgentId = computed(() => {
  const conversationId = String(props.activeConversationId || "").trim();
  const matched = (props.unarchivedConversationItems || []).find((item) => item.conversationId === conversationId);
  return String(matched?.agentId || props.defaultCreateConversationAgentId || "").trim();
});

async function openPromptPreview() {
  const conversationId = String(props.activeConversationId || "").trim();
  promptPreviewOpen.value = true;
  promptPreviewError.value = "";
  if (!conversationId) {
    promptPreviewMessages.value = [];
    promptPreviewTools.value = [];
    promptPreviewError.value = "这条会话还没有可预览的内容。";
    return;
  }
  promptPreviewLoading.value = true;
  try {
    const preview = await invokeTauri<{ requestBodyJson?: string; toolsJson?: string }>("prompt.preview", {
      input: {
        apiConfigId: String(props.conversationCallPrimaryApiConfigId || "").trim() || undefined,
        agentId: activeConversationAgentId.value || undefined,
        conversationId,
      },
      previewMode: "chat",
    });
    const parsed = parseRequestPreview({
      messages: parseJsonLoosely(preview?.requestBodyJson),
      tools: parseJsonLoosely(preview?.toolsJson),
    });
    promptPreviewMessages.value = parsed.messages;
    promptPreviewTools.value = parsed.tools;
  } catch (error) {
    promptPreviewMessages.value = [];
    promptPreviewTools.value = [];
    promptPreviewError.value = String(error);
  } finally {
    promptPreviewLoading.value = false;
  }
}
</script>
