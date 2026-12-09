import { describe, expect, it } from "vitest";
import type { ChatMessageBlock, ConversationChapterMark } from "../../../types/app";
import { findLastLoadedChapterBlockIndex, mergeAndSortChapterMarks } from "./timeline-anchors";

function makeBlock(id: string, extra?: Partial<ChatMessageBlock>): ChatMessageBlock {
  return {
    id,
    sourceMessageId: id,
    role: "assistant",
    text: id,
    images: [],
    audios: [],
    attachmentFiles: [],
    extraTextReferences: [],
    toolCallCount: 0,
    lastToolName: "",
    toolCalls: [],
    activityItems: [],
    activityReasoningCharCount: 0,
    activityToolCountsByName: {},
    activityRunning: false,
    activityStatus: "idle",
    ...extra,
  };
}

describe("timeline chapter mark ordering", () => {
  it("sorts chapters by messageSequence first, then unloaded before loaded, then block index", () => {
    const blocks: ChatMessageBlock[] = [
      makeBlock("msg-10", { role: "user" }),
      makeBlock("msg-11"),
      makeBlock("msg-12", { role: "user" }),
      makeBlock("msg-13"),
    ];

    const metadataChapters: ConversationChapterMark[] = [
      { id: "ch-13", messageId: "msg-13", title: "最晚章节", createdAt: "2026-12-09T10:04:00Z", messageSequence: 13 },
      { id: "ch-2", messageId: "msg-2", title: "历史章节", createdAt: "2026-12-09T10:01:00Z", messageSequence: 2 },
      { id: "ch-11", messageId: "msg-11", title: "中间章节", createdAt: "2026-12-09T10:02:00Z", messageSequence: 11 },
    ];

    const sorted = mergeAndSortChapterMarks(metadataChapters, blocks);
    expect(sorted.map((c) => c.id)).toEqual(["ch-2", "ch-11", "ch-13"]);
  });

  it("places loaded blockMarks in block order even when metadataChapters lacks sequence", () => {
    const blocks: ChatMessageBlock[] = [
      makeBlock("msg-10", { role: "user" }),
      makeBlock("msg-11-seg0", {
        sourceMessageId: "msg-11",
        chapterMarks: [{ id: "ch-11", messageId: "msg-11", title: "阶段二", createdAt: "2026-12-09T10:02:00Z" }],
      }),
      makeBlock("msg-11-seg1", { sourceMessageId: "msg-11" }),
      makeBlock("msg-12", { role: "user" }),
      makeBlock("msg-13", {
        chapterMarks: [{ id: "ch-13", messageId: "msg-13", title: "阶段三", createdAt: "2026-12-09T10:03:00Z" }],
      }),
    ];

    const metadataChapters: ConversationChapterMark[] = [
      { id: "ch-13", messageId: "msg-13", title: "阶段三", createdAt: "2026-12-09T10:03:00Z" },
      { id: "ch-2", messageId: "msg-2", title: "历史章节", createdAt: "2026-12-09T10:00:00Z" },
    ];

    const sorted = mergeAndSortChapterMarks(metadataChapters, blocks);
    expect(sorted.map((c) => c.id)).toEqual(["ch-2", "ch-11", "ch-13"]);
    expect(findLastLoadedChapterBlockIndex(sorted, blocks)).toBe(4);
  });

  it("finds max block index across all loaded chapters including split assistant segments", () => {
    const blocks: ChatMessageBlock[] = [
      makeBlock("msg-1", { role: "user" }),
      makeBlock("msg-2-seg0", { sourceMessageId: "msg-2" }),
      makeBlock("msg-2-seg1", { sourceMessageId: "msg-2" }),
      makeBlock("msg-3", { role: "user" }),
    ];

    const chapters: ConversationChapterMark[] = [
      { id: "ch-2", messageId: "msg-2", title: "阶段二", createdAt: "2026-12-09T10:01:00Z" },
      { id: "ch-unloaded", messageId: "msg-0", title: "历史", createdAt: "2026-12-09T10:00:00Z" },
    ];

    expect(findLastLoadedChapterBlockIndex(chapters, blocks)).toBe(2);
  });
});
