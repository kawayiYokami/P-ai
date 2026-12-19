import { describe, expect, it } from "vitest";
import CHAT_CONVERSATION_ITEM_SOURCE from "./ChatConversationItem.vue?raw";

describe("ChatConversationItem 输入中动画守卫", () => {
  it("闪动的是字本身：用文字透明度呼吸，不能再铺会扫满整行的扫光罩层，也不退化回逐帧重绘", () => {
    expect(CHAT_CONVERSATION_ITEM_SOURCE).toContain("animation: pai-reasoning-shimmer 1.8s ease-in-out infinite");
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain("pai-conv-typing-breathe");
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain("background-position");
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain("background-clip: text");
    // 旧扫光罩层会把整条摘要容器刷亮，盒子比文字宽时看起来是容器在闪
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain(".pai-conv-typing::after");
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain("translateX(-100%)");
  });
});
