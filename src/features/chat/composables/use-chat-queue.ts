import { computed, ref, onMounted, onUnmounted, type Ref } from "vue";
import { invokeTauri, onTransportNotification } from "../../../services/tauri-api";

export type ChatQueueEvent = {
  id: string;
  source: "user" | "task" | "delegate" | "system" | "remote_im" | "team";
  queueMode: "normal" | "guided" | "reminder";
  /** 挂起：压住不发，用户手动解除前不参与调度；与 queueMode 正交（后端 held 字段） */
  held?: boolean;
  createdAt: string;
  messagePreview: string;
  messageText?: string;
  conversationId: string;
  senderName?: string;
};

export type ChatQueueRecallImage = {
  mime: string;
  bytesBase64: string;
  name?: string;
};

export type ChatQueueRecallAttachment = {
  path: string;
  mime: string;
  name: string;
};

export type ChatQueueRecallResult = {
  removed: boolean;
  messageText: string;
  notInQueue?: boolean;
  images: ChatQueueRecallImage[];
  attachments: ChatQueueRecallAttachment[];
};

export type RecalledClipboardImage = {
  mime: string;
  bytesBase64: string;
  previewDataUrl: string;
  name?: string;
  /** 图片原文件已落盘时的绝对路径：再次发送时直接沿用，不重新上传二进制 */
  savedPath?: string;
};

export type RecalledQueuedAttachmentNotice = {
  id: string;
  fileName: string;
  path: string;
  mime: string;
};

export function normalizeChatQueueRecallResult(
  raw: Partial<ChatQueueRecallResult> | null | undefined,
): ChatQueueRecallResult {
  return {
    removed: !!raw?.removed,
    messageText: String(raw?.messageText || ""),
    notInQueue: raw?.notInQueue === true,
    images: Array.isArray(raw?.images) ? raw.images : [],
    attachments: Array.isArray(raw?.attachments) ? raw.attachments : [],
  };
}

export function buildRecalledClipboardImages(
  images: ChatQueueRecallImage[] | null | undefined,
): RecalledClipboardImage[] {
  return (Array.isArray(images) ? images : []).map((image) => {
    const mime = String(image?.mime || "");
    const bytesBase64 = String(image?.bytesBase64 || "");
    const normalized: RecalledClipboardImage = {
      mime,
      bytesBase64,
      previewDataUrl: `data:${mime};base64,${bytesBase64}`,
    };
    if (image?.name) {
      normalized.name = image.name;
    }
    return normalized;
  });
}

/**
 * 撤回附件里哪些其实是图片：发送时带落盘路径的图片走的是 Attachment 分片（image/*），
 * 与普通附件混在同一份 attachments 里，回填前必须先分出来，否则会被画成文件磁贴、点不开预览。
 */
export function isRecallableImageAttachment(attachment: ChatQueueRecallAttachment): boolean {
  const mime = String(attachment?.mime || "").trim().toLowerCase();
  if (mime.startsWith("image/")) return true;
  if (mime) return false;
  const path = String(attachment?.path || "").trim().toLowerCase();
  return /\.(png|jpe?g|gif|webp|bmp|heic|heif|svg)$/.test(path);
}

function mimeFromImageDataUrl(dataUrl: string): string {
  const match = /^data:([^;,]+)[;,]/.exec(String(dataUrl || "").trim());
  return (match?.[1] || "").trim().toLowerCase();
}

function bytesBase64FromImageDataUrl(dataUrl: string): string {
  const text = String(dataUrl || "").trim();
  const commaIndex = text.indexOf(",");
  return commaIndex >= 0 ? text.slice(commaIndex + 1).trim() : "";
}

/**
 * 把撤回结果里的图片附件读成可预览的剪贴板图片；读不到原图（文件已删、不是图片）的
 * 原样留在 attachments 里，退回原有的文件磁贴，不丢附件。
 */
