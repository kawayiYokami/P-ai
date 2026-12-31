import type { ChatMessageBlock, ConversationChapterMark } from "../../../types/app";
import { textContentSignature } from "./text-signature";
import { isSystemSpeakerId } from "../../shared/builtin-persona-ids";

// ==================== 类型 ====================

export type ChatRenderItem =
  | { kind: "compaction"; id: string; renderId: string; block: ChatMessageBlock; blockIndex: number }
  | { kind: "plan_started"; id: string; renderId: string; block: ChatMessageBlock; blockIndex: number }
  | { kind: "chapter_divider"; id: string; renderId: string; chapter: ConversationChapterMark; block: ChatMessageBlock; blockIndex: number }
  | { kind: "system_notice"; id: string; renderId: string; block: ChatMessageBlock; blockIndex: number }
  | { kind: "message"; id: string; renderId: string; block: ChatMessageBlock; blockIndex: number; compactWithPrevious: boolean };

// ==================== 常量 ====================

export const FILE_READER_EXTENSIONS = new Set([
  "md", "markdown", "mdx",
  "ts", "tsx", "c", "cc", "cpp", "cxx", "h", "hpp",
  "cs", "java", "kt", "kts", "go",
  "js", "jsx", "vue", "rs", "py", "rb", "php",
  "swift", "scala", "dart", "lua", "r", "m", "mm",
  "pl", "pm", "json", "jsonc", "json5", "toml",
  "yaml", "yml", "css", "scss", "sass", "less",
  "html", "htm", "xml", "svg", "sql",
  "sh", "bash", "zsh", "fish", "ps1", "bat", "cmd",
  "dockerfile", "ini", "env",
  "gitignore", "gitattributes", "editorconfig",
  "lock", "csv", "tsv", "txt", "log", "cea",
]);

// ==================== 纯函数 ====================

export function fileExtensionFromPath(path: string): string {
  const normalizedPath = String(path || "").trim().replace(/\\/g, "/");
  const fileName = normalizedPath.split("/").filter(Boolean).pop() || "";
  const normalizedFileName = fileName.startsWith(".") ? fileName.slice(1) : fileName;
  const lowerFileName = normalizedFileName.toLowerCase();
  if (FILE_READER_EXTENSIONS.has(lowerFileName)) return lowerFileName;
  const dotIndex = normalizedFileName.lastIndexOf(".");
  if (dotIndex <= 0 || dotIndex === normalizedFileName.length - 1) return "";
  const extension = normalizedFileName.slice(dotIndex + 1);
  // 后缀一律小写：`.MD`、`.Json` 这种不是文件，而是句子里的点延伸、版本号或缩写。
  if (extension !== extension.toLowerCase()) return "";
  return extension;
}

export function canOpenInFileReader(path: string): boolean {
  return FILE_READER_EXTENSIONS.has(fileExtensionFromPath(path));
}

function countFenceMatches(text: string, pattern: RegExp): number {
  if (!text) return 0;
  return Array.from(text.matchAll(pattern)).length;
}

export function estimateMessageBlockHeight(block: ChatMessageBlock, isOwn: boolean): number {
  let estimate = isOwn ? 78 : 108;
  const text = String(block.text || "");
  const combinedTextLength = text.length;
  estimate += Math.min(920, Math.ceil(combinedTextLength / 28) * 9);

  const codeFenceCount = countFenceMatches(text, /```[\w-]*\s*[\r\n]/g);
  const mermaidFenceCount = countFenceMatches(text, /```(?:\s*)mermaid\b/gi);
  estimate += codeFenceCount * 180;
  estimate += mermaidFenceCount * 120;

  if (block.planCard) {
    estimate += block.planCard.action === "present" ? 144 : 84;
  }
  if (block.wrapUpCard) {
    estimate += 160;
  }
  if (block.taskTrigger) estimate += 120;
  if (block.activityItems.length > 0 || block.activityRunning) estimate += 42;
  estimate += block.images.length * 120;
  estimate += block.audios.length * 42;
  estimate += block.attachmentFiles.length * 34;
  return Math.max(64, estimate);
}

/**
 * 已闭合条目的内容不会再变，不必哈希全文：列表级 memo 每帧对一屏所有条目做这件事，
 * 长正文时是帧预算里最大的一项。只留长度的风险是「等长替换」漏检，所以留长度 + 首/中/尾字符，
 * 仍是 O(1)，但把等长不同内容这条硬性关掉。
 */
function closedTextSignature(text?: string): string {
  const input = String(text || "");
  const length = input.length;
  if (length === 0) return "0";
  return `${length}:${input.charCodeAt(0)}:${input.charCodeAt(length >> 1)}:${input.charCodeAt(length - 1)}`;
}

function activityItemsSignature(block: ChatMessageBlock): string {
  return (block.activityItems || [])
    .map((item) => {
      if (item.kind === "reasoning" || item.kind === "content") {
        const tag = item.kind === "reasoning" ? "r" : "c";
        // 只有还在生长的条目会继续变长，它照旧全文哈希
        if (item.running) return [tag, item.id || "", textContentSignature(item.text), "1"].join(":");
        return [tag, item.id || "", closedTextSignature(item.text), "0"].join(":");
      }
      const done = item.status !== "doing";
      return [
        "t",
        item.id || "",
        item.toolCallId || "",
        item.name || "",
        item.status || "",
        done ? closedTextSignature(item.argsText) : textContentSignature(item.argsText),
        done ? closedTextSignature(item.resultText) : textContentSignature(item.resultText),
      ].join(":");
    })
    .join("|");
}

