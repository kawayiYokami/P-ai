<template>
  <ChatView
    class="h-full"
    composer-scope="side"
    :user-alias="userAlias"
    :persona-name="personaName"
    :user-avatar-url="userAvatarUrl"
    :assistant-avatar-url="assistantAvatarUrl"
    :persona-name-map="personaNameMap"
    :external-agent-ids="externalAgentIds"
    :external-agent-specs="externalAgentSpecs"
    :external-session="runtime.externalSession.value"
    :persona-avatar-url-map="personaAvatarUrlMap"
    :mention-entries="[]"
    :selected-mentions="runtime.selectedMentions.value"
    :latest-user-text="runtime.latestUserText.value"
    :latest-user-images="runtime.latestUserImages.value"
    :frontend-round-phase="runtime.flow.frontendRoundPhase.value"
    :submit-pending="runtime.submitPending.value"
    :chat-error-text="runtime.chatErrorText.value"
    :clipboard-images="runtime.clipboardImages.value"
    :queued-attachment-notices="runtime.queuedAttachmentNotices.value"
    :chat-input="runtime.chatInput.value"
    :conversation-call-primary-api-config-id="runtime.preferredApiConfigId.value"
    :preferred-chat-model-id="runtime.preferredApiConfigId.value"
    tool-review-api-config-id=""
    :tool-review-refresh-tick="0"
    :chat-model-options="chatModelOptions"
    :api-providers="config.apiProviders"
    :plan-mode-enabled="runtime.planModeEnabled.value"
    :chat-usage-percent="messageBlocks.chatUsagePercent.value"
    :media-drag-active="false"
    :chatting="runtime.chatting.value"
    :trimming="false"
    :compacting-conversation="false"
    :conversation-busy="
      isViewLayerBusy({
        trimming: false,
        compactingConversation: false,
        activeConversationId: conversationId,
        organizingContext: runtime.runtimeState.value === 'organizing_context'
          || runtime.runtimeState.value === 'compacting',
      })
    "
    :frozen="false"
    :message-blocks="messageBlocks.visibleMessageBlocks.value"
    :has-more-history="runtime.hasMoreHistory.value"
    :loading-older-history="runtime.loadingOlderHistory.value"
    :latest-own-message-align-request="0"
    :conversation-scroll-to-bottom-request="runtime.conversationScrollToBottomRequest.value"
    :scroll-to-bottom-behavior="runtime.scrollToBottomBehavior.value"
    :current-workspace-name="workspaceName"
    :current-workspace-display-name="workspaceName"
    :current-workspace-root-path="workspaceRootPath"
    :workspaces="workspaces"
    :current-workspace-autonomous-mode="false"
    :active-agent-id="agentId"
    :active-conversation-id="conversationId"
    :current-todos="runtime.currentTodos.value"
    :conversation-chapters="runtime.currentChapters.value"
    :conversation-question-snapshot="runtime.currentQuestions.value"
    :current-theme="currentTheme"
    :unarchived-conversation-items="conversationItems"
    :remote-im-contact-conversations="[]"
    :conversation-items="conversationItems"
    :side-conversation-list-visible="false"
    :initial-tool-review-panel-open="false"
    :conversation-list-tab="'local'"
    :chat-left-panel-mode="'local'"
    :chat-right-panel-mode="'reader'"
    :chat-monitor-panel-mode="'delegate'"
    :create-conversation-agent-options="[]"
    :default-create-conversation-agent-id="agentId"
    :ide-context-groups="[]"
    :terminal-approvals="terminalApprovals"
    :terminal-approval-resolving="terminalApprovalResolving"
    :hide-conversation-control-panel="true"
    :show-attach-action="true"
    :hide-workspace-button="true"
    :read-only="Boolean(props.readOnly)"
    :workspace-access="workspaceAccess"
    @update:chat-input="updateChatInput"
    @send-chat="runtime.send"
    @pick-attachments="handlePickAttachments"
    @queue-image-attachment="handleQueueImageAttachment"
    @remove-clipboard-image="runtime.removeClipboardImage"
    @remove-clipboard-image-by-source-key="runtime.removeClipboardImageBySourceKey"
    @remove-queued-attachment-notice="runtime.removeQueuedAttachmentNotice"
    @stop-chat="runtime.stop"
    @clear-chat-error="clearChatError"
    @refresh-conversation-after-storage-repair="refreshConversationAfterStorageRepair"
    @load-older-history="runtime.loadOlderHistory"
    @load-older-compaction-segment="runtime.loadOlderCompactionSegment"
    @load-older-until-message="runtime.loadOlderUntilMessage"
    @update:conversation-preferred-api-config-id="handleConversationPreferredApiConfigIdChange"
    @recall-turn="runtime.handleRecallTurn"
    @regenerate-turn="runtime.handleRegenerateTurn"
    @create-conversation-branch-from-turn="props.createConversationBranchFromTurn"
    @approve-terminal-approval="(requestId: string, reason?: string) => approveTerminalApproval?.(requestId, reason)"
    @deny-terminal-approval="(requestId: string, reason?: string) => denyTerminalApproval?.(requestId, reason)"
    @approve-terminal-approval-for-session="approveTerminalApprovalForSession?.($event)"
    @approve-terminal-approval-for-workspace="approveTerminalApprovalForWorkspace?.($event)"
    :goal-active="goalActive"
    :goal-dialog-open="goalDialogOpen"
    :goal-saving="goalSaving"
    :goal-error="goalErrorText"
    :active-goal-task="activeGoalTask"
    :recent-goal-task-history="recentGoalTaskHistory"
    @open-goal-task="openGoalTaskDialog"
    @start-goal-task="startGoalTaskWithObjective"
    @close-goal-task="closeGoalTaskDialog"
    @save-goal-task="saveGoalTask"
    @stop-goal-task="stopGoalTask"
    @open-chat-reader-file="handleOpenChatReaderFile"
    @open-chat-reader-directory="handleOpenChatReaderDirectory"
  />
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, toRef } from "vue";
import type { ApiConfigItem, AppConfig, ShellWorkspace } from "../../../types/app";
import ChatView from "./ChatView.vue";
import { useChatMessageBlocks } from "../composables/use-chat-turns";
import { useConversationViewRuntime } from "../composables/use-conversation-view-runtime";
import { isExternalAgentSession } from "../utils/external-agent-session";
import { useGoalTask } from "../composables/use-goal-task";
import { useConversationPreferredModel } from "../composables/use-conversation-preferred-model";
import { isTextRequestFormat } from "../../config/quick-setup/usable-text-llm";
import { isViewLayerBusy } from "../composables/chat-view-busy";
import { getActiveChatComposerScope, clearChatComposerFocus } from "../composables/chat-composer-focus";
import { collectPastedFiles, ingestPastedImages, applyQueuedAttachmentResult } from "../composables/chat-paste-ingest";
import { useI18n } from "vue-i18n";
import { onTransportNotification, invokeTauri, pickTransportAttachmentSources, ingestTransportAttachmentSource } from "../../../services/tauri-api";
import type { ConversationGoalState } from "../../../types/app";
import type { TerminalApprovalConversationItem } from "../../shell/composables/use-terminal-approval";
import type { ExclusiveChatViewSubscriptionSlot } from "../composables/exclusive-chat-view-subscription-slot";