export async function splitRecalledImageAttachments(
  attachments: ChatQueueRecallAttachment[] | null | undefined,
  readImageDataUrl: (path: string) => Promise<string | null | undefined>,
): Promise<{ images: RecalledClipboardImage[]; attachments: ChatQueueRecallAttachment[] }> {
  const images: RecalledClipboardImage[] = [];
  const rest: ChatQueueRecallAttachment[] = [];
  for (const attachment of Array.isArray(attachments) ? attachments : []) {
    if (!isRecallableImageAttachment(attachment)) {
      rest.push(attachment);
      continue;
    }
    const path = String(attachment?.path || "").trim();
    if (!path) {
      rest.push(attachment);
      continue;
    }
    let dataUrl = "";
    try {
      dataUrl = String((await readImageDataUrl(path)) || "").trim();
    } catch {
      dataUrl = "";
    }
    const bytesBase64 = bytesBase64FromImageDataUrl(dataUrl);
    const mime = mimeFromImageDataUrl(dataUrl) || String(attachment?.mime || "").trim().toLowerCase();
    if (!dataUrl.startsWith("data:image/") || !bytesBase64 || !mime.startsWith("image/")) {
      rest.push(attachment);
      continue;
    }
    const image: RecalledClipboardImage = {
      mime,
      bytesBase64,
      previewDataUrl: dataUrl,
      savedPath: path,
    };
    const name = String(attachment?.name || "").trim();
    if (name) image.name = name;
    images.push(image);
  }
  return { images, attachments: rest };
}

export function buildRecalledAttachmentNotices(
  attachments: ChatQueueRecallAttachment[] | null | undefined,
  timestamp = Date.now(),
): RecalledQueuedAttachmentNotice[] {
  return (Array.isArray(attachments) ? attachments : []).map((attachment, index) => {
    const path = String(attachment?.path || "");
    const name = String(attachment?.name || "");
    return {
      id: `recall-${timestamp}-${index}`,
      fileName: name || path,
      path,
      mime: String(attachment?.mime || ""),
    };
  });
}

export type ChatQueueMarkGuidedResult = {
  updated: boolean;
  notInQueue?: boolean;
};

export type ChatQueueMoveResult = {
  updated: boolean;
  notInQueue?: boolean;
};

export type ChatQueueSetHeldResult = {
  updated: boolean;
  notInQueue?: boolean;
  /** 后端 Err 的原文（真拒绝，如来源/互斥守卫）：非空表示这次点击被明确拒绝，不再静默 */
  error?: string;
};

export const CHAT_QUEUE_OUT_OF_SYNC_EVENT = "easy-call:chat-queue-out-of-sync";

export type ChatQueueOutOfSyncDetail = {
  eventId: string;
  conversationId: string;
  reason: "not_in_queue";
};

export function broadcastChatQueueOutOfSync(detail: ChatQueueOutOfSyncDetail) {
  if (typeof window === "undefined" || typeof window.dispatchEvent !== "function") return;
  try {
    window.dispatchEvent(new CustomEvent(CHAT_QUEUE_OUT_OF_SYNC_EVENT, { detail }));
  } catch (error) {
    console.error("[聊天队列] Failed to broadcast out-of-sync:", error);
  }
}

/**
 * 「命令不存在 / 未实现」类错误的判据：旧版本后端没有这条命令时，IPC 层抛的是这类文案。
 * 命中它们继续静默（等快照纠正）；不命中的一律当后端真拒绝，把原文摊给用户看。
 * 后端真拒绝目前都是中文短句（来源校验、引导/提醒互斥），不会撞上这些英文模式。
 */
const QUEUE_COMMAND_UNAVAILABLE_PATTERNS = [
  /not found/i,
  /not implemented/i,
  /unknown command/i,
  /no such command/i,
  /method not found/i,
  /WEB_NATIVE_CAPABILITY_UNAVAILABLE/,
];

function isQueueCommandUnavailable(message: string): boolean {
  return QUEUE_COMMAND_UNAVAILABLE_PATTERNS.some((pattern) => pattern.test(message));
}

export type MainSessionState = "idle" | "assistant_streaming" | "organizing_context";

/**
 * 队列面板只展示用户自己的排队消息：系统消息与队伍内部传信（team）不是用户发的话，
 * 不进队列露头，否则队员会话里的邮件会被当成用户待发消息列出来。
 */
export function isUserVisibleQueueEvent(
  event: ChatQueueEvent,
  activeConversationId: string,
): boolean {
  const wantedId = String(activeConversationId || "").trim();
  if (!wantedId) return false;
  if (String(event.conversationId || "").trim() !== wantedId) return false;
  return event.source !== "system" && event.source !== "team";
}

type ChatQueueSnapshotPush = {
  queueEvents: ChatQueueEvent[];
  sessionState: MainSessionState;
};

type UseChatQueueOptions = {
  enabled?: Ref<boolean> | boolean;
};

function isMainSessionState(value: unknown): value is MainSessionState {
  return value === "idle" || value === "assistant_streaming" || value === "organizing_context";
}

