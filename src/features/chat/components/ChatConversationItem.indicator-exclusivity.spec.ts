import { describe, expect, it } from "vitest";
import CHAT_CONVERSATION_ITEM_SOURCE from "./ChatConversationItem.vue?raw";

describe("ChatConversationItem 指示位互斥守卫", () => {
  it("更多按钮与信号灯由具体信号结构互斥，不再靠容器悬停 opacity 叠加", () => {
    // 同一个格里只能渲染一个元素：更多按钮走 v-if，信号灯与时间走 v-else-if
    expect(CHAT_CONVERSATION_ITEM_SOURCE).toContain('v-if="moreButtonVisible"');
    expect(CHAT_CONVERSATION_ITEM_SOURCE).toContain('v-else-if="visibleSignalLamp === \'unread\'"');
    // 旧做法：容器悬停时用 opacity 盖住仍在 DOM 里的灯，碰到动画/激活态就会两份同时可见
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain("group-hover/item:opacity-0");
    expect(CHAT_CONVERSATION_ITEM_SOURCE).not.toContain("group\\/item:hover .pai-indicator-slot");
  });
});
