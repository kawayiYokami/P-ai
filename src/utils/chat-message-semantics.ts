import type {
  AssistantStreamBlock,
  AssistantStreamToolBlock,
  ChatActivityItem,
  ChatActivityStatus,
  ChatMentionTarget,
  ChatMessage,
  ChatMessageAudioEntry,
  ChatMessageImageEntry,
  MemeAnnotation,
  PlanMessageCard,
  WrapUpMessageCard,
  TaskTriggerMessageCard,
} from "../types/app";
import {
  extractMessageAttachmentFiles,
  extractMessageAudios,
  extractMessageImages,
  messageText,
} from "./chat-message";

type ToolHistoryView = "display" | "prompt";

export type AssistantBubbleSegment = {
  text: string;
  activityItems: ChatActivityItem[];
  toolCalls: Array<{ toolCallId?: string; name: string; argsText: string; status?: "doing" | "done" }>;
  activityReasoningCharCount: number;
  activityToolCountsByName: Record<string, number>;
  activityRunning: boolean;
  activityStatus: ChatActivityStatus;
  usageTuples: number[][];
};

export type NormalizedToolCall = {
  invocationId: string;
  providerCallId?: string;
  toolType: string;
  toolName: string;
  argumentsText: string;
  argumentsValue: unknown;
};

export type NormalizedToolHistoryEvent = {
  role: "assistant" | "tool";
  text: string;
  reasoningContent?: string;
  toolCalls: NormalizedToolCall[];
  toolCallId?: string;
  metadata?: Record<string, unknown>;
  contentOmitted?: boolean;
  usage?: number[];
};

function textPartReasoning(part: ChatMessage["parts"][number]): string {
  if (!part || part.type !== "text") return "";
  const textPart = part as Extract<ChatMessage["parts"][number], { type: "text" }> & {
    reasoning_content?: string;
  };
  return String(textPart.reasoningContent || textPart.reasoning_content || "").trim();
}

function optionalNonNegativeInteger(value: unknown): number | undefined {
  const parsed = typeof value === "number" ? value : Number(value);
  if (!Number.isFinite(parsed) || parsed < 0) return undefined;
  return Math.floor(parsed);
}

function assistantStreamBlockReasoningCharCount(block: AssistantStreamBlock): number {
  return optionalNonNegativeInteger(block.reasoningCharCount) ?? String(block.reasoning || "").length;
}

export type ChatMessageDisplayProjection = {
  speakerAgentId?: string;
  mentions: ChatMentionTarget[];
  text: string;
  images: ChatMessageImageEntry[];
  audios: ChatMessageAudioEntry[];
  attachmentFiles: Array<{ fileName: string; path: string; mime?: string }>;
  taskTrigger?: TaskTriggerMessageCard;
  planCard?: PlanMessageCard;
  wrapUpCard?: WrapUpMessageCard;
  chapterMarks?: import("../types/app").ConversationChapterMark[];
  remoteImOrigin?: {
    senderName: string;
    remoteContactName?: string;
    remoteContactType: string;
    channelId: string;
    contactId: string;
  };
  toolCallCount: number;
  lastToolName: string;
  toolCalls: Array<{ name: string; argsText: string }>;
  activityItems: ChatActivityItem[];
  activityReasoningCharCount: number;
  activityToolCountsByName: Record<string, number>;
  activityRunning: boolean;
  activityStatus: ChatActivityStatus;
};

export type TaskTriggerDisplayLabels = {
  goal: string;
  todo: string;
};

function sanitizeStoredToolHistoryEvents(
  events: ChatMessage["toolCall"],
): Array<Record<string, unknown>> {
  if (!Array.isArray(events) || events.length === 0) return [];
  const sanitized: Array<Record<string, unknown>> = [];
  let pendingAssistant:
    | {
        event: Record<string, unknown>;
        allowedIds: string[];
        matchedIds: string[];
        outputIndex: number | null;
        legacyWithoutIds: boolean;
      }
    | null = null;
  const toolCallIdsFromAssistant = (event: Record<string, unknown>): string[] => {
    const calls = Array.isArray(event.tool_calls) ? event.tool_calls : [];
    return calls.flatMap((rawCall) => {
      if (!rawCall || typeof rawCall !== "object") return [];
      const call = rawCall as Record<string, unknown>;
      return ["id", "call_id"]
        .map((key) => String(call[key] || "").trim())
        .filter(Boolean);
    });
  };
  const assistantWithMatchedToolCalls = (
    event: Record<string, unknown>,
    matchedIds: string[],
  ): Record<string, unknown> => {
    const calls = Array.isArray(event.tool_calls) ? event.tool_calls : [];
    return {
      ...event,
      tool_calls: calls.filter((rawCall) => {
        if (!rawCall || typeof rawCall !== "object") return false;
        const call = rawCall as Record<string, unknown>;
        return ["id", "call_id"].some((key) => matchedIds.includes(String(call[key] || "").trim()));
      }),
    };
  };
  for (const raw of events) {
    if (!raw || typeof raw !== "object") continue;
    const event = raw as Record<string, unknown>;
    const role = String(event.role || "").trim().toLowerCase();
    if (role === "assistant") {
      const calls = Array.isArray(event.tool_calls) ? event.tool_calls : [];
      const hasToolCalls = calls.length > 0;
      const allowedIds = toolCallIdsFromAssistant(event);
      if (hasToolCalls) {
        pendingAssistant = {
          event,
          allowedIds,
          matchedIds: [],
          outputIndex: null,
          legacyWithoutIds: allowedIds.length === 0,
        };
      } else {
        pendingAssistant = null;
        sanitized.push(event);
      }
      continue;
    }
    if (role === "tool") {
      const toolEventCallId = String(event.tool_call_id || "").trim();
      // 同一 tool_call_id 可能先有预写占位、后有真实结果：后者替换已输出的那条。
      if (toolEventCallId) {
        let duplicatedIndex = -1;
        for (let index = sanitized.length - 1; index >= 0; index -= 1) {
          const existing = sanitized[index];
          if (
            String(existing.role || "").trim().toLowerCase() === "tool" &&
            String(existing.tool_call_id || "").trim() === toolEventCallId
          ) {
            duplicatedIndex = index;
            break;
          }
        }
        if (duplicatedIndex >= 0) {
          sanitized[duplicatedIndex] = event;
          continue;
        }
      }
      if (pendingAssistant) {
        const toolCallId = String(event.tool_call_id || "").trim();
        const matchedIndex = pendingAssistant.allowedIds.indexOf(toolCallId);
        const legacyWithoutIds = pendingAssistant.legacyWithoutIds && pendingAssistant.outputIndex === null;
        if (legacyWithoutIds || matchedIndex >= 0) {
          if (!pendingAssistant.matchedIds.includes(toolCallId)) {
            pendingAssistant.matchedIds.push(toolCallId);
          }
          const assistantEvent = pendingAssistant.legacyWithoutIds
            ? pendingAssistant.event
            : assistantWithMatchedToolCalls(pendingAssistant.event, pendingAssistant.matchedIds);
          if (pendingAssistant.outputIndex === null) {
            pendingAssistant.outputIndex = sanitized.length;
            sanitized.push(assistantEvent);
          } else {
            sanitized[pendingAssistant.outputIndex] = assistantEvent;
          }
          sanitized.push(event);
          if (matchedIndex >= 0) {
            pendingAssistant.allowedIds.splice(matchedIndex, 1);
            if (pendingAssistant.allowedIds.length === 0) pendingAssistant = null;
          } else {
            pendingAssistant = null;
          }
        }
      }
      continue;
    }
    pendingAssistant = null;
    sanitized.push(event);
  }
  return sanitized;
}

// 空参数判定：无参数的调用在协议里既可能缺字段，也可能是 "{}" / {} / []，
// 三种形态对用户都是「没有参数」，归一成空串，避免界面吐出裸的 {}。
function isEmptyToolCallArgsValue(value: unknown): boolean {
  if (value === null || value === undefined) return true;
  if (Array.isArray(value)) return value.length === 0;
  if (typeof value === "object") return Object.keys(value as Record<string, unknown>).length === 0;
  return false;
}

function normalizeToolCallArguments(raw: unknown): { argumentsText: string; argumentsValue: unknown } {
  if (typeof raw === "string") {
    const text = raw.trim();
    if (!text) return { argumentsText: "", argumentsValue: {} };
    try {
      const parsed = JSON.parse(text) as unknown;
      return {
        argumentsText: isEmptyToolCallArgsValue(parsed) ? "" : text,
        argumentsValue: parsed,
      };
    } catch {
      return { argumentsText: text, argumentsValue: text };
    }
  }
  if (raw === null || raw === undefined) {
    return { argumentsText: "", argumentsValue: {} };
  }
  try {
    return {
      argumentsText: isEmptyToolCallArgsValue(raw) ? "" : JSON.stringify(raw),
      argumentsValue: raw,
    };
  } catch {
    return {
      argumentsText: String(raw),
      argumentsValue: raw,
    };
  }
}