const props = defineProps<{
  conversationId: string;
  subscriptionSlot?: ExclusiveChatViewSubscriptionSlot;
  apiConfigId: string;
  agentId: string;
  personaName: string;
  userAlias: string;
  userAvatarUrl: string;
  assistantAvatarUrl: string;
  personaNameMap: Record<string, string>;
  personaAvatarUrlMap: Record<string, string>;
  /** 外部智能体执行者的智能体 id：命中时输入区不摆内部模型选择器 */
  /** 配置写完后重载智能体名单：外部模型选择器的受控值取自这份快照 */
  externalAgentIds?: string[];
  /** 外部智能体配置（含已发现的模型清单），按智能体 id 索引 */
  externalAgentSpecs?: Record<string, {
    backend: string;
    program?: string | null;
    model?: string | null;
    thinkingLevel?: string | null;
    models?: Array<{ id: string; label: string; isDefault?: boolean; thinkingLevels?: Array<{ value: string; label: string }> }>;
  }>;
  chatModelOptions: ApiConfigItem[];
  workspaceName: string;
  workspaceRootPath: string;
  workspaces: ShellWorkspace[];
  workspaceAccess: "approval" | "full_access";
  currentTheme: string;
  config: AppConfig;
  terminalApprovals?: TerminalApprovalConversationItem[];
  terminalApprovalResolving?: boolean;
  approveTerminalApproval?: (requestId: string, reason?: string) => void;
  denyTerminalApproval?: (requestId: string, reason?: string) => void;
  approveTerminalApprovalForSession?: (requestId: string) => void;
  approveTerminalApprovalForWorkspace?: (requestId: string) => void;
  requestRecallMode?: (payload: {
    turnId: string;
    targetUserMessageId: string;
    conversationId?: string;
  }) => Promise<"with_patch" | "message_only" | "cancel">;
  createConversationBranchFromTurn?: (payload: { turnId: string }) => Promise<void> | void;
  readOnly?: boolean;
}>();

