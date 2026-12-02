import { describe, expect, it } from "vitest";
import CHAT_CONVERSATION_ITEM_SOURCE from "./ChatConversationItem.vue?raw";

describe("ChatConversationItem 扫光动画守卫", () => {
  it("ecall-conv-typing 仅使用 transform 走合成层，禁止退化成 background-position 每帧重绘", () => {
    expect(CHAT_CONVERSATION_ITEM_SOURCE).toContain("transform: translateX(-100%)");
    expect(CHAT_CONVERSATION_ITEM_SOURCE).toContain("transform: translateX(100%)");
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain("background-position");
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain("background-clip: text");
  });
});
