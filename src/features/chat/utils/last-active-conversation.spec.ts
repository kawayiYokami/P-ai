// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from "vitest";
import {
  clearLastActiveConversationId,
  isConversationIdInForegroundCandidates,
  isValidConversationIdInCandidates,
  readLastActiveConversationId,
  writeLastActiveConversationId,
} from "./last-active-conversation";

const localItems = [{ conversationId: "local-1" }, { conversationId: "local-2" }];
const remoteItems = [{ contactId: "c-1", conversationId: "remote-1" }];

describe("isConversationIdInForegroundCandidates", () => {
  it("本地未归档会话算可恢复", () => {
    expect(isConversationIdInForegroundCandidates("local-1", localItems, remoteItems)).toBe(true);
  });

  it("远程联系人会话也算可恢复（它不在本地未归档列表里）", () => {
    // 回归点：只按本地列表校验时，远程会话会被判成失效，恢复流程会清记录并回落到本地会话
    expect(isValidConversationIdInCandidates("remote-1", localItems)).toBe(false);
    expect(isConversationIdInForegroundCandidates("remote-1", localItems, remoteItems)).toBe(true);
  });

  it("两边都没有的 id 不算可恢复", () => {
    expect(isConversationIdInForegroundCandidates("gone", localItems, remoteItems)).toBe(false);
    expect(isConversationIdInForegroundCandidates("", localItems, remoteItems)).toBe(false);
  });

  it("远程列表缺失或非数组时不报错", () => {
    expect(isConversationIdInForegroundCandidates("local-1", localItems, undefined)).toBe(true);
    expect(isConversationIdInForegroundCandidates("remote-1", [], null)).toBe(false);
  });
});

describe("上次活动会话的存储往返", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("写入后能读回，清空后读到空串", () => {
    expect(readLastActiveConversationId()).toBe("");
    writeLastActiveConversationId("remote-1");
    expect(readLastActiveConversationId()).toBe("remote-1");
    clearLastActiveConversationId();
    expect(readLastActiveConversationId()).toBe("");
  });

  it("空 id 不写盘，避免把记录擦成空串", () => {
    writeLastActiveConversationId("remote-1");
    writeLastActiveConversationId("   ");
    expect(readLastActiveConversationId()).toBe("remote-1");
  });
});
