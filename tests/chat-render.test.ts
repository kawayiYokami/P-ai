import { describe, expect, it } from "vitest";
import type { ChatMessageBlock } from "../src/types/app";
import { blockSizeDependencies } from "../src/features/chat/utils/chat-render";
import { textContentSignature } from "../src/features/chat/utils/text-signature";

function assistantBlock(overrides: Partial<ChatMessageBlock> = {}): ChatMessageBlock {
  return {
    id: "assistant-block",
    role: "assistant",
    text: "",
    images: [],
    audios: [],
    attachmentFiles: [],
    toolCallCount: 0,
    lastToolName: "",
    toolCalls: [],
    activityItems: [],
    activityReasoningCharCount: 0,
    activityToolCountsByName: {},
    activityRunning: false,
    activityStatus: "idle",
    ...overrides,
  };
}

describe("chat render signatures", () => {
  it("changes text signatures for equal-length content corrections", () => {
    expect("result-old").toHaveLength("result-new".length);
    expect(textContentSignature("result-old")).not.toBe(textContentSignature("result-new"));
  });

  it("changes block size dependencies when tool result text changes without growing", () => {
    const first = blockSizeDependencies(assistantBlock({
      activityItems: [{
        kind: "tool",
        id: "tool-1",
        toolCallId: "tool-1",
        name: "operate",
        argsText: "{\"action\":\"wait\"}",
        resultText: "result-old",
        status: "done",
      }],
      activityToolCountsByName: { operate: 1 },
      activityStatus: "complete",
    }));
    const second = blockSizeDependencies(assistantBlock({
      activityItems: [{
        kind: "tool",
        id: "tool-1",
        toolCallId: "tool-1",
        name: "operate",
        argsText: "{\"action\":\"wait\"}",
        resultText: "result-new",
        status: "done",
      }],
      activityToolCountsByName: { operate: 1 },
      activityStatus: "complete",
    }));

    expect(first).not.toEqual(second);
  });

  it("changes block size dependencies when a closed reasoning item is corrected without growing", () => {
    const first = blockSizeDependencies(assistantBlock({
      activityItems: [{ kind: "reasoning", id: "reason-1", text: "reasoning-old", running: false }],
    }));
    const second = blockSizeDependencies(assistantBlock({
      activityItems: [{ kind: "reasoning", id: "reason-1", text: "reasoning-new", running: false }],
    }));

    expect(first).not.toEqual(second);
  });

  it("changes block size dependencies when a closed content item is corrected without growing", () => {
    const first = blockSizeDependencies(assistantBlock({
      activityItems: [{ kind: "content", id: "content-1", text: "content-old", running: false }],
    }));
    const second = blockSizeDependencies(assistantBlock({
      activityItems: [{ kind: "content", id: "content-1", text: "content-new", running: false }],
    }));

    expect(first).not.toEqual(second);
  });

  it("still tracks a running item that grows by only one character", () => {
    const first = blockSizeDependencies(assistantBlock({
      activityItems: [{ kind: "reasoning", id: "reason-1", text: "thinking", running: true }],
    }));
    const second = blockSizeDependencies(assistantBlock({
      activityItems: [{ kind: "reasoning", id: "reason-1", text: "thinking.", running: true }],
    }));

    expect(first).not.toEqual(second);
  });

  it("determines right-aligned messages correctly for standard and remote IM messages", async () => {
    const { isRightAlignedMessage } = await import("../src/features/chat/utils/chat-render");

    // standard user
    expect(isRightAlignedMessage(assistantBlock({ role: "user", speakerAgentId: undefined }))).toBe(true);
    // standard assistant
    expect(isRightAlignedMessage(assistantBlock({ role: "assistant", speakerAgentId: "fairy" }))).toBe(false);

    // remote IM private chat user message (e.g. weixin 1-on-1)——远程会话没有本机用户这一侧，一律他人侧
    expect(isRightAlignedMessage(assistantBlock({
      role: "user",
      speakerAgentId: undefined,
      remoteImOrigin: {
        senderName: "红豆",
        remoteContactType: "private",
        channelId: "remote-im-1",
        contactId: "c-1",
      },
    }))).toBe(false);

    // remote IM group chat user message
    expect(isRightAlignedMessage(assistantBlock({
      role: "user",
      speakerAgentId: undefined,
      remoteImOrigin: {
        senderName: "红豆",
        remoteContactType: "group",
        channelId: "remote-im-1",
        contactId: "c-1",
      },
    }))).toBe(false);

    // remote IM assistant message
    expect(isRightAlignedMessage(assistantBlock({
      role: "assistant",
      speakerAgentId: "fairy",
      remoteImOrigin: {
        senderName: "红豆",
        remoteContactType: "private",
        channelId: "remote-im-1",
        contactId: "c-1",
      },
    }))).toBe(false);
  });

  it("renders system messages as minimal system_notice items in regular conversations while preserving blockIndex", async () => {
    const { buildChatRenderTimeline } = await import("../src/features/chat/utils/chat-render");

    const blocks: ChatMessageBlock[] = [
      assistantBlock({ id: "u1", role: "user", speakerAgentId: "user-persona", text: "第一句" }),
      assistantBlock({
        id: "sys1",
        role: "system",
        speakerAgentId: "system-persona",
        text: "定时提醒：喝水",
        providerMeta: { messageKind: "timer_trigger" },
      }),
      assistantBlock({ id: "u2", role: "user", speakerAgentId: "user-persona", text: "第二句" }),
    ];

    const timeline = buildChatRenderTimeline(blocks, (b) => b.id);
    expect(timeline.map((item) => item.kind)).toEqual(["message", "system_notice", "message"]);
    expect(timeline[1]).toMatchObject({ kind: "system_notice", renderId: "sys1", blockIndex: 1 });
    expect(timeline[2]).toMatchObject({ kind: "message", renderId: "u2", blockIndex: 2, compactWithPrevious: false });
  });

  it("keeps full message rendering in systemNotificationMode and preserves compaction dividers", async () => {
    const { buildChatRenderTimeline } = await import("../src/features/chat/utils/chat-render");

    const blocks: ChatMessageBlock[] = [
      assistantBlock({
        id: "compaction-1",
        role: "user",
        speakerAgentId: "system-persona",
        text: "摘要正文",
        providerMeta: { message_meta: { kind: "context_compaction" } },
      }),
      assistantBlock({
        id: "sys-notif-1",
        role: "assistant",
        speakerAgentId: "system-persona",
        text: "会话通知正文",
        providerMeta: { messageKind: "session_notification" },
      }),
    ];

    const timeline = buildChatRenderTimeline(blocks, (b) => b.id, { systemNotificationMode: true });
    expect(timeline.map((item) => item.kind)).toEqual(["compaction", "message"]);
  });
});

