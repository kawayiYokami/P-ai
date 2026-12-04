import type { ChatActivityItem, ChatMessage, ScheduleEvent, ScheduleRun } from "../../../types/app";
import { projectChatActivityForDisplay } from "../../../utils/chat-message-semantics";

export type DelegateCursorPhase =
  | "uninitialized"
  | "running_incremental"
  | "completed_aligned";

export interface DelegateTimelineCursorState {
  phase: DelegateCursorPhase;
  lastRunId: string;
  lastEventCount: number;
  lastMessageId: string;
  allMessages: ChatMessage[];
  extractedActivities: ChatActivityItem[];
  runningActivities: ChatActivityItem[];
  pendingToolIndices: Map<string, number>;
  lastAssistantText: string;
}

export function createDelegateTimelineCursor(): DelegateTimelineCursorState {
  return {
    phase: "uninitialized",
    lastRunId: "",
    lastEventCount: 0,
    lastMessageId: "",
    allMessages: [],
    extractedActivities: [],
    runningActivities: [],
    pendingToolIndices: new Map<string, number>(),
    lastAssistantText: "",
  };
}

export function resetDelegateTimelineCursor(cursor: DelegateTimelineCursorState): void {
  cursor.phase = "uninitialized";
  cursor.lastRunId = "";
  cursor.lastEventCount = 0;
  cursor.lastMessageId = "";
  cursor.allMessages = [];
  cursor.extractedActivities = [];
  cursor.runningActivities = [];
  cursor.pendingToolIndices.clear();
  cursor.lastAssistantText = "";
}

export interface DelegateCursorPollQuery {
  afterEventIndex: number | null;
  afterMessageId: string;
}

export function buildDelegateCursorPollQuery(
  cursor: DelegateTimelineCursorState,
): DelegateCursorPollQuery {
  if (cursor.phase === "running_incremental") {
    return {
      afterEventIndex: cursor.lastEventCount,
      afterMessageId: cursor.lastMessageId,
    };
  }
  return {
    afterEventIndex: null,
    afterMessageId: cursor.phase === "uninitialized" ? "" : cursor.lastMessageId,
  };
}

export interface ApplyDelegateCursorInput {
  runsResult: ScheduleRun[];
  freshMessages: ChatMessage[] | null;
  useProcessMessages: boolean;
  isRemoteReply: boolean;
  requestedAfterEventIndex: number | null;
  requestedAfterMessageId: string;
}

export interface ApplyDelegateCursorResult {
  runs: ScheduleRun[];
  activityItems: ChatActivityItem[];
  lastAssistantText: string;
  processedEventCount: number;
  processedMessageCount: number;
  activitiesChanged: boolean;
  needFullMessageRealign: boolean;
}

function appendRunEventIncremental(
  cursor: DelegateTimelineCursorState,
  ev: ScheduleEvent,
  eventIndex: number,
): boolean {
  const detail = (ev.detail ?? {}) as Record<string, unknown>;
  if (ev.phase === "model_round_end") {
    const reasoning = String(detail.reasoningPreview || "").trim();
    if (!reasoning) return false;
    cursor.runningActivities.push({
      kind: "reasoning",
      id: `run-reasoning-${ev.id || eventIndex}`,
      text: reasoning,
    });
    return true;
  }

  if (ev.phase === "tool_call") {
    const name = String(detail.toolName || "tool");
    const callKey = String(detail.callId || detail.toolCallId || name);
    const argsText = String(detail.argPreview || "");
    const idx = cursor.runningActivities.length;
    cursor.runningActivities.push({
      kind: "tool",
      id: `run-tool-${ev.id || eventIndex}`,
      name,
      argsText,
      status: "doing",
    });
    cursor.pendingToolIndices.set(callKey, idx);
    return true;
  }

  if (ev.phase === "tool_result") {
    const name = String(detail.toolName || "tool");
    const callKey = String(detail.callId || detail.toolCallId || name);
    const isError = detail.isError === true;
    const rawText = String(detail.textPreview || "");
    const resultText = isError
      ? (rawText.startsWith("失败") || rawText.startsWith("错误") ? rawText : `[失败] ${rawText}`)
      : rawText;
    const pendingIdx = cursor.pendingToolIndices.get(callKey);
    const prev = pendingIdx !== undefined ? cursor.runningActivities[pendingIdx] : undefined;
    if (pendingIdx !== undefined && prev && prev.kind === "tool") {
      cursor.runningActivities[pendingIdx] = {
        ...prev,
        resultText,
        status: "done",
      };
      cursor.pendingToolIndices.delete(callKey);
    } else {
      cursor.runningActivities.push({
        kind: "tool",
        id: `run-tool-res-${ev.id || eventIndex}`,
        name,
        argsText: "",
        resultText,
        status: "done",
      });
    }
    return true;
  }

  return false;
}

function appendMessagesIncremental(
  cursor: DelegateTimelineCursorState,
  messages: ChatMessage[],
  startIndex: number,
): { processed: number; changed: boolean } {
  let changed = false;
  for (let offset = 0; offset < messages.length; offset++) {
    const msg = messages[offset];
    if (msg.role !== "assistant") continue;

    const text = (msg.parts || [])
      .filter((part) => part.type === "text")
      .map((part) => part.text)
      .join("\n")
      .trim();
    if (text) {
      if (text !== cursor.lastAssistantText) changed = true;
      cursor.lastAssistantText = text;
    }

    const proj = projectChatActivityForDisplay(msg);
    for (let j = 0; j < proj.items.length; j++) {
      const it = proj.items[j];
      if (it.kind === "content" && it.text.trim() === cursor.lastAssistantText) {
        continue;
      }
      cursor.extractedActivities.push({
        ...it,
        id: it.id || `msg-${startIndex + offset}-act-${j}`,
      });
      changed = true;
    }
  }
  return { processed: messages.length, changed };
}