const { t } = useI18n();
let unlistenGoalUpdated: (() => void) | null = null;

const emit = defineEmits<{
  (e: "openChatReaderFile", path: string, line?: number): void;
  (e: "openChatReaderDirectory", path: string, line?: number): void;
}>();

/** 侧边会话里的消息也带文件链接与计划卡片，点击必须往上抛：
    这里不转发，事件就断在 ConversationView，表现是「点了没反应」。 */
function handleOpenChatReaderFile(path: string, line?: number) {
  emit("openChatReaderFile", path, line);
}

function handleOpenChatReaderDirectory(path: string, line?: number) {
  emit("openChatReaderDirectory", path, line);
}

const conversationId = toRef(props, "conversationId");
const apiConfigId = toRef(props, "apiConfigId");
const agentId = toRef(props, "agentId");
const runtime = useConversationViewRuntime({
  conversationId,
  apiConfigId,
  agentId,
  isExternalSession: () => isExternalAgentSession({
    agentId: agentId.value,
    externalAgentIds: props.externalAgentIds,
  }),
  subscriptionSlot: props.subscriptionSlot,
  requestRecallMode: props.requestRecallMode,
  t,
});
const {
  goalDialogOpen,
  goalSaving,
  goalError: goalErrorText,
  activeGoalTask,
  recentGoalTaskHistory,
  chatGoalActive: goalActive,
  openGoalTaskDialog,
  startGoalTaskWithObjective,
  closeGoalTaskDialog,
  saveGoalTask,
  stopGoalTask,
  refreshActiveGoalTask,
  applyConversationGoalUpdated,
} = useGoalTask({
  t,
  currentConversationId: conversationId,
  // 追问侧无全局状态条（transientNotice 是 ChatView 内部机制），
  // goal 完成反馈由按钮高亮与对话框关闭承载，这里静默。
  setStatus: () => {},
});
const activeApiConfig = computed(() =>
  props.chatModelOptions.find((item) => item.id === runtime.preferredApiConfigId.value) || null,
);
const { updateConversationPreferredApiConfigId } = useConversationPreferredModel({
  config: props.config,
  currentChatConversationId: conversationId,
  currentChatPreferredApiConfigId: runtime.preferredApiConfigId,
  isTextRequestFormat,
  setStatus: () => {},
  setStatusError: (key: string, error: unknown) => {
    console.error("[追问会话模型] 保存失败", { key, error });
  },
});
function handleConversationPreferredApiConfigIdChange(value: string) {
  updateConversationPreferredApiConfigId(value);
}
const messageBlocks = useChatMessageBlocks({
  allMessages: runtime.allMessages,
  activeChatApiConfig: activeApiConfig,
  currentConversationId: conversationId,
  contextUsagePreview: runtime.latestContextUsagePreview,
  perfDebug: false,
  perfNow: () => performance.now(),
  taskTriggerLabels: { goal: t("common.goal"), todo: t("common.todo") },
});
const conversationItems = computed(() => conversationId.value ? [{
  conversationId: conversationId.value,
  title: "",
  kind: "local_unarchived" as const,
  messageCount: runtime.allMessages.value.length,
  agentId: agentId.value,
  // 追问侧唯一的整理中信号：后端压缩管线推 organizing_context 时，
  // ChatView 内部横幅与锁定都认这个字段，缺了就会无提示、无锁定。
  runtimeState: runtime.runtimeState.value,
}] : []);

