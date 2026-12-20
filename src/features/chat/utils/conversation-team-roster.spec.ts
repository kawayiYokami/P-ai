import { describe, expect, it } from "vitest";
import { conversationCanOwnTeamRoster } from "./conversation-team-roster";

describe("conversationCanOwnTeamRoster", () => {
  it("allows normal chat conversations and branch conversations", () => {
    expect(conversationCanOwnTeamRoster({ conversationKind: "chat" })).toBe(true);
    expect(conversationCanOwnTeamRoster({
      conversationKind: "chat",
      parentConversationId: "source-conversation",
    })).toBe(true);
  });

  it("rejects side chat, delegate, system and unknown kinds", () => {
    expect(conversationCanOwnTeamRoster({ conversationKind: "side_chat" })).toBe(false);
    expect(conversationCanOwnTeamRoster({ conversationKind: "delegate" })).toBe(false);
    expect(conversationCanOwnTeamRoster({ conversationKind: "system_notification" })).toBe(false);
    expect(conversationCanOwnTeamRoster({ conversationKind: "future_kind" })).toBe(false);
    expect(conversationCanOwnTeamRoster({ conversationKind: "acp" })).toBe(false);
    expect(conversationCanOwnTeamRoster(null)).toBe(false);
  });

  it("rejects drafts", () => {
    expect(conversationCanOwnTeamRoster({ conversationKind: "chat", isDraft: true })).toBe(false);
  });

  it("allows only private remote contact conversations", () => {
    expect(conversationCanOwnTeamRoster({ kind: "remote_im_contact", remoteContactType: "private" })).toBe(true);
    expect(conversationCanOwnTeamRoster({ kind: "remote_im_contact", remoteContactType: "group" })).toBe(false);
    expect(conversationCanOwnTeamRoster({ kind: "remote_im_contact" })).toBe(false);
  });
});