export function applyDelegateCursorUpdate(
  cursor: DelegateTimelineCursorState,
  input: ApplyDelegateCursorInput,
): ApplyDelegateCursorResult {
  const runs = Array.isArray(input.runsResult) ? input.runsResult : [];
  const primaryRun = runs[0] || null;
  const wasUninitialized = cursor.phase === "uninitialized";
  const wasRunning = cursor.phase === "running_incremental";
  const isRunningNow = primaryRun?.status === "running";

  if (isRunningNow && primaryRun) {
    const switchedRun = cursor.lastRunId !== "" && cursor.lastRunId !== primaryRun.runId;
    const isFullFetch = input.requestedAfterEventIndex === null;
    let changed = wasUninitialized || switchedRun;

    if (wasUninitialized || switchedRun || isFullFetch) {
      cursor.runningActivities = [];
      cursor.pendingToolIndices.clear();
      cursor.lastEventCount = 0;
      cursor.lastRunId = primaryRun.runId;
    }

    const events = Array.isArray(primaryRun.events) ? primaryRun.events : [];
    const baseOffset = cursor.lastEventCount;
    for (let idx = 0; idx < events.length; idx++) {
      if (appendRunEventIncremental(cursor, events[idx], baseOffset + idx)) {
        changed = true;
      }
    }
    cursor.lastEventCount += events.length;
    cursor.phase = "running_incremental";

    // 运行期也顺带推进消息游标，但不重扫旧消息
    let processedMessageCount = 0;
    if (!input.useProcessMessages && !input.isRemoteReply && Array.isArray(input.freshMessages) && input.freshMessages.length > 0) {
      const startIdx = cursor.allMessages.length;
      cursor.allMessages.push(...input.freshMessages);
      cursor.lastMessageId = String(input.freshMessages[input.freshMessages.length - 1]?.id || "").trim();
      processedMessageCount = appendMessagesIncremental(cursor, input.freshMessages, startIdx).processed;
    }

    return {
      runs,
      activityItems: changed ? [...cursor.runningActivities] : cursor.runningActivities,
      lastAssistantText: cursor.lastAssistantText,
      processedEventCount: events.length,
      processedMessageCount,
      activitiesChanged: changed,
      needFullMessageRealign: false,
    };
  }

  // 非运行态：若刚从 running 切换过来，先清掉运行期游标与活动列表，按消息源对齐
  if (wasRunning) {
    cursor.runningActivities = [];
    cursor.pendingToolIndices.clear();
    cursor.lastEventCount = 0;
    cursor.lastRunId = primaryRun?.runId || cursor.lastRunId;
    if (!input.useProcessMessages && !input.isRemoteReply && input.requestedAfterMessageId !== "") {
      cursor.allMessages = [];
      cursor.extractedActivities = [];
      cursor.lastMessageId = "";
      cursor.lastAssistantText = "";
      cursor.phase = "uninitialized";
      return {
        runs,
        activityItems: [],
        lastAssistantText: "",
        processedEventCount: 0,
        processedMessageCount: 0,
        activitiesChanged: true,
        needFullMessageRealign: true,
      };
    }
  }

  let processedMessageCount = 0;
  let activitiesChanged = wasUninitialized || wasRunning;

  if (input.useProcessMessages) {
    const msgs = Array.isArray(input.freshMessages) ? input.freshMessages : [];
    cursor.allMessages = msgs;
    cursor.extractedActivities = [];
    cursor.lastAssistantText = "";
    const res = appendMessagesIncremental(cursor, msgs, 0);
    processedMessageCount = res.processed;
    if (res.changed) activitiesChanged = true;
  } else if (input.isRemoteReply) {
    cursor.allMessages = [];
    cursor.extractedActivities = [];
    cursor.lastAssistantText = "";
  } else if (input.freshMessages !== null) {
    const msgs = input.freshMessages;
    if (input.requestedAfterMessageId === "") {
      cursor.allMessages = [...msgs];
      cursor.extractedActivities = [];
      cursor.lastAssistantText = "";
      const res = appendMessagesIncremental(cursor, msgs, 0);
      processedMessageCount = res.processed;
      if (res.changed) activitiesChanged = true;
    } else if (msgs.length > 0) {
      const startIdx = cursor.allMessages.length;
      cursor.allMessages.push(...msgs);
      const res = appendMessagesIncremental(cursor, msgs, startIdx);
      processedMessageCount = res.processed;
      if (res.changed) activitiesChanged = true;
    }
    if (msgs.length > 0) {
      cursor.lastMessageId = String(msgs[msgs.length - 1]?.id || "").trim();
    }
  }

  cursor.phase = "completed_aligned";
  return {
    runs,
    activityItems: activitiesChanged ? [...cursor.extractedActivities] : cursor.extractedActivities,
    lastAssistantText: cursor.lastAssistantText,
    processedEventCount: 0,
    processedMessageCount,
    activitiesChanged,
    needFullMessageRealign: false,
  };
}