function toolCallsSignature(block: ChatMessageBlock): string {
  return (block.toolCalls || [])
    .map((item) => [
      item.name || "",
      item.status || "",
      String(item.argsText || "").length,
    ].join(":"))
    .join("|");
}

export function isCompactionBlock(block: ChatMessageBlock): boolean {
  if (block.remoteImOrigin) return false;
  const meta = (block.providerMeta || {}) as Record<string, unknown>;
  const messageMeta = ((meta.message_meta || meta.messageMeta || {}) as Record<string, unknown>);
  const kind = String(messageMeta.kind || "").trim();
  return kind === "context_compaction" || kind === "summary_context_seed";
}

export function isPlanExecutionCompactionBlock(block: ChatMessageBlock): boolean {
  if (!isCompactionBlock(block)) return false;
  const meta = (block.providerMeta || {}) as Record<string, unknown>;
  const messageMeta = ((meta.message_meta || meta.messageMeta || {}) as Record<string, unknown>);
  return String(messageMeta.reason || "").trim() === "plan_execution";
}

export function isRightAlignedMessage(block: ChatMessageBlock): boolean {
  // 远程会话的消息一律在他人侧，私聊与群聊同理
  if (block.remoteImOrigin) return false;
  if (block.role === "user") return true;
  const id = String(block.speakerAgentId || "").trim();
  return id === "user-persona";
}

export function isCompactUserContinuation(block: ChatMessageBlock, previousBlock: ChatMessageBlock | null): boolean {
  if (!previousBlock) return false;
  if (!isRightAlignedMessage(block) || !isRightAlignedMessage(previousBlock)) return false;
  if (block.dividerKind || previousBlock.dividerKind) return false;
  if (block.isExtraTextBlock || previousBlock.isExtraTextBlock) return false;
  return true;
}

export function blockSizeDependencies(block: ChatMessageBlock): unknown[] {
  return [
    String(block.id || ""),
    String(block.sourceMessageId || ""),
    String(block.text || ""),
    activityItemsSignature(block),
    block.activityItems.length,
    block.activityReasoningCharCount,
    block.activityRunning,
    block.activityStatus,
    block.images.length,
    block.audios.length,
    block.attachmentFiles.length,
    toolCallsSignature(block),
    block.toolCalls.length,
    block.planCard?.action || "",
    block.planCard?.path || "",
    block.wrapUpCard
      ? `${block.wrapUpCard.recap}|${block.wrapUpCard.ask || ""}|${(block.wrapUpCard.actions || []).join(",")}|${block.wrapUpCard.answered ? "1" : "0"}|${block.wrapUpCard.answeredText || ""}`
      : "",
    String(block.taskTrigger ? JSON.stringify(block.taskTrigger) : ""),
  ];
}

export function isSystemNoticeBlock(block: ChatMessageBlock): boolean {
  if (block.remoteImOrigin) return false;
  if (isSystemSpeakerId(block.speakerAgentId)) return true;
  return String(block.role || "").trim().toLowerCase() === "system";
}

export function buildChatRenderTimeline(
  messageBlocks: ChatMessageBlock[],
  renderIdOf: (block: ChatMessageBlock) => string,
  options?: { systemNotificationMode?: boolean },
): ChatRenderItem[] {
  const items: ChatRenderItem[] = [];
  let previousMessageBlock: ChatMessageBlock | null = null;

  messageBlocks.forEach((block, blockIndex) => {
    const renderId = renderIdOf(block);
    if (block.dividerKind === "plan_started") {
      previousMessageBlock = null;
      items.push({ kind: "plan_started", id: `plan-started-${renderId}`, renderId, block, blockIndex });
      return;
    }
    if (isCompactionBlock(block)) {
      previousMessageBlock = null;
      items.push({ kind: "compaction", id: `compaction-${renderId}`, renderId, block, blockIndex });
      return;
    }
    if (Array.isArray(block.chapterMarks) && block.chapterMarks.length > 0) {
      previousMessageBlock = null;
      block.chapterMarks.forEach((chapter, chapterIndex) => {
        items.push({
          kind: "chapter_divider",
          id: `chapter-divider-${chapter.id || `${renderId}-${chapterIndex}`}`,
          renderId,
          chapter,
          block,
          blockIndex,
        });
      });
    }
    // 普通会话中的系统消息以极简可点击单行展示（默认收起，点击后原地展开详情）；
    // 专用的「系统通知」会话（systemNotificationMode）保留完整消息形态。
    // 保留原 blockIndex，避免 canRegenerateBlock 等按下标取块的逻辑错位。
    if (!options?.systemNotificationMode && isSystemNoticeBlock(block)) {
      if (block.isExtraTextBlock) return;
      const hasBody = block.providerMeta?.messageKind === "qq_delegate_result"
        || !!String(block.text || "").trim()
        || (block.images?.length || 0) > 0
        || (block.audios?.length || 0) > 0
        || (block.attachmentFiles?.length || 0) > 0;
      if (!hasBody) return;
      previousMessageBlock = null;
      items.push({ kind: "system_notice", id: `system-notice-${renderId}`, renderId, block, blockIndex });
      return;
    }
    const compactWithPrevious = isCompactUserContinuation(block, previousMessageBlock);
    items.push({ kind: "message", id: `message-${renderId}`, renderId, block, blockIndex, compactWithPrevious });
    previousMessageBlock = block;
  });

  return items;
}