function updateChatInput(value: string) {
  runtime.chatInput.value = value;
}

function clearChatError() {
  runtime.chatErrorText.value = "";
  const cid = String(conversationId.value || "").trim();
  if (!cid) return;
  void invokeTauri("conversation.clearChatError", { input: { conversationId: cid } }).catch((error) => {
    console.warn("[会话错误] 追问清除失败", { conversationId: cid, error });
  });
}

function refreshConversationAfterStorageRepair() {
  void runtime.refreshConversationAfterStorageRepair(conversationId.value);
}

// 追问输入栏的附件入口：与主会话共用同一套「选文件 → 读入 → 入队」链路，
// 入队目标是追问自己的两份队列，不碰主会话。
async function handlePickAttachments(kind?: "image" | "file") {
  const apiConfig = activeApiConfig.value;
  if (!apiConfig) return;
  clearChatError();
  try {
    const sources = await pickTransportAttachmentSources({
      multiple: true,
      directory: false,
      title: kind === "image" ? "选择图片" : "选择附件",
      filters:
        kind === "image"
          ? [{ name: "图片", extensions: ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"] }]
          : undefined,
    });
    for (const source of sources) {
      try {
        const receipt = await ingestTransportAttachmentSource(source);
        applyQueuedAttachmentResult(receipt, apiConfig, {
          setChatError: clearChatError,
          setStatusError: () => {},
          clipboardImages: runtime.clipboardImages,
          queuedAttachmentNotices: runtime.queuedAttachmentNotices,
          hasVisionFallback: false,
        });
      } catch (error) {
        console.error("[追问附件] 读取失败", { fileName: source.fileName, error });
      }
    }
  } catch (error) {
    console.error("[追问附件] 选择失败", { error });
  }
}

// 追问视图里也能用内置浏览器面板：面板合成的标注图同样进追问自己的附件队列，
// 与粘贴/拖拽共用一份入队逻辑，不碰主会话的队列。
async function handleQueueImageAttachment(file: File, browserSourceKey?: string): Promise<void> {
  const apiConfig = activeApiConfig.value;
  if (!apiConfig) return;
  clearChatError();
  await ingestPastedImages([{ file, mime: "image/png" }], apiConfig, {
    setChatError: clearChatError,
    setStatusError: () => {},
    clipboardImages: runtime.clipboardImages,
    queuedAttachmentNotices: runtime.queuedAttachmentNotices,
    hasVisionFallback: false,
  }, browserSourceKey);
}

// 焦点在本视图输入框内时的图片粘贴：与主会话共用同一份入队逻辑，
// 由共享的「最后活跃输入框」状态判断归属，避免图片进错会话队列。
function handleSidePaste(event: ClipboardEvent) {  if (getActiveChatComposerScope() !== "side") return;
  const apiConfig = activeApiConfig.value;
  if (!apiConfig) return;
  const collected = collectPastedFiles(event);
  if (collected.length === 0) return;
  event.preventDefault();
  clearChatError();
  void ingestPastedImages(collected, apiConfig, {
    setChatError: clearChatError,
    setStatusError: () => {},
    clipboardImages: runtime.clipboardImages,
    queuedAttachmentNotices: runtime.queuedAttachmentNotices,
    hasVisionFallback: false,
  });
}

onMounted(() => {
  window.addEventListener("paste", handleSidePaste);
  void refreshActiveGoalTask({ silent: true });
  unlistenGoalUpdated = onTransportNotification<{
    conversationId?: string;
    goal?: ConversationGoalState | null;
  }>("conversation.goalUpdated", (payload) => {
    applyConversationGoalUpdated(payload);
  });
});

onBeforeUnmount(() => {
  window.removeEventListener("paste", handleSidePaste);
  unlistenGoalUpdated?.();
  // 追问视图卸载后不再有 paste 监听：主动清掉共享焦点归属，
  // 避免 scope 残留 side 导致主会话误判而丢弃图片（回退主会话接管）。
  clearChatComposerFocus("side");
});
</script>