export function normalizeMessageToolHistoryEvents(
  message: ChatMessage,
  view: ToolHistoryView = "display",
): NormalizedToolHistoryEvent[] {
  const sourceEvents =
    view === "prompt"
      ? sanitizeStoredToolHistoryEvents(message.toolCall)
      : Array.isArray(message.toolCall)
        ? (message.toolCall as Array<Record<string, unknown>>)
        : [];
  const normalized: NormalizedToolHistoryEvent[] = [];
  for (const event of sourceEvents) {
    const role = String(event.role || "").trim().toLowerCase();
    if (role === "assistant") {
      const calls = Array.isArray(event.tool_calls) ? event.tool_calls : [];
      if (view === "prompt" && calls.length === 0) continue;
      normalized.push({
        role: "assistant",
        text: typeof event.content === "string" ? event.content : "",
        reasoningContent: typeof event.reasoning_content === "string" ? event.reasoning_content : undefined,
        toolCalls: calls
          .map((raw) => {
            const call = raw as Record<string, unknown>;
            const func = (call.function || {}) as Record<string, unknown>;
            const { argumentsText, argumentsValue } = normalizeToolCallArguments(func.arguments);
            return {
              invocationId: String(call.id || "").trim(),
              providerCallId: String(call.call_id || "").trim() || undefined,
              toolType: String(call.type || "function").trim() || "function",
              toolName: String(func.name || "").trim() || "unknown",
              argumentsText,
              argumentsValue,
            } satisfies NormalizedToolCall;
          }),
        usage: Array.isArray(event.u) ? (event.u as number[]) : undefined,
      });
      continue;
    }
    if (role === "tool") {
      normalized.push({
        role: "tool",
        text: typeof event.content === "string" ? event.content : "",
        toolCalls: [],
        toolCallId: String(event.tool_call_id || "").trim() || undefined,
        metadata: event.metadata && typeof event.metadata === "object"
          ? event.metadata as Record<string, unknown>
          : undefined,
        contentOmitted: event.contentOmitted === true ? true : undefined,
      });
    }
  }
  return normalized;
}

export function summarizeToolActivityForDisplay(
  message: ChatMessage,
): { count: number; lastToolName: string; calls: Array<{ name: string; argsText: string }> } {
  const calls = normalizeMessageToolHistoryEvents(message, "display")
    .flatMap((event) => event.role === "assistant" ? event.toolCalls : [])
    .filter((call) => !!call.toolName);
  return {
    count: calls.length,
    lastToolName: calls.length > 0 ? calls[calls.length - 1].toolName : "",
    calls: calls.map((call) => ({ name: call.toolName, argsText: call.argumentsText })),
  };
}

function assistantEventDisplayText(event: NormalizedToolHistoryEvent): string {
  return stripToolcallMarkers(String(event.text || ""));
}

export function stripToolcallMarkers(text: string): string {
  return String(text || "").replace(/\s*\[toolcall:[^\]\n]+\]/g, "").trim();
}

function stripToolcallMarkersPreserveWhitespace(text: string): string {
  const raw = String(text || "");
  if (!raw.includes("[toolcall:")) return raw;
  return raw.replace(/[ \t]*\[toolcall:[^\]\n]+\]/g, "");
}

function stripPreviewFoldTags(text: string): string {
  return text
    .replace(/<\/?(?:details|summary)\b[^>]*>/gi, " ")
    // 摘要被截断时可能停在标签中段：<details、<summary class="x、</summ、</details
    .replace(
      /<\/?(?:details(?:\s[^>]*)?|summary(?:\s[^>]*)?|d(?:e(?:t(?:a(?:i(?:l)?)?)?)?)?|s(?:u(?:m(?:m(?:a(?:r)?)?)?)?)?)$/i,
      " ",
    )
    .trim();
}

/**
 * 折叠消息（<details><summary>…</summary>…</details>）在正文里默认只露出 summary，
 * 摘要预览优先解析 summary 文本；预览可能截断在标签之间，因此未闭合的 details
 * 也按「从开标签到文末」只保留 summary，没有 summary 时再退回去掉标签后的正文。
 */
export function resolvePreviewFoldText(text: string): string {
  const raw = String(text || "");
  if (!raw) return "";
  const summaryFromInner = (inner: string): string => {
    const sm = inner.match(/<summary\b[^>]*>([\s\S]*?)(?:<\/summary\s*>|$)/i);
    if (sm) return stripPreviewFoldTags(sm[1]);
    return stripPreviewFoldTags(inner);
  };
  return raw
    // 完整折叠块：只保留 summary 文本，丢掉折叠正文
    .replace(/<details\b[^>]*>([\s\S]*?)<\/details\s*>/gi, (_match, inner: string) => (
      ` ${summaryFromInner(String(inner || ""))} `
    ))
    // 预览/原文截断导致 details 未闭合：从开标签到文末按折叠块处理
    .replace(/<details\b[^>]*>([\s\S]*)$/i, (_match, inner: string) => (
      ` ${summaryFromInner(String(inner || ""))} `
    ))
    // 预览截断在 details 开标签本身（如 <details / <details open）
    .replace(
      /<details(?:\s[^>]*)?$|<details\b[^>]*$/i,
      " ",
    )
    // 零散 summary 标签或无 details 包裹的情况：保留其中文字
    .replace(/<summary\b[^>]*>([\s\S]*?)(?:<\/summary\s*>|$)/gi, (_match, inner: string) => (
      ` ${stripPreviewFoldTags(String(inner || ""))} `
    ))
    .replace(/<\/?(?:details|summary)\b[^>]*>/gi, " ")
    .replace(
      /<\/?(?:details(?:\s[^>]*)?|summary(?:\s[^>]*)?|d(?:e(?:t(?:a(?:i(?:l)?)?)?)?)?|s(?:u(?:m(?:m(?:a(?:r)?)?)?)?)?)$/i,
      " ",
    )
    .trim();
}

/**
 * 把摘要文本整理成单行行内 Markdown：解析折叠 summary、去掉块级标记与链接语法、
 * 压掉换行与多余空白，但保留粗体/斜体/行内代码/删除线交给 InlineMarkdownText 渲染。
 */