export function useChatQueue(options: UseChatQueueOptions = {}) {
  const queueEvents = ref<ChatQueueEvent[]>([]);
  const sessionState = ref<MainSessionState>("idle");
  const polling = ref(false);
  /** 上一次挂起被后端拒绝的原文：非空时由队列上方的一行错误条显示，下一次 setHeld 时清掉 */
  const heldActionError = ref("");
  const unlisteners: Array<() => void> = [];
  const enabled = computed(() => {
    const configured = options.enabled;
    const configuredValue = typeof configured === "object" && configured && "value" in configured
      ? configured.value
      : configured;
    return configuredValue !== false;
  });

  async function refreshQueue() {
    if (!enabled.value) {
      queueEvents.value = [];
      return;
    }
    try {
      const events = await invokeTauri<ChatQueueEvent[]>("chat.queueSnapshot", {}, 10000);
      queueEvents.value = events || [];
    } catch (error) {
      console.error("[聊天队列] Failed to refresh queue:", error);
      queueEvents.value = [];
    }
  }

  async function refreshSessionState() {
    if (!enabled.value) {
      sessionState.value = "idle";
      return;
    }
    try {
      const state = await invokeTauri<MainSessionState>("chat.sessionStateSnapshot", {}, 10000);
      sessionState.value = state || "idle";
    } catch (error) {
      console.error("[聊天队列] Failed to refresh session state:", error);
    }
  }

  function findQueuedConversationId(eventId: string): string {
    const hit = queueEvents.value.find((event) => event.id === eventId);
    return String(hit?.conversationId || "").trim();
  }

  async function recallQueueEvent(eventId: string): Promise<ChatQueueRecallResult> {
    if (!enabled.value) {
      return { removed: false, messageText: "", notInQueue: false, images: [], attachments: [] };
    }
    try {
      const raw = await invokeTauri<ChatQueueRecallResult>("chat.queueRecall", { eventId }, 10000);
      const result = normalizeChatQueueRecallResult(raw);
      if (result.removed) {
        await refreshQueue();
        return result;
      }
      // 仅当后端准确反馈不在队列时才做失配双刷，其他失败保持静默。
      if (result.notInQueue) {
        const conversationId = findQueuedConversationId(eventId);
        await refreshQueue();
        broadcastChatQueueOutOfSync({ eventId, conversationId, reason: "not_in_queue" });
      }
      return result;
    } catch (error) {
      console.error("[聊天队列] Failed to recall queue event:", error);
      return { removed: false, messageText: "", notInQueue: false, images: [], attachments: [] };
    }
  }

  async function markGuided(eventId: string): Promise<ChatQueueMarkGuidedResult> {
    if (!enabled.value) return { updated: false, notInQueue: false };
    try {
      const raw = await invokeTauri<ChatQueueMarkGuidedResult | boolean>("chat.queueMarkGuided", { eventId }, 10000);
      const normalized: ChatQueueMarkGuidedResult = typeof raw === "boolean"
        ? { updated: raw, notInQueue: !raw }
        : { updated: !!raw?.updated, notInQueue: raw?.notInQueue === true };
      if (normalized.updated) {
        await refreshQueue();
        return normalized;
      }
      // 仅当后端准确反馈不在队列时才做失配双刷，其他失败保持静默。
      if (normalized.notInQueue) {
        const conversationId = findQueuedConversationId(eventId);
        await refreshQueue();
        broadcastChatQueueOutOfSync({ eventId, conversationId, reason: "not_in_queue" });
      }
      return normalized;
    } catch (error) {
      console.error("[聊天队列] Failed to mark event guided:", error);
      return { updated: false, notInQueue: false };
    }
  }

  async function setHeld(eventId: string, held: boolean): Promise<ChatQueueSetHeldResult> {
    heldActionError.value = "";
    if (!enabled.value) return { updated: false, notInQueue: false };
    try {
      const raw = await invokeTauri<ChatQueueSetHeldResult | boolean>("chat.queueSetHeld", { eventId, held }, 10000);
      const normalized: ChatQueueSetHeldResult = typeof raw === "boolean"
        ? { updated: raw, notInQueue: !raw }
        : { updated: !!raw?.updated, notInQueue: raw?.notInQueue === true };
      if (normalized.updated) {
        await refreshQueue();
        return normalized;
      }
      // 仅当后端准确反馈不在队列时才做失配双刷，其他失败保持静默。
      if (normalized.notInQueue) {
        const conversationId = findQueuedConversationId(eventId);
        await refreshQueue();
        broadcastChatQueueOutOfSync({ eventId, conversationId, reason: "not_in_queue" });
      }
      return normalized;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error || "");
      // 命令未实现 = 旧后端：继续静默等快照，这是预期行为，不打扰用户。
      if (isQueueCommandUnavailable(message)) {
        console.warn("[聊天队列] 挂起命令后端未提供，本次操作已忽略:", message);
        return { updated: false, notInQueue: false };
      }
      // 其余是后端真拒绝（来源校验 / 与引导互斥等）：原文存下来摊到队列上方，
      // 一次点击只显示这一条，不弹窗、不重复轰炸。
      const rejection = message.trim() || "挂起操作失败";
      console.error("[聊天队列] Failed to set queue event held:", error);
      heldActionError.value = rejection;
      return { updated: false, notInQueue: false, error: rejection };
    }
  }

  async function moveQueueEvent(eventId: string, beforeEventId: string | null): Promise<ChatQueueMoveResult> {
    if (!enabled.value) return { updated: false, notInQueue: false };
    try {
      const raw = await invokeTauri<ChatQueueMoveResult | boolean>(
        "chat.queueMove",
        { eventId, beforeEventId },
        10000,
      );
      const normalized: ChatQueueMoveResult = typeof raw === "boolean"
        ? { updated: raw, notInQueue: !raw }
        : { updated: !!raw?.updated, notInQueue: raw?.notInQueue === true };
      // 顺序是后端的事实：只在成功时重拉快照，不做本地乐观改序。
      if (normalized.updated) {
        await refreshQueue();
        return normalized;
      }
      // 与挂起同口径：后端准确说「不在队列」时才做失配双刷，其余保持静默。
      if (normalized.notInQueue) {
        const conversationId = findQueuedConversationId(eventId);
        await refreshQueue();
        broadcastChatQueueOutOfSync({ eventId, conversationId, reason: "not_in_queue" });
      }
      return normalized;
    } catch (error) {
      console.error("[聊天队列] Failed to move queue event:", error);
      return { updated: false, notInQueue: false };
    }
  }

  async function startPolling() {
    if (polling.value || !enabled.value) return;
    polling.value = true;

    try {
      await refreshQueue();
      await refreshSessionState();
      const applyQueueSnapshot = (payload: ChatQueueSnapshotPush | undefined | null) => {
        queueEvents.value = Array.isArray(payload?.queueEvents) ? payload.queueEvents : [];
        sessionState.value = isMainSessionState(payload?.sessionState) ? payload.sessionState : "idle";
      };
      const refreshRuntimeSnapshot = () => {
        void refreshQueue();
        void refreshSessionState();
      };
      unlisteners.push(onTransportNotification("chat.queueSnapshotUpdated", (payload) => {
        applyQueueSnapshot(payload as ChatQueueSnapshotPush);
      }));
      unlisteners.push(onTransportNotification("chat.roundStarted", refreshRuntimeSnapshot));
      unlisteners.push(onTransportNotification("chat.roundFinished", refreshRuntimeSnapshot));
      // 历史落地意味着队列已被消费：切会话期间错过快照推送时，靠它把队列刷掉，
      // 否则切回会看到历史已刷出、队列还挂着的 ghost。
      unlisteners.push(onTransportNotification("chat.historyFlushed", refreshRuntimeSnapshot));
      // 浏览器切后台/息屏/弱网可能丢推送：回焦、可见、重连时补拉一次。
      if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
        const handleWindowReturn = () => {
          if (typeof document !== "undefined" && document.hidden) return;
          void refreshQueue();
        };
        const handleOnline = () => {
          void refreshQueue();
        };
        window.addEventListener("focus", handleWindowReturn);
        window.addEventListener("online", handleOnline);
        const handleVisibility = () => {
          if (typeof document !== "undefined" && !document.hidden) void refreshQueue();
        };
        if (typeof document !== "undefined" && typeof document.addEventListener === "function") {
          document.addEventListener("visibilitychange", handleVisibility);
          unlisteners.push(() => document.removeEventListener("visibilitychange", handleVisibility));
        }
        unlisteners.push(() => window.removeEventListener("focus", handleWindowReturn));
        unlisteners.push(() => window.removeEventListener("online", handleOnline));
      }
    } catch (error) {
      polling.value = false;
      while (unlisteners.length > 0) {
        const stop = unlisteners.pop();
        stop?.();
      }
      throw error;
    }
  }

  function stopPolling() {
    while (unlisteners.length > 0) {
      const stop = unlisteners.pop();
      stop?.();
    }
    polling.value = false;
  }

  onMounted(() => {
    void startPolling();
  });

  onUnmounted(() => {
    stopPolling();
  });

  return {
    queueEvents,
    sessionState,
    polling,
    refreshQueue,
    refreshSessionState,
    recallQueueEvent,
    markGuided,
    setHeld,
    moveQueueEvent,
    heldActionError,
    startPolling,
    stopPolling,
  };
}