export function normalizePreviewInlineMarkdown(text: string): string {
  return resolvePreviewFoldText(stripToolcallMarkers(text))
    // 围栏代码标记：只去围栏本身，保留内部文本
    .replace(/^\s*(?:```|~~~)[^\n]*$/gm, "")
    .replace(/```|~~~/g, "")
    // 图片 / 链接：只保留可见文字
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    // 行首标记：标题 / 引用 / 列表 / 水平线
    .replace(/^\s{0,3}#{1,6}\s+/gm, "")
    .replace(/\s+#{1,6}\s*$/gm, "")
    .replace(/^\s{0,3}>\s?/gm, "")
    .replace(/^\s{0,3}[-*+]\s+/gm, "")
    .replace(/^\s{0,3}\d+\.\s+/gm, "")
    .replace(/^\s{0,3}(?:[-*_]\s*){3,}$/gm, "")
    .replace(/\s+/g, " ")
    .trim();
}

/**
 * 会话列表摘要预览用的 markdown 去样式：把常见标记剥成纯文本，
 * 避免反引号、星号、井号等原样露在单行摘要里。
 * 只处理成对标记与行首标记；单下划线斜体不处理，否则会误伤 snake_case 标识符。
 */
export function stripPreviewMarkdown(text: string): string {
  return normalizePreviewInlineMarkdown(text)
    // 行内代码
    .replace(/`+([^`]*)`+/g, "$1")
    // 加粗（** / __）
    .replace(/(\*\*|__)(?=\S)([\s\S]*?\S)\1/g, "$2")
    // 删除线
    .replace(/~~(?=\S)([\s\S]*?\S)~~/g, "$1")
    // 斜体星号：不做防误伤判断，算式里的 `2*3...*5` 会被一起吃掉落为 `2 3...5`
    .replace(/\*([^*\n]+)\*/g, "$1")
    .replace(/\s+/g, " ")
    .trim();
}

function chatActivityStats(
  items: ChatActivityItem[],
  running: boolean,
  status?: ChatActivityStatus,
): {
  activityReasoningCharCount: number;
  activityToolCountsByName: Record<string, number>;
  activityRunning: boolean;
  activityStatus: ChatActivityStatus;
} {
  const activityToolCountsByName: Record<string, number> = {};
  let activityReasoningCharCount = 0;
  for (const item of items) {
    if (item.kind === "reasoning") {
      activityReasoningCharCount += String(item.text || "").length;
      continue;
    }
    if (item.kind === "content") {
      continue;
    }
    const name = String(item.name || "").trim() || "unknown";
    activityToolCountsByName[name] = (activityToolCountsByName[name] || 0) + 1;
  }
  return {
    activityReasoningCharCount,
    activityToolCountsByName,
    activityRunning: running,
    activityStatus: status || (items.length > 0 ? "complete" : "idle"),
  };
}

function findAdjacentToolResult(
  events: NormalizedToolHistoryEvent[],
  assistantIndex: number,
  invocationId: string,
): NormalizedToolHistoryEvent | undefined {
  let matched: NormalizedToolHistoryEvent | undefined;
  for (let index = assistantIndex + 1; index < events.length; index += 1) {
    const event = events[index];
    if (event.role === "assistant") break;
    if (event.role !== "tool") continue;
    if (!invocationId) {
      // 旧协议没有调用 id，无法判断哪条是后到结果，保持取第一条。
      return event;
    }
    // 同一个 tool_call_id 可能先有预写占位、后有真实结果：取最后一条。
    if (!event.toolCallId || event.toolCallId === invocationId) {
      matched = event;
    }
  }
  return matched;
}

export function projectChatActivityForDisplay(message: ChatMessage): {
  items: ChatActivityItem[];
  activityReasoningCharCount: number;
  activityToolCountsByName: Record<string, number>;
  activityRunning: boolean;
  activityStatus: ChatActivityStatus;
} {
  const messageItems = normalizeChatActivityItems(message.activityItems);
  if (messageItems.length > 0) {
    return {
      items: messageItems,
      ...chatActivityStats(messageItems, false),
    };
  }
  const canonicalBlocks = assistantContentBlocksFromMessage(message);
  if (canonicalBlocks.length > 0) {
    const items = streamBlocksToActivityItems(
      canonicalBlocks,
      Boolean((message.providerMeta as Record<string, unknown> | undefined)?._streaming),
    );
    return {
      items,
      ...chatActivityStats(items, Boolean((message.providerMeta as Record<string, unknown> | undefined)?._streaming)),
    };
  }
  const events = normalizeMessageToolHistoryEvents(message, "display");
  const items: ChatActivityItem[] = [];
  for (let eventIndex = 0; eventIndex < events.length; eventIndex += 1) {
    const event = events[eventIndex];
    if (event.role !== "assistant") continue;
    const thinkingText = String(event.reasoningContent || "").trim();
    if (thinkingText) {
      items.push({
        kind: "reasoning",
        id: `reasoning-${eventIndex}-${items.length}`,
        text: thinkingText,
      });
    }
    const bodyText = String(event.text || "").trim();
    if (bodyText) {
      items.push({
        kind: "content",
        id: `content-${eventIndex}-${items.length}`,
        text: assistantEventDisplayText(event),
      });
    }
    for (const call of event.toolCalls) {
      const result = findAdjacentToolResult(events, eventIndex, call.invocationId);
      items.push({
        kind: "tool",
        id: call.invocationId || call.providerCallId || `tool-${eventIndex}-${items.length}`,
        toolCallId: call.invocationId || undefined,
        name: call.toolName,
        argsText: call.argumentsText,
        resultText: result ? result.text : undefined,
        contentOmitted: result?.contentOmitted,
        status: "done",
      });
    }
  }
  const finalReasoning = Array.isArray(message.parts)
    ? message.parts
      .filter((part): part is Extract<ChatMessage["parts"][number], { type: "text" }> => part?.type === "text")
      .map((part) => textPartReasoning(part))
      .filter(Boolean)
      .join("\n")
    : "";
  if (finalReasoning) {
    items.push({
      kind: "reasoning",
      id: `final-reasoning-${items.length}`,
      text: finalReasoning,
    });
  }
  return {
    items,
    ...chatActivityStats(items, false),
  };
}

export function normalizeChatActivityItems(rawItems: unknown): ChatActivityItem[] {
  if (!Array.isArray(rawItems)) return [];
  const items: ChatActivityItem[] = [];
  for (const [index, raw] of rawItems.entries()) {
    const item = raw && typeof raw === "object" ? raw as Record<string, unknown> : null;
    const kind = String(item?.kind || "").trim();
    if (kind === "reasoning") {
      const text = String(item?.text || "");
      if (!text.trim()) continue;
      items.push({
        kind: "reasoning",
        id: String(item?.id || "").trim() || `stream-reasoning-${index}`,
        text,
        running: !!item?.running,
      });
      continue;
    }
    if (kind === "content") {
      const text = String(item?.text || "");
      if (!text.trim()) continue;
      items.push({
        kind: "content",
        id: String(item?.id || "").trim() || `stream-content-${index}`,
        text,
        running: !!item?.running,
      });
      continue;
    }
    if (kind === "tool") {
      const name = String(item?.name || "").trim();
      if (!name) continue;
      const toolCallId = String(item?.toolCallId || "").trim();
      items.push({
        kind: "tool",
        id: String(item?.id || "").trim() || toolCallId || `stream-tool-${index}`,
        toolCallId: toolCallId || undefined,
        name,
        argsText: String(item?.argsText || ""),
        resultText: typeof item?.resultText === "string" ? item.resultText : undefined,
        contentOmitted: item?.contentOmitted === true ? true : undefined,
        status: String(item?.status || "") === "doing" ? "doing" : "done",
      });
    }
  }
  return items;
}

function normalizeAssistantStreamToolBlocks(rawTools: unknown): AssistantStreamToolBlock[] {
  if (!Array.isArray(rawTools)) return [];
  const tools: AssistantStreamToolBlock[] = [];
  for (const raw of rawTools) {
    const item = raw && typeof raw === "object" ? raw as Record<string, unknown> : null;
    const toolCallId = String(item?.toolCallId || item?.tool_call_id || "").trim();
    const name = String(item?.name || item?.toolName || item?.tool_name || "").trim();
    if (!toolCallId || !name) continue;
    const status = String(item?.status || "").trim();
    tools.push({
      toolCallId,
      name,
      argsText: String(item?.argsText || item?.args_text || item?.toolArgs || item?.tool_args || ""),
      resultText: typeof item?.resultText === "string"
        ? item.resultText
        : typeof item?.result_text === "string"
          ? item.result_text
          : undefined,
      resultMetadata: item?.resultMetadata && typeof item.resultMetadata === "object"
        ? item.resultMetadata as Record<string, unknown>
        : item?.result_metadata && typeof item.result_metadata === "object"
          ? item.result_metadata as Record<string, unknown>
          : undefined,
      contentOmitted: item?.contentOmitted === true || item?.content_omitted === true ? true : undefined,
      status: status === "doing" || status === "running" ? "doing" : "done",
    });
  }
  return tools;
}

export function normalizeAssistantStreamBlocks(rawBlocks: unknown): AssistantStreamBlock[] {
  if (!Array.isArray(rawBlocks)) return [];
  const blocks: AssistantStreamBlock[] = [];
  for (const raw of rawBlocks) {
    const item = raw && typeof raw === "object" ? raw as Record<string, unknown> : null;
    if (!item) continue;
    const reasoning = String(item.reasoning || item.reasoningText || item.reasoning_text || "");
    const reasoningCharCount = optionalNonNegativeInteger(
      item.reasoningCharCount ?? item.reasoning_char_count,
    ) ?? reasoning.length;
    const text = String(item.text || "");
    const tools = normalizeAssistantStreamToolBlocks(item.tools);
    if (!reasoning.trim() && !text.trim() && tools.length === 0) continue;
    blocks.push({
      reasoning,
      reasoningCharCount,
      text,
      tools,
      pendingTextBreak: item.pendingTextBreak === true || item.pending_text_break === true,
    });
  }
  return blocks;
}

export function assistantContentBlocksFromMessage(message: unknown): AssistantStreamBlock[] {
  const value = message && typeof message === "object" ? message as Record<string, unknown> : {};
  return normalizeAssistantStreamBlocks(value.contentBlocks);
}

export function assistantTextFromStreamBlocks(rawBlocks: unknown): string {
  return normalizeAssistantStreamBlocks(rawBlocks)
    .map((block) => stripToolcallMarkersPreserveWhitespace(String(block.text || "")))
    .filter((text) => text.trim().length > 0)
    .join("\n\n");
}

export function assistantStreamBlocksFromMessageForDisplay(
  message: ChatMessage,
  fallbackText = "",
): AssistantStreamBlock[] {
  const events = normalizeMessageToolHistoryEvents(message, "display");
  const blocks: AssistantStreamBlock[] = [];
  for (let eventIndex = 0; eventIndex < events.length; eventIndex += 1) {
    const event = events[eventIndex];
    if (event.role !== "assistant") continue;
    const tools = event.toolCalls.map((call) => {
      const result = findAdjacentToolResult(events, eventIndex, call.invocationId);
      return {
        toolCallId: call.invocationId || call.providerCallId || "",
        name: call.toolName,
        argsText: call.argumentsText,
        resultText: result ? result.text : undefined,
        resultMetadata: result?.metadata,
        status: "done" as const,
      };
    }).filter((tool) => !!tool.toolCallId && !!tool.name);
    const block: AssistantStreamBlock = {
      reasoning: String(event.reasoningContent || ""),
      text: assistantEventDisplayText(event),
      tools,
    };
    if (block.reasoning?.trim() || block.text?.trim() || tools.length > 0) {
      blocks.push(block);
    }
  }

  const normalized = normalizeAssistantStreamBlocks(blocks);
  const text = String(fallbackText || "");
  const finalReasoning = Array.isArray(message.parts)
    ? message.parts
      .filter((part): part is Extract<ChatMessage["parts"][number], { type: "text" }> => part?.type === "text")
      .map((part) => textPartReasoning(part))
      .filter(Boolean)
      .join("\n")
    : "";
  if (!text.trim()) return normalized;
  if (normalized.length === 0) {
    return normalizeAssistantStreamBlocks([{ reasoning: finalReasoning, text }]);
  }
  if (normalized.some((block) => !!stripToolcallMarkers(block.text || ""))) {
    return normalized;
  }
  if (finalReasoning) {
    return normalizeAssistantStreamBlocks([...normalized, { reasoning: finalReasoning, text }]);
  }
  const lastIndex = normalized.length - 1;
  return normalizeAssistantStreamBlocks(normalized.map((block, index) =>
    index === lastIndex ? { ...block, text } : block
  ));
}

type BubbleTimelineStep =
  | { kind: "reasoning"; id: string; text: string; charCount: number; running: boolean }
  | {
    kind: "tool";
    id: string;
    toolCallId?: string;
    name: string;
    argsText: string;
    resultText?: string;
    resultMetadata?: Record<string, unknown>;
    contentOmitted?: boolean;
    status: "doing" | "done";
  }
  | { kind: "body"; text: string }
  | { kind: "usage"; usage: number[] };

function buildBubbleSegmentFromSteps(
  text: string,
  activityItems: ChatActivityItem[],
  reasoningCharCount: number,
  isRunningSegment: boolean,
  usageTuples: number[][],
): AssistantBubbleSegment {
  const toolCalls: AssistantBubbleSegment["toolCalls"] = [];
  const activityToolCountsByName: Record<string, number> = {};
  for (const item of activityItems) {
    if (item.kind !== "tool") continue;
    toolCalls.push({
      toolCallId: item.toolCallId,
      name: item.name,
      argsText: item.argsText,
      status: item.status,
    });
    const name = String(item.name || "").trim() || "unknown";
    activityToolCountsByName[name] = (activityToolCountsByName[name] || 0) + 1;
  }
  const hasDoingTool = toolCalls.some((call) => call.status === "doing");
  const hasReasoning = reasoningCharCount > 0
    || activityItems.some((item) => item.kind === "reasoning" && !!String(item.text || "").trim());
  const hasBody = !!String(text || "").trim();
  const activityStatus: ChatActivityStatus = hasDoingTool
    ? "running_tool"
    : isRunningSegment
      ? (hasReasoning ? "thinking" : hasBody ? "thinking" : "requesting")
      : (activityItems.length > 0 ? "complete" : "idle");
  return {
    text,
    activityItems: isRunningSegment
      ? activityItems
      : activityItems.map((item) => (item.kind === "reasoning" && item.running ? { ...item, running: false } : item)),
    toolCalls,
    activityReasoningCharCount: reasoningCharCount,
    activityToolCountsByName,
    activityRunning: isRunningSegment,
    activityStatus,
    usageTuples,
  };
}

const NON_SPLITTING_CARD_TOOL_NAMES = new Set(["wrap_up", "plan"]);

function isNonSplittingCardTool(name: string): boolean {
  return NON_SPLITTING_CARD_TOOL_NAMES.has(String(name || "").trim().toLowerCase());
}

function groupTimelineStepsIntoBubbleSegments(
  steps: BubbleTimelineStep[],
  isStreaming: boolean,
): AssistantBubbleSegment[] {
  const rawSegments: Array<{
    text: string;
    activityItems: ChatActivityItem[];
    reasoningCharCount: number;
    usageTuples: number[][];
  }> = [];
  let pendingActivity: ChatActivityItem[] = [];
  let pendingReasoningChars = 0;
  let pendingUsage: number[][] = [];
  let mergeNextBodyIntoLastSegment = false;

  for (const step of steps) {
    if (step.kind === "usage") {
      if (mergeNextBodyIntoLastSegment && rawSegments.length > 0 && pendingActivity.length === 0) {
        rawSegments[rawSegments.length - 1].usageTuples.push(step.usage);
      } else {
        pendingUsage.push(step.usage);
      }
      continue;
    }
    if (step.kind === "reasoning") {
      const reasoningItem: ChatActivityItem = {
        kind: "reasoning",
        id: step.id,
        text: step.text,
        running: step.running,
      };
      if (mergeNextBodyIntoLastSegment && rawSegments.length > 0) {
        const last = rawSegments[rawSegments.length - 1];
        last.activityItems.push(reasoningItem);
        last.reasoningCharCount += step.charCount;
      } else {
        pendingActivity.push(reasoningItem);
        pendingReasoningChars += step.charCount;
      }
      continue;
    }
    if (step.kind === "tool") {
      const toolItem: ChatActivityItem = {
        kind: "tool",
        id: step.id,
        toolCallId: step.toolCallId,
        name: step.name,
        argsText: step.argsText,
        resultText: step.resultText,
        resultMetadata: step.resultMetadata,
        contentOmitted: step.contentOmitted,
        status: step.status,
      };
      // 卡片型收尾/计划工具只向当前消息挂卡片，不拆开已有的正文气泡
      if (isNonSplittingCardTool(step.name) && rawSegments.length > 0 && pendingActivity.length === 0) {
        rawSegments[rawSegments.length - 1].activityItems.push(toolItem);
        mergeNextBodyIntoLastSegment = true;
        continue;
      }
      mergeNextBodyIntoLastSegment = false;
      pendingActivity.push(toolItem);
      continue;
    }
    if (mergeNextBodyIntoLastSegment && rawSegments.length > 0 && pendingActivity.length === 0) {
      const last = rawSegments[rawSegments.length - 1];
      last.text = last.text && step.text ? `${last.text}\n\n${step.text}` : (last.text || step.text);
      if (pendingUsage.length > 0) {
        last.usageTuples.push(...pendingUsage);
        pendingUsage = [];
      }
      mergeNextBodyIntoLastSegment = false;
      continue;
    }
    mergeNextBodyIntoLastSegment = false;
    rawSegments.push({
      text: step.text,
      activityItems: pendingActivity,
      reasoningCharCount: pendingReasoningChars,
      usageTuples: pendingUsage,
    });
    pendingActivity = [];
    pendingReasoningChars = 0;
    pendingUsage = [];
  }

  // 无正文残余（例如调度停在工具执行中或尚未产出新正文）：保留为独立可见气泡
  if (pendingActivity.length > 0) {
    rawSegments.push({
      text: "",
      activityItems: pendingActivity,
      reasoningCharCount: pendingReasoningChars,
      usageTuples: pendingUsage,
    });
  } else if (pendingUsage.length > 0 && rawSegments.length > 0) {
    rawSegments[rawSegments.length - 1].usageTuples.push(...pendingUsage);
  }

  const lastIndex = rawSegments.length - 1;
  return rawSegments.map((seg, index) => buildBubbleSegmentFromSteps(
    seg.text,
    seg.activityItems,
    seg.reasoningCharCount,
    isStreaming && index === lastIndex,
    seg.usageTuples,
  ));
}

function messageBodyUsageTuple(message?: ChatMessage): number[] | undefined {
  const meta = (message?.providerMeta || {}) as Record<string, unknown>;
  return Array.isArray(meta.u) ? (meta.u as number[]) : undefined;
}

function timelineStepsFromStreamBlocks(
  rawBlocks: AssistantStreamBlock[],
  isStreaming: boolean,
  message?: ChatMessage,
): BubbleTimelineStep[] {
  const events = message ? normalizeMessageToolHistoryEvents(message, "display") : [];
  const eventByToolCallId = new Map<string, { eventIndex: number; event: NormalizedToolHistoryEvent }>();
  for (let eventIndex = 0; eventIndex < events.length; eventIndex += 1) {
    const event = events[eventIndex];
    if (event.role !== "assistant") continue;
    for (const call of event.toolCalls) {
      const id = String(call.invocationId || call.providerCallId || "").trim();
      if (id && !eventByToolCallId.has(id)) {
        eventByToolCallId.set(id, { eventIndex, event });
      }
    }
  }
  const consumedEventIndexes = new Set<number>();

  const steps: BubbleTimelineStep[] = [];
  for (const [blockIndex, block] of rawBlocks.entries()) {
    const reasoning = String(block.reasoning || "");
    const reasoningChars = assistantStreamBlockReasoningCharCount(block);
    if (reasoning.trim() || reasoningChars > 0) {
      steps.push({
        kind: "reasoning",
        id: `stream-block-${blockIndex}-reasoning`,
        text: reasoning,
        charCount: reasoningChars,
        running: isStreaming,
      });
    }
    const matchingEvents: Array<{ eventIndex: number; event: NormalizedToolHistoryEvent }> = [];
    const seenInBlock = new Set<number>();
    for (const tool of block.tools || []) {
      const toolId = String(tool.toolCallId || "").trim();
      if (!toolId) continue;
      const entry = eventByToolCallId.get(toolId);
      if (!entry || consumedEventIndexes.has(entry.eventIndex) || seenInBlock.has(entry.eventIndex)) {
        continue;
      }
      seenInBlock.add(entry.eventIndex);
      matchingEvents.push(entry);
    }

    const cleanText = stripToolcallMarkersPreserveWhitespace(String(block.text || ""));
    const hasBody = !!cleanText.trim();
    if (hasBody) {
      for (const entry of matchingEvents) {
        if (!entry.event.usage || !stripToolcallMarkers(String(entry.event.text || ""))) continue;
        steps.push({ kind: "usage", usage: entry.event.usage });
        consumedEventIndexes.add(entry.eventIndex);
      }
      steps.push({
        kind: "body",
        text: cleanText,
      });
    }
    for (const entry of matchingEvents) {
      if (consumedEventIndexes.has(entry.eventIndex) || !entry.event.usage) continue;
      steps.push({ kind: "usage", usage: entry.event.usage });
      consumedEventIndexes.add(entry.eventIndex);
    }
    for (const [toolIndex, tool] of (block.tools || []).entries()) {
      steps.push({
        kind: "tool",
        id: tool.toolCallId || `stream-block-${blockIndex}-tool-${toolIndex}`,
        toolCallId: tool.toolCallId || undefined,
        name: tool.name,
        argsText: tool.argsText || "",
        resultText: tool.resultText,
        resultMetadata: tool.resultMetadata,
        contentOmitted: tool.contentOmitted,
        status: tool.status === "doing" ? "doing" : "done",
      });
    }
  }
  for (let eventIndex = 0; eventIndex < events.length; eventIndex += 1) {
    const event = events[eventIndex];
    if (event.role !== "assistant" || consumedEventIndexes.has(eventIndex) || !event.usage) continue;
    steps.push({ kind: "usage", usage: event.usage });
    consumedEventIndexes.add(eventIndex);
  }
  const bodyUsage = messageBodyUsageTuple(message);
  if (bodyUsage) {
    steps.push({ kind: "usage", usage: bodyUsage });
  }
  return steps;
}

function timelineStepsFromPersistedMessage(message: ChatMessage): BubbleTimelineStep[] {
  const events = normalizeMessageToolHistoryEvents(message, "display");
  const steps: BubbleTimelineStep[] = [];
  const eventBodyStepIndexes: number[] = [];
  const eventBodyTexts: string[] = [];

  for (let eventIndex = 0; eventIndex < events.length; eventIndex += 1) {
    const event = events[eventIndex];
    if (event.role !== "assistant") continue;
    const thinkingText = String(event.reasoningContent || "").trim();
    if (thinkingText) {
      steps.push({
        kind: "reasoning",
        id: `reasoning-${eventIndex}-${steps.length}`,
        text: thinkingText,
        charCount: thinkingText.length,
        running: false,
      });
    }
    const bodyText = stripToolcallMarkers(String(event.text || ""));
    if (bodyText) {
      if (event.usage) {
        steps.push({ kind: "usage", usage: event.usage });
      }
      eventBodyStepIndexes.push(steps.length);
      eventBodyTexts.push(bodyText);
      steps.push({
        kind: "body",
        text: bodyText,
      });
    } else if (event.usage) {
      steps.push({ kind: "usage", usage: event.usage });
    }
    for (const call of event.toolCalls) {
      const result = findAdjacentToolResult(events, eventIndex, call.invocationId);
      steps.push({
        kind: "tool",
        id: call.invocationId || call.providerCallId || `tool-${eventIndex}-${steps.length}`,
        toolCallId: call.invocationId || undefined,
        name: call.toolName,
        argsText: call.argumentsText,
        resultText: result ? result.text : undefined,
        resultMetadata: result?.metadata,
        contentOmitted: result?.contentOmitted,
        status: "done",
      });
    }
  }

  const finalReasoning = Array.isArray(message.parts)
    ? message.parts
      .filter((part): part is Extract<ChatMessage["parts"][number], { type: "text" }> => part?.type === "text")
      .map((part) => textPartReasoning(part))
      .filter(Boolean)
      .join("\n")
    : "";
  if (finalReasoning) {
    steps.push({
      kind: "reasoning",
      id: `final-reasoning-${steps.length}`,
      text: finalReasoning,
      charCount: finalReasoning.length,
      running: false,
    });
  }

  const finalText = stripToolcallMarkers(messageText(message));
  const bodyUsage = messageBodyUsageTuple(message);
  if (finalText) {
    const coveredByEvents = eventBodyTexts.length > 0 && (
      eventBodyTexts[eventBodyTexts.length - 1] === finalText
      || eventBodyTexts.every((body) => finalText.includes(body))
    );
    if (!coveredByEvents) {
      if (bodyUsage) {
        steps.push({ kind: "usage", usage: bodyUsage });
      }
      steps.push({
        kind: "body",
        text: finalText,
      });
    } else {
      if (eventBodyTexts.length === 1 && finalText.length > eventBodyTexts[0].length) {
        // 旧数据兼容：parts 已把工具前后的正文合为一段且比单条事件文本更完整
        const targetStep = steps[eventBodyStepIndexes[0]];
        if (targetStep && targetStep.kind === "body") {
          targetStep.text = finalText;
        }
      }
      if (bodyUsage) {
        steps.push({ kind: "usage", usage: bodyUsage });
      }
    }
  } else if (bodyUsage) {
    steps.push({ kind: "usage", usage: bodyUsage });
  }

  return steps;
}

/**
 * 统一投影入口：将一条聚合助理消息按「一气泡一正文」拆分为有序气泡段。
 * 流式路径（contentBlocks）与落盘/历史路径（toolCall + parts）走同一套分组规则，
 * 保证流式结束与刷新重载后的气泡结构完全一致。
 */
export function projectAssistantBubbleSegments(
  message: ChatMessage,
  options?: { isStreaming?: boolean },
): AssistantBubbleSegment[] {
  const isStreaming = Boolean(
    options?.isStreaming ?? (message.providerMeta as Record<string, unknown> | undefined)?._streaming,
  );
  const canonicalBlocks = assistantContentBlocksFromMessage(message);
  if (canonicalBlocks.length > 0) {
    return groupTimelineStepsIntoBubbleSegments(
      timelineStepsFromStreamBlocks(canonicalBlocks, isStreaming, message),
      isStreaming,
    );
  }
  return groupTimelineStepsIntoBubbleSegments(
    timelineStepsFromPersistedMessage(message),
    isStreaming,
  );
}

function mergedAssistantDisplayText(message: ChatMessage, fallbackText: string): string {
  const segments = projectAssistantBubbleSegments(message, { isStreaming: false })
    .map((segment) => stripToolcallMarkers(segment.text))
    .filter(Boolean);
  if (segments.length > 0) return segments.join("\n\n");
  return stripToolcallMarkers(fallbackText);
}

export function streamBlocksToActivityItems(rawBlocks: unknown, running = false): ChatActivityItem[] {
  const items: ChatActivityItem[] = [];
  for (const [blockIndex, block] of normalizeAssistantStreamBlocks(rawBlocks).entries()) {
    const reasoning = String(block.reasoning || "");
    if (reasoning.trim()) {
      items.push({
        kind: "reasoning",
        id: `stream-block-${blockIndex}-reasoning`,
        text: reasoning,
        running,
      });
    }
    const text = stripToolcallMarkers(String(block.text || ""));
    if (text) {
      items.push({
        kind: "content",
        id: `stream-block-${blockIndex}-content`,
        text,
        running,
      });
    }
    for (const [toolIndex, tool] of (block.tools || []).entries()) {
      items.push({
        kind: "tool",
        id: tool.toolCallId || `stream-block-${blockIndex}-tool-${toolIndex}`,
        toolCallId: tool.toolCallId || undefined,
        name: tool.name,
        argsText: tool.argsText || "",
        resultText: tool.resultText,
        resultMetadata: tool.resultMetadata,
        contentOmitted: tool.contentOmitted,
        status: tool.status === "doing" ? "doing" : "done",
      });
    }
  }
  return items;
}

function streamBlocksReasoningCharCount(blocks: AssistantStreamBlock[]): number {
  return blocks.reduce((total, block) => total + assistantStreamBlockReasoningCharCount(block), 0);
}

function streamBlocksToolCountsByName(blocks: AssistantStreamBlock[]): Record<string, number> {
  const counts: Record<string, number> = {};
  for (const block of blocks) {
    for (const tool of (block.tools || [])) {
      const name = String(tool.name || "").trim() || "unknown";
      counts[name] = (counts[name] || 0) + 1;
    }
  }
  return counts;
}

export function streamBlocksToActivitySummaryItems(rawBlocks: unknown, running = false): ChatActivityItem[] {
  const blocks = normalizeAssistantStreamBlocks(rawBlocks);
  const items: ChatActivityItem[] = [];
  for (const [blockIndex, block] of blocks.entries()) {
    if (String(block.reasoning || "").trim()) {
      items.push({
        kind: "reasoning",
        id: `stream-summary-${blockIndex}-reasoning`,
        text: "",
        running,
      });
    }
    if (String(block.text || "").trim()) {
      items.push({
        kind: "content",
        id: `stream-summary-${blockIndex}-content`,
        text: "",
        running,
      });
    }
    for (const [toolIndex, tool] of (block.tools || []).entries()) {
      items.push({
        kind: "tool",
        id: tool.toolCallId || `stream-summary-${blockIndex}-tool-${toolIndex}`,
        toolCallId: tool.toolCallId || undefined,
        name: tool.name,
        // 折叠标题只依赖 name；但同一批 summary item 也可能被明细层读取。
        // 参数保留在完整工具变量里，这里不再主动清空，避免圆点明细丢参。
        argsText: tool.argsText || "",
        status: tool.status === "doing" ? "doing" : "done",
      });
    }
  }
  return items;
}

export function streamBlocksActivitySignature(rawBlocks: unknown): string {
  function textSignature(text?: string): string {
    const input = String(text || "");
    let hash = 0x811c9dc5;
    for (let index = 0; index < input.length; index += 1) {
      hash ^= input.charCodeAt(index);
      hash = Math.imul(hash, 0x01000193);
    }
    return `${input.length}:${(hash >>> 0).toString(36)}`;
  }

  return normalizeAssistantStreamBlocks(rawBlocks)
    .map((block, blockIndex) => [
      `b:${blockIndex}`,
      `rlen:${assistantStreamBlockReasoningCharCount(block)}`,
      `tlen:${String(block.text || "").length}`,
      ...((block.tools || []).map((tool, toolIndex) => [
        `t:${toolIndex}`,
        String(tool.toolCallId || "").trim(),
        String(tool.name || "").trim(),
        String(tool.status || "").trim(),
        `a:${textSignature(tool.argsText)}`,
        `r:${textSignature(tool.resultText)}`,
      ].join(":"))),
    ].join("|"))
    .join("||");
}

export function streamBlocksToToolCalls(
  rawBlocks: unknown,
): Array<{ toolCallId?: string; name: string; argsText: string; status?: "doing" | "done" }> {
  return normalizeAssistantStreamBlocks(rawBlocks)
    .flatMap((block) => block.tools || [])
    .map((tool) => ({
      toolCallId: tool.toolCallId || undefined,
      name: tool.name,
      argsText: tool.argsText || "",
      status: tool.status === "doing" ? "doing" as const : "done" as const,
    }));
}

function copyAssistantStreamBlocksForAppend(rawBlocks: unknown): AssistantStreamBlock[] {
  const blocks = normalizeAssistantStreamBlocks(rawBlocks);
  return blocks.map((block) => ({
    ...block,
    tools: Array.isArray(block.tools) ? block.tools : [],
  }));
}

function cloneAssistantStreamBlocks(rawBlocks: unknown): AssistantStreamBlock[] {
  return normalizeAssistantStreamBlocks(rawBlocks).map((block) => ({
    reasoning: String(block.reasoning || ""),
    reasoningCharCount: assistantStreamBlockReasoningCharCount(block),
    text: String(block.text || ""),
    tools: (block.tools || []).map((tool) => ({ ...tool })),
    pendingTextBreak: block.pendingTextBreak === true,
  }));
}

function ensureAssistantStreamBlock(blocks: AssistantStreamBlock[]): AssistantStreamBlock {
  if (blocks.length === 0) {
    blocks.push({ reasoning: "", text: "", tools: [], pendingTextBreak: false });
  }
  const last = blocks[blocks.length - 1];
  if (!Array.isArray(last.tools)) last.tools = [];
  if (last.pendingTextBreak !== true) last.pendingTextBreak = false;
  return last;
}

export function appendReasoningDeltaToStreamBlocks(rawBlocks: unknown, delta: string): AssistantStreamBlock[] {
  const text = String(delta || "");
  const blocks = copyAssistantStreamBlocksForAppend(rawBlocks);
  if (!text) return blocks;
  const lastBlock = blocks[blocks.length - 1];
  if (lastBlock?.text?.trim() || (lastBlock?.tools || []).length > 0) {
    blocks.push({ reasoning: "", text: "", tools: [], pendingTextBreak: false });
  }
  const block = ensureAssistantStreamBlock(blocks);
  const previousReasoningCharCount = assistantStreamBlockReasoningCharCount(block);
  block.reasoning = `${String(block.reasoning || "")}${text}`;
  block.reasoningCharCount = previousReasoningCharCount + text.length;
  return blocks;
}

export function appendTextDeltaToStreamBlocks(rawBlocks: unknown, delta: string): AssistantStreamBlock[] {
  const text = String(delta || "");
  const blocks = copyAssistantStreamBlocksForAppend(rawBlocks);
  if (!text) return blocks;
  const block = ensureAssistantStreamBlock(blocks);
  const lastHasReasoning = !!String(block.reasoning || "").trim()
    || assistantStreamBlockReasoningCharCount(block) > 0;
  const needNewBlockForReasoning = lastHasReasoning && !String(block.text || "").trim()
    && (block.tools || []).length === 0;
  const needNewBlockForTools = (block.tools || []).length > 0;
  const needNewBlockForPendingBreak = !!block.pendingTextBreak && !!String(block.text || "").trim();
  if (needNewBlockForReasoning || needNewBlockForTools || needNewBlockForPendingBreak) {
    // 思维链块与正文块分离，工具块与后续正文块分离，确保按时间顺序拆分为独立气泡
    blocks.push({ reasoning: "", reasoningCharCount: 0, text: "", tools: [], pendingTextBreak: false });
  }
  const target = ensureAssistantStreamBlock(blocks);
  target.text = `${String(target.text || "")}${text}`;
  target.pendingTextBreak = false;
  return blocks;
}

export function applyAssistantToolEventToStreamBlocks(
  rawBlocks: unknown,
  rawMessage: unknown,
): AssistantStreamBlock[] {
  const blocks = cloneAssistantStreamBlocks(rawBlocks);
  const text = String(rawMessage || "").trim();
  if (!text) return normalizeAssistantStreamBlocks(blocks);
  let event: Record<string, unknown>;
  try {
    const parsed = JSON.parse(text);
    if (!parsed || typeof parsed !== "object") return normalizeAssistantStreamBlocks(blocks);
    event = parsed as Record<string, unknown>;
  } catch {
    return normalizeAssistantStreamBlocks(blocks);
  }
  const assistantText = stripToolcallMarkers(String(event.content || ""));
  const reasoning = String(event.reasoning_content || "").trim();
  const tools = (Array.isArray(event.tool_calls) ? event.tool_calls : [])
    .map((raw) => {
      const call = raw && typeof raw === "object" ? raw as Record<string, unknown> : null;
      const func = (call?.function && typeof call.function === "object")
        ? call.function as Record<string, unknown>
        : {};
      const toolCallId = String(call?.id || call?.call_id || "").trim();
      const name = String(func.name || "").trim();
      if (!toolCallId || !name) return null;
      const { argumentsText } = normalizeToolCallArguments(func.arguments);
      return {
        toolCallId,
        name,
        argsText: argumentsText,
        status: "doing" as const,
      };
    })
    .filter((tool): tool is { toolCallId: string; name: string; argsText: string; status: "doing" } => !!tool);
  if (!assistantText && !reasoning && tools.length === 0) return normalizeAssistantStreamBlocks(blocks);
  const lastBlock = blocks[blocks.length - 1];
  const lastTextTrimmed = stripToolcallMarkers(String(lastBlock?.text || ""));
  const duplicatesLastText = !!assistantText && lastTextTrimmed === assistantText;
  if (((assistantText && !duplicatesLastText) || reasoning) && lastTextTrimmed) {
    blocks.push({ reasoning: "", text: "", tools: [], pendingTextBreak: false });
  }
  const block = ensureAssistantStreamBlock(blocks);
  if (assistantText && !String(block.text || "").trim()) {
    block.text = assistantText;
  }
  if (reasoning && !String(block.reasoning || "").trim()) {
    block.reasoning = reasoning;
  }
  for (const tool of tools) {
    const existing = blocks
      .flatMap((item) => item.tools || [])
      .find((item) => String(item.toolCallId || "").trim() === tool.toolCallId);
    if (existing) {
      existing.name = tool.name;
      existing.argsText = tool.argsText || existing.argsText;
      existing.status = tool.status;
      continue;
    }
    block.tools = [...(block.tools || []), tool];
    block.pendingTextBreak = true;
  }
  return normalizeAssistantStreamBlocks(blocks);
}

export function applyAssistantToolResultToStreamBlocks(
  rawBlocks: unknown,
  rawMessage: unknown,
): AssistantStreamBlock[] {
  const blocks = cloneAssistantStreamBlocks(rawBlocks);
  const text = String(rawMessage || "").trim();
  if (!text) return normalizeAssistantStreamBlocks(blocks);
  let event: Record<string, unknown>;
  try {
    const parsed = JSON.parse(text);
    if (!parsed || typeof parsed !== "object") return normalizeAssistantStreamBlocks(blocks);
    event = parsed as Record<string, unknown>;
  } catch {
    return normalizeAssistantStreamBlocks(blocks);
  }
  if (String(event.role || "").trim() !== "tool") {
    return normalizeAssistantStreamBlocks(blocks);
  }
  const toolCallId = String(event.tool_call_id || "").trim();
  if (!toolCallId) return normalizeAssistantStreamBlocks(blocks);
  const resultText = typeof event.content === "string" ? event.content : String(event.content || "");
  const resultMetadata = event.metadata && typeof event.metadata === "object"
    ? event.metadata as Record<string, unknown>
    : undefined;
  const contentOmitted = event.contentOmitted === true ? true : undefined;
  for (let blockIndex = 0; blockIndex < blocks.length; blockIndex += 1) {
    const block = blocks[blockIndex];
    const tool = (block.tools || []).find((item) => String(item.toolCallId || "").trim() === toolCallId);
    if (!tool) continue;
    tool.resultText = resultText;
    tool.resultMetadata = resultMetadata;
    tool.contentOmitted = contentOmitted;
    tool.status = "done";
    block.pendingTextBreak = true;
    return normalizeAssistantStreamBlocks(blocks);
  }
  return normalizeAssistantStreamBlocks(blocks);
}

export function streamBlocksToToolHistoryEvents(rawBlocks: unknown): ChatMessage["toolCall"] {
  const events: NonNullable<ChatMessage["toolCall"]> = [];
  for (const block of normalizeAssistantStreamBlocks(rawBlocks)) {
    const tools = block.tools || [];
    const reasoning = String(block.reasoning || "").trim();
    if (!reasoning && tools.length === 0) continue;
    events.push({
      role: "assistant",
      content: String(block.text || "").trim() ? String(block.text || "") : null,
      reasoning_content: reasoning || undefined,
      tool_calls: tools.length > 0
        ? tools.map((tool) => ({
            id: tool.toolCallId,
            type: "function",
            function: {
              name: tool.name,
              arguments: tool.argsText || "{}",
            },
          }))
        : undefined,
    });
    for (const tool of tools) {
      if (tool.status === "doing" && !String(tool.resultText || "").trim()) continue;
      events.push({
        role: "tool",
        tool_call_id: tool.toolCallId,
        content: String(tool.resultText || ""),
        metadata: tool.resultMetadata,
      });
    }
  }
  return events.length > 0 ? events : undefined;
}

export function appendReasoningToStreamActivityItems(
  currentItems: ChatActivityItem[],
  delta: string,
): ChatActivityItem[] {
  const text = String(delta || "");
  if (!text) return normalizeChatActivityItems(currentItems);
  const items = normalizeChatActivityItems(currentItems);
  const last = items[items.length - 1];
  if (last?.kind === "reasoning") {
    return [
      ...items.slice(0, -1),
      {
        ...last,
        text: `${last.text}${text}`,
        running: true,
      },
    ];
  }
  return [
    ...items,
    {
      kind: "reasoning",
      id: `stream-reasoning-${items.length}`,
      text,
      running: true,
    },
  ];
}

export function projectStreamingChatActivityForDisplay(input: {
  toolCalls?: Array<{ toolCallId?: string; name: string; argsText: string; status?: "doing" | "done" }>;
  activityItems?: ChatActivityItem[];
  streamBlocks?: AssistantStreamBlock[];
  running?: boolean;
}): {
  items: ChatActivityItem[];
  activityReasoningCharCount: number;
  activityToolCountsByName: Record<string, number>;
  activityRunning: boolean;
  activityStatus: ChatActivityStatus;
} {
  const activityItems = normalizeChatActivityItems(input.activityItems);
  const normalizedBlocks = normalizeAssistantStreamBlocks(input.streamBlocks);
  const blockItems = streamBlocksToActivitySummaryItems(normalizedBlocks, !!input.running);
  const eventItems = blockItems.length > 0 ? blockItems : activityItems;
  const usingEventItems = eventItems.length > 0;
  const items: ChatActivityItem[] = usingEventItems ? eventItems : [];
  const toolCalls = Array.isArray(input.toolCalls) ? input.toolCalls : [];
  if (!usingEventItems) {
    for (const [index, call] of toolCalls.entries()) {
      const name = String(call.name || "").trim();
      if (!name) continue;
      items.push({
        kind: "tool",
        id: String(call.toolCallId || "").trim() || `stream-tool-${index}`,
        toolCallId: String(call.toolCallId || "").trim() || undefined,
        name,
        argsText: String(call.argsText || ""),
        status: String(call.status || "") === "doing" ? "doing" : "done",
      });
    }
  }
  const activityRunning = !!input.running;
  const hasDoingTool = items.some((item) => item.kind === "tool" && item.status === "doing");
  const blockReasoningCharCount = streamBlocksReasoningCharCount(normalizedBlocks);
  const hasReasoningItem = blockReasoningCharCount > 0
    || items.some((item) => item.kind === "reasoning" && !!String(item.text || "").trim());
  const hasContentItem = normalizedBlocks.some((block) => !!String(block.text || "").trim())
    || items.some((item) => item.kind === "content" && !!String(item.text || "").trim());
  const status: ChatActivityStatus = hasDoingTool
    ? "running_tool"
    : hasReasoningItem
      ? "thinking"
      : hasContentItem
        ? (activityRunning ? "thinking" : "complete")
        : activityRunning
        ? "requesting"
        : items.length > 0
          ? "complete"
          : "idle";
  const fallbackStats = normalizedBlocks.length > 0
    ? null
    : chatActivityStats(items, activityRunning, status);
  return {
    items,
    activityReasoningCharCount: normalizedBlocks.length > 0
      ? blockReasoningCharCount
      : (fallbackStats?.activityReasoningCharCount || 0),
    activityToolCountsByName: normalizedBlocks.length > 0
      ? streamBlocksToolCountsByName(normalizedBlocks)
      : (fallbackStats?.activityToolCountsByName || {}),
    activityRunning,
    activityStatus: status,
  };
}

function resolveTaskTrigger(message: ChatMessage): TaskTriggerMessageCard | undefined {
  const meta = (message.providerMeta || {}) as Record<string, unknown>;
  if (String(meta.messageKind || "").trim() !== "task_trigger") return undefined;
  const raw = meta.taskTrigger;
  if (!raw || typeof raw !== "object") return undefined;
  const card = raw as Record<string, unknown>;
  const goal = String(card.goal || card.title || "").trim();
  if (!goal) return undefined;
  return {
    taskId: String(card.taskId || "").trim() || undefined,
    goal,
    why: String(card.why || card.cause || "").trim() || undefined,
    todo: String(card.how || "").trim() || undefined,
    runAt: String(card.run_at || card.runAt || card.runAtLocal || "").trim() || undefined,
    cronExpression:
      String(card.cron_expression || card.cronExpression || card.every_minutes || card.everyMinutes || "").trim()
      || undefined,
    endAt: String(card.end_at || card.endAt || card.endAtLocal || "").trim() || undefined,
    nextRunAt: String(card.next_run_at || card.nextRunAt || card.nextRunAtLocal || "").trim() || undefined,
  };
}

function resolvePlanCard(message: ChatMessage): PlanMessageCard | undefined {
  // fallback: providerMeta 无 planCard 时从 tool call 历史找
  if (!(message.providerMeta || {}).planCard) {
    try {
      const events = Array.isArray(message.toolCall) ? message.toolCall : [];
      for (const event of events) {
        const role = String(event?.role || "").trim().toLowerCase();
        if (role !== "assistant") continue;
        const calls = Array.isArray(event?.tool_calls) ? event.tool_calls : [];
        for (const call of calls) {
          const func = (call?.function || {}) as Record<string, unknown>;
          if (String(func.name || "").trim().toLowerCase() !== "plan") continue;
          const args = JSON.parse(String(func.arguments || "{}").trim());
          const action = String(args.action || "").trim().toLowerCase();
          const path = String(args.path || "").trim();
          if (action === "present" && path) return { action, path };
        }
      }
    } catch { /* ignore */ }
  }
  const meta = (message.providerMeta || {}) as Record<string, unknown>;
  const raw = meta.planCard;
  if (!raw || typeof raw !== "object") return undefined;
  const card = raw as Record<string, unknown>;
  const action = String(card.action || "").trim().toLowerCase();
  if (action !== "present" && action !== "complete") return undefined;
  const path = String(card.path || "").trim();
  if (!path) return undefined;
  const context = String(card.context || "").trim();
  return {
    action,
    path,
    context: context || undefined,
  };
}

function parseWrapUpCardArgs(rawArgs: unknown): WrapUpMessageCard | undefined {
  let obj: Record<string, unknown> | null = null;
  if (typeof rawArgs === "string") {
    const trimmed = rawArgs.trim();
    if (!trimmed) return undefined;
    try {
      const parsed = JSON.parse(trimmed);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        obj = parsed as Record<string, unknown>;
      }
    } catch {
      return undefined;
    }
  } else if (rawArgs && typeof rawArgs === "object" && !Array.isArray(rawArgs)) {
    obj = rawArgs as Record<string, unknown>;
  }
  if (!obj) return undefined;
  const recap = String(obj.recap || "").trim();
  if (!recap) return undefined;
  const ask = String(obj.ask || "").trim() || undefined;
  const actions = Array.isArray(obj.actions)
    ? obj.actions
        .map((item) => String(item || "").trim())
        .filter(Boolean)
        .slice(0, 2)
    : [];
  // 无待决问题与快捷按钮时不绘制卡片（recap 仅作会话状态）
  if (!ask && actions.length === 0) return undefined;
  return {
    recap,
    ask,
    actions: actions.length > 0 ? actions : undefined,
  };
}

function resolveWrapUpCard(message: ChatMessage): WrapUpMessageCard | undefined {
  if (message.role !== "assistant") return undefined;
  const meta = (message.providerMeta || {}) as Record<string, unknown>;
  const fromMeta = parseWrapUpCardArgs(meta.wrapUpCard);
  if (fromMeta) return fromMeta;

  // 流式阶段从 contentBlocks 的工具块提取（取最后一次 wrap_up 调用）
  const contentBlocks = Array.isArray(message.contentBlocks) ? message.contentBlocks : [];
  for (let i = contentBlocks.length - 1; i >= 0; i -= 1) {
    const tools = Array.isArray(contentBlocks[i]?.tools) ? contentBlocks[i].tools! : [];
    for (let j = tools.length - 1; j >= 0; j -= 1) {
      if (String(tools[j]?.name || "").trim().toLowerCase() !== "wrap_up") continue;
      const parsed = parseWrapUpCardArgs(tools[j]?.argsText);
      if (parsed) return parsed;
    }
  }

  // 持久化消息从 toolCall 历史提取（取最后一次 wrap_up 调用）
  const events = Array.isArray(message.toolCall) ? message.toolCall : [];
  for (let i = events.length - 1; i >= 0; i -= 1) {
    const role = String(events[i]?.role || "").trim().toLowerCase();
    if (role !== "assistant") continue;
    const calls = Array.isArray(events[i]?.tool_calls) ? events[i].tool_calls! : [];
    for (let j = calls.length - 1; j >= 0; j -= 1) {
      const func = (calls[j]?.function || {}) as Record<string, unknown>;
      if (String(func.name || "").trim().toLowerCase() !== "wrap_up") continue;
      const parsed = parseWrapUpCardArgs(func.arguments);
      if (parsed) return parsed;
    }
  }
  return undefined;
}

function parseChapterMarkArgs(
  rawArgs: unknown,
  callId: string,
  messageId: string,
  createdAt: string,
): import("../types/app").ConversationChapterMark | undefined {
  let obj: Record<string, unknown> | null = null;
  if (typeof rawArgs === "string") {
    const trimmed = rawArgs.trim();
    if (!trimmed) return undefined;
    try {
      const parsed = JSON.parse(trimmed);
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        obj = parsed as Record<string, unknown>;
      }
    } catch {
      return undefined;
    }
  } else if (rawArgs && typeof rawArgs === "object" && !Array.isArray(rawArgs)) {
    obj = rawArgs as Record<string, unknown>;
  }
  if (!obj) return undefined;
  const title = String(obj.title || "").trim();
  if (!title) return undefined;
  const summary = String(obj.summary || "").trim() || undefined;
  const normalizedId = String(callId || "").trim() || `chapter:${messageId}:${title}`;
  return {
    id: normalizedId,
    messageId,
    title,
    summary,
    createdAt,
  };
}

function resolveChapterMarks(message: ChatMessage): import("../types/app").ConversationChapterMark[] {
  if (message.role !== "assistant") return [];
  const messageId = String(message.id || "").trim();
  const createdAt = String(message.createdAt || "").trim();
  const marks: import("../types/app").ConversationChapterMark[] = [];
  const seenIds = new Set<string>();

  // 流式阶段从 contentBlocks 提取
  const contentBlocks = Array.isArray(message.contentBlocks) ? message.contentBlocks : [];
  for (const block of contentBlocks) {
    const tools = Array.isArray(block?.tools) ? block.tools : [];
    for (const tool of tools) {
      if (String(tool?.name || "").trim().toLowerCase() !== "mark_chapter") continue;
      if (Boolean(tool?.resultMetadata?.is_error)) continue;
      const parsed = parseChapterMarkArgs(tool?.argsText, String(tool?.toolCallId || ""), messageId, createdAt);
      if (parsed && !seenIds.has(parsed.id)) {
        seenIds.add(parsed.id);
        marks.push(parsed);
      }
    }
  }

  // 持久化消息从 toolCall 历史提取
  const events = Array.isArray(message.toolCall) ? message.toolCall : [];
  const failedIds = new Set<string>();
  for (const event of events) {
    if (String(event?.role || "").trim().toLowerCase() !== "tool") continue;
    const isError = Boolean((event as Record<string, unknown>)?.is_error)
      || Boolean(((event as Record<string, unknown>)?.metadata as Record<string, unknown> | undefined)?.is_error);
    if (isError) {
      const cid = String((event as Record<string, unknown>)?.tool_call_id || "").trim();
      if (cid) failedIds.add(cid);
    }
  }
  for (const event of events) {
    if (String(event?.role || "").trim().toLowerCase() !== "assistant") continue;
    const calls = Array.isArray(event?.tool_calls) ? event.tool_calls : [];
    for (const call of calls) {
      const cid = String(call?.id || "").trim();
      if (cid && failedIds.has(cid)) continue;
      const func = (call?.function || {}) as Record<string, unknown>;
      if (String(func.name || "").trim().toLowerCase() !== "mark_chapter") continue;
      const parsed = parseChapterMarkArgs(func.arguments, cid, messageId, createdAt);
      if (parsed && !seenIds.has(parsed.id)) {
        seenIds.add(parsed.id);
        marks.push(parsed);
      }
    }
  }
  return marks;
}

function resolveSpeakerAgentId(message: ChatMessage): string {
  const meta = (message.providerMeta || {}) as Record<string, unknown>;
  const origin = meta.origin as Record<string, unknown> | undefined;
  if (origin && origin.kind === "remote_im") {
    return "";
  }
  const direct = String(message.speakerAgentId || "").trim();
  if (direct) return direct;
  for (const key of [
    "speakerAgentId",
    "speaker_agent_id",
    "targetAgentId",
    "target_agent_id",
    "agentId",
    "agent_id",
    "sourceAgentId",
    "source_agent_id",
  ]) {
    const value = String(meta[key] || "").trim();
    if (value) return value;
  }
  return "";
}

function resolveMessageMentions(message: ChatMessage): ChatMentionTarget[] {
  const meta = (message.providerMeta || {}) as Record<string, unknown>;
  const messageMeta = ((meta.message_meta || meta.messageMeta || {}) as Record<string, unknown>);
  const raw = Array.isArray(messageMeta.mentions) ? messageMeta.mentions : [];
  const seen = new Set<string>();
  const mentions: ChatMentionTarget[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const mention = item as Record<string, unknown>;
    const agentId = String(mention.agentId || "").trim();
    if (!agentId) continue;
    if (seen.has(agentId)) continue;
    seen.add(agentId);
    mentions.push({
      agentId,
      agentName: String(mention.agentName || agentId).trim() || agentId,
      avatarUrl: undefined,
    });
  }
  return mentions;
}

// 表情标记两侧可能被模型套上的成对包裹符号，与后端 meme_expand_wrapper 同一张表。
// 只有两侧确实成对才吃，单侧一律不动，避免误伤正文里本来就在用的括号。
const MEME_WRAPPER_PAIRS: Record<string, string> = {
  "[": "]",
  "【": "】",
  "（": "）",
  "(": ")",
  "「": "」",
  "『": "』",
  "“": "”",
};

export function applyMemeAnnotationReplacements(text: string, annotations?: MemeAnnotation[]): string {
  if (!annotations || annotations.length === 0) return text;
  let cursor = 0;
  let result = "";
  const appendMemeImageBlock = (base: string, imageMarkdown: string): string => {
    const trimmedBase = base.replace(/[ \t]+$/g, "");
    const separator = !trimmedBase
      ? ""
      : trimmedBase.endsWith("\n\n")
        ? ""
        : trimmedBase.endsWith("\n")
          ? "\n"
          : "\n\n";
    return `${trimmedBase}${separator}${imageMarkdown}\n\n`;
  };
  for (const { meme, path } of annotations) {
    const token = String(meme || "").trim();
    const imagePath = String(path || "").trim();
    if (!token || !imagePath) continue;
    const nextIndex = text.indexOf(token, cursor);
    if (nextIndex < 0) continue;
    let replaceStart = nextIndex;
    let replaceEnd = nextIndex + token.length;
    // AI 常写成 [:坏笑:] / 【:坏笑:】 / （:坏笑:） 这类形式，替换时一并吃掉成对包裹符号
    const open = replaceStart > 0 ? text[replaceStart - 1] : "";
    const close = replaceEnd < text.length ? text[replaceEnd] : "";
    if (open && MEME_WRAPPER_PAIRS[open] === close) {
      replaceStart -= 1;
      replaceEnd += 1;
    }
    const alt = token.startsWith(":") && token.endsWith(":") && token.length > 2
      ? token.slice(1, -1)
      : token;
    result += text.slice(cursor, replaceStart);
    result = appendMemeImageBlock(result, `![${alt}](${imagePath})`);
    cursor = replaceEnd;
    while (cursor < text.length && /[ \t]/.test(text[cursor] || "")) {
      cursor += 1;
    }
  }
  return result ? `${result}${text.slice(cursor)}` : text;
}

export function projectMessageForDisplay(
  message: ChatMessage,
  taskTriggerLabels?: TaskTriggerDisplayLabels,
): ChatMessageDisplayProjection {
  // 显示只取纯文本 parts，从源头就不拼占位符，不再“先拼再擦”。
  // 占位符只活在发模型的提示词组装里（后端 render_message_content_for_model / build_effective_prompt_media），与显示无关。
  const rendered = messageText(message);
  const canonicalAssistantText = message.role === "assistant"
    ? assistantTextFromStreamBlocks(assistantContentBlocksFromMessage(message))
    : "";
  const meta = (message.providerMeta || {}) as Record<string, unknown>;
  const toolSummary = summarizeToolActivityForDisplay(message);
  const activity = projectChatActivityForDisplay(message);
  const taskTrigger = resolveTaskTrigger(message);
  const planCard = resolvePlanCard(message);
  const wrapUpCard = resolveWrapUpCard(message);
  const chapterMarks = resolveChapterMarks(message);
  const origin = meta.origin as Record<string, unknown> | undefined;
  const senderName = String(origin?.sender_name || "").trim();
  const remoteContactName = String(origin?.contact_name || "").trim();
  const channelId = String(origin?.channel_id || "").trim();
  const contactId = String(origin?.contact_id || "").trim();
  const messageKind = String(meta.messageKind || "").trim();
  const goalLabel = String(taskTriggerLabels?.goal || "").trim() || "Goal";
  const todoLabel = String(taskTriggerLabels?.todo || "").trim() || "Todo";
  const displayText =
    taskTrigger && messageKind === "task_trigger"
      ? [
        `**${goalLabel}**`,
        taskTrigger.goal,
        "",
        `**${todoLabel}**`,
        String(taskTrigger.todo || "").trim(),
      ].filter((line, index) => {
        if (!String(line || "").trim()) return index === 0 || index === 3;
        return true;
      }).join("\n")
      : message.role === "assistant"
        ? mergedAssistantDisplayText(message, canonicalAssistantText || rendered.trim())
        : rendered;
  const displayTextWithMeme = applyMemeAnnotationReplacements(displayText, message.memeAnnotations);
  return {
    speakerAgentId: resolveSpeakerAgentId(message) || undefined,
    mentions: resolveMessageMentions(message),
    text: displayTextWithMeme,
    images: extractMessageImages(message),
    audios: extractMessageAudios(message),
    attachmentFiles: extractMessageAttachmentFiles(message),
    taskTrigger,
    planCard,
    wrapUpCard,
    chapterMarks: chapterMarks.length > 0 ? chapterMarks : undefined,
    remoteImOrigin:
      origin && origin.kind === "remote_im" && (senderName || remoteContactName || channelId || contactId)
        ? {
          senderName,
          remoteContactName: remoteContactName || undefined,
          remoteContactType: String(origin.contact_type || "private").trim() || "private",
          channelId,
          contactId,
        }
        : undefined,
    toolCallCount: toolSummary.count,
    lastToolName: toolSummary.lastToolName,
    toolCalls: toolSummary.calls,
    activityItems: activity.items,
    activityReasoningCharCount: activity.activityReasoningCharCount,
    activityToolCountsByName: activity.activityToolCountsByName,
    activityRunning: activity.activityRunning,
    activityStatus: activity.activityStatus,
  };
}

function defaultToolResultSuccess(rawMetadata: unknown): boolean {
  if (!rawMetadata || typeof rawMetadata !== "object") return false;
  const metadata = rawMetadata as Record<string, unknown>;
  return typeof metadata.backup_record_id === "string" && metadata.backup_record_id.trim().length > 0;
}

export function inspectUndoablePatchCalls(
  messages: ChatMessage[],
  turnId: string,
  options?: {
    isApplyPatchArgsUndoable?: (rawArgs: string) => boolean;
    isToolResultSuccess?: (rawMetadata: unknown) => boolean;
  },
): { canUndo: boolean; hint: string } {
  const targetId = String(turnId || "").trim();
  if (!targetId) {
    return { canUndo: false, hint: "未找到有效消息 ID。" };
  }
  const directIndex = messages.findIndex((item) => String(item.id || "").trim() === targetId);
  if (directIndex < 0) {
    return { canUndo: false, hint: "未找到目标消息。" };
  }
  let removeFrom = directIndex;
  if (String(messages[directIndex]?.role || "").trim() !== "user") {
    removeFrom = -1;
    for (let i = directIndex - 1; i >= 0; i -= 1) {
      if (String(messages[i]?.role || "").trim() === "user") {
        removeFrom = i;
        break;
      }
    }
    if (removeFrom < 0) {
      return { canUndo: false, hint: "未找到可撤回的用户消息。" };
    }
  }

  const isApplyPatchArgsUndoable = options?.isApplyPatchArgsUndoable || (() => false);
  const isToolResultSuccess = options?.isToolResultSuccess || defaultToolResultSuccess;
  const pendingApplyPatchCalls = new Set<string>();
  let sawApplyPatchCall = false;
  let sawUndoableApplyPatchCall = false;
  for (const message of messages.slice(removeFrom)) {
    for (const event of normalizeMessageToolHistoryEvents(message, "display")) {
      if (event.role === "assistant") {
        for (const call of event.toolCalls) {
          if (call.toolName === "apply_patch") {
            sawApplyPatchCall = true;
          }
          if (
            call.toolName === "apply_patch"
            && call.invocationId
            && isApplyPatchArgsUndoable(call.argumentsText)
          ) {
            sawUndoableApplyPatchCall = true;
            pendingApplyPatchCalls.add(call.invocationId);
          }
        }
        continue;
      }
      if (event.role === "tool" && event.toolCallId && pendingApplyPatchCalls.has(event.toolCallId)) {
        if (isToolResultSuccess(event.metadata)) {
          return { canUndo: true, hint: "" };
        }
        pendingApplyPatchCalls.delete(event.toolCallId);
      }
    }
  }

  if (!sawApplyPatchCall) {
    return { canUndo: false, hint: "该范围内没有检测到可撤回的工具修改。" };
  }
  if (!sawUndoableApplyPatchCall) {
    return { canUndo: false, hint: "检测到工具调用，但参数不完整，无法安全撤回修改。" };
  }
  return { canUndo: false, hint: "检测到 apply_patch，但执行未成功或结果不可逆，无法撤回修改。" };
}
