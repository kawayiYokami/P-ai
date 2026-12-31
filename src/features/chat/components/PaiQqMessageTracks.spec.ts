// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { computed, createApp, h, nextTick, shallowRef } from "vue";
import { i18n } from "../../../i18n";
import { invokeTauri } from "../../../services/tauri-api";
import type { ChatConversationOverviewItem, ChatMessage } from "../../../types/app";
import { useChatMessageBlocks } from "../composables/use-chat-turns";
import { useQqMessageTracks } from "../composables/use-qq-message-tracks";
import { buildChatRenderTimeline } from "../utils/chat-render";
import PaiQqMessageTracks from "./PaiQqMessageTracks.vue";
import PaiQqDelegateResult from "./PaiQqDelegateResult.vue";

vi.mock("../../../services/tauri-api", async original => ({
  ...await original<typeof import("../../../services/tauri-api")>(), invokeTauri: vi.fn(),
}));
const call = vi.mocked(invokeTauri);
const contact = (scene = "guild", platform = "qq_official"): ChatConversationOverviewItem => ({
  kind: "remote_im_contact", remotePlatform: platform, remoteContactType: scene, remoteContactId: `contact-${scene}`,
  conversationId: `conv-${scene}`, title: "研发", messageCount: 4,
});
const question = "@PAI <img src=x> [链接](file:///draft)";
const result = (delivery: string, id = "a"): ChatMessage => ({
  id, role: "system", parts: [], providerMeta: {
    messageKind: "qq_delegate_result", taskId: `task-${id}`, historyMessageId: `local-${id}`, boardId: "反馈", senderName: "小林",
    question, answer: "**仅作引用**".repeat(40), delivery, reason: delivery === "failed" ? "窗口已过期" : "",
  },
});
const page = (selectedBlockId: number, id = "a") => ({
  blocks: [{ blockId: 3 }, { blockId: 71 }], selectedBlockId, hasNextBlock: selectedBlockId === 3, hasPrevBlock: selectedBlockId === 71,
  messages: [
    { id: `local-${id}`, role: "user", parts: [{ type: "text", text: question }], providerMeta: { origin: { sender_name: "小林" }, guildId: "g", channelId: "反馈" } },
    { id: "reply", role: "assistant", parts: [{ type: "text", text: "收到" }] },
  ],
});
let dispose: () => void;
afterEach(() => { dispose?.(); call.mockReset(); vi.restoreAllMocks(); });

function mount(messages: ChatMessage[] = [result("sent")]) {
  const summary = shallowRef(contact());
  const allMessages = shallowRef(messages);
  const { visibleMessageBlocks } = useChatMessageBlocks({ allMessages, activeChatApiConfig: computed(() => null), perfDebug: false, perfNow: () => 0 });
  const timeline = buildChatRenderTimeline(visibleMessageBlocks.value, b => b.id || "");
  expect(timeline.map(item => item.kind)).toEqual(messages.map(() => "system_notice"));
  const root = document.createElement("div");
  document.body.appendChild(root);
  let state!: ReturnType<typeof useQqMessageTracks>;
  const app = createApp({ setup() {
    state = useQqMessageTracks(computed(() => summary.value));
    const locate = (id: string | null) => { state.qqHistoryAnchor.value = id; };
    return () => [
      state.qqHistoryContactId.value && h(PaiQqMessageTracks, {
        contactId: state.qqHistoryContactId.value, guild: state.qqLocalGuild.value,
        anchor: state.qqHistoryAnchor.value, "onUpdate:anchor": locate,
      }),
      !state.qqHistoryOpen.value && timeline.map(item => h(PaiQqDelegateResult, {
        key: item.id, block: item.block, canLocate: !!state.qqHistoryContactId.value, onLocate: locate,
      })),
    ];
  } });
  app.use(i18n).mount(root);
  dispose = () => { app.unmount(); root.remove(); };
  const button = (label: string) => [...root.querySelectorAll("button")].find(el => el.textContent?.trim() === label || el.title === label)!;
  async function select(label: string) {
    const el = button(label);
    el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    el.click();
    await nextTick(); await nextTick(); await nextTick();
  }
  return { summary, root, button, select, state };
}

describe("QQ 会话双轨", () => {
  it("默认会话，历史页只读，使用实际相邻块 ID；返回频道才可发送", async () => {
    call.mockResolvedValueOnce(page(71)).mockResolvedValueOnce(page(3)).mockResolvedValueOnce(page(71));
    const { root, state, select, button } = mount();
    expect(button("会话消息").getAttribute("aria-selected")).toBe("true");
    expect(call).not.toHaveBeenCalled();
    expect(state.qqSendBlocked.value).toBe(false);
    await select("历史消息");
    expect(state.qqSendBlocked.value).toBe(true);
    expect(root.querySelector("input, textarea, [contenteditable], img, a")).toBeNull();
    expect(root.textContent).toContain("#反馈 · 小林");
    expect(root.textContent).toContain(question);
    expect(root.textContent).toContain("机器人收到");
    expect(button("下一页").disabled).toBe(true);
    await select("上一页");
    expect(button("上一页").disabled).toBe(true);
    await select("下一页");
    expect(call.mock.calls).toEqual([{}, { blockId: 3 }, { blockId: 71 }].map(extra => [
      "remoteIm.conversation.blockPage", { input: { contactId: "contact-guild", track: "history", ...extra } },
    ]));
    await select("会话消息");
    expect(state.qqSendBlocked.value).toBe(false);
  });

  it("系统结果保留失败原因和未知状态，不解析原文或回答，无回复和重试；乱序定位按本地 id", async () => {
    const scroll = vi.spyOn(Element.prototype, "scrollIntoView");
    call.mockResolvedValueOnce(page(3, "b"));
    const { root, select, button } = mount([result("failed", "b"), result("unknown"), result("sent", "c")]);
    const cards = root.querySelectorAll("article");
    expect(cards[0].textContent).toContain("系统 · 委托结果");
    expect(cards[0].textContent).toContain("发送失败");
    expect(cards[0].textContent).toContain("窗口已过期");
    expect(cards[1].textContent).toContain("发送结果未知");
    expect(cards[2].textContent).toContain("已回复");
    expect(root.querySelector("img, a, strong")).toBeNull();
    expect([...cards[0].querySelectorAll("button")].map(b => b.textContent?.trim())).toEqual(["展开", "查看原文"]);
    await select("展开");
    expect(button("收起").getAttribute("aria-expanded")).toBe("true");
    await select("查看原文");
    expect(call).toHaveBeenCalledWith("remoteIm.conversation.blockPage", { input: { contactId: "contact-guild", track: "history", anchorMessageId: "local-b" } });
    const target = root.querySelector('[aria-current="true"]');
    expect(target?.getAttribute("data-message-id")).toBe("local-b");
    await vi.waitFor(() => expect(scroll.mock.contexts).toContain(target), { timeout: 500 });
  });

  it("群只读，换联系人回默认页，旧请求不能覆盖新群；私聊和其他平台无页签", async () => {
    let finish!: (value: unknown) => void;
    call.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; })).mockResolvedValueOnce(page(71, "group"));
    const { summary, state, select, root } = mount();
    await select("历史消息");
    summary.value = contact("group");
    await nextTick();
    expect(state.qqHistoryOpen.value).toBe(false);
    expect(state.qqSendBlocked.value).toBe(true);
    await select("历史消息");
    finish(page(71, "stale"));
    await nextTick(); await nextTick();
    expect(root.querySelector('[data-message-id="local-group"]')).not.toBeNull();
    expect(root.querySelector('[data-message-id="local-stale"]')).toBeNull();
    await select("会话消息");
    expect(state.qqSendBlocked.value).toBe(true);
    summary.value = contact("private");
    await nextTick();
    expect(root.querySelector('[role="tablist"]')).toBeNull();
    expect(state.qqSendBlocked.value).toBe(true);
    summary.value = contact("group", "onebot_v11");
    await nextTick();
    expect(root.querySelector('[role="tablist"]')).toBeNull();
    expect(state.qqSendBlocked.value).toBe(false);
  });

  it("加载失败不显示管理消息，刷新仍带原定位；缺失原文不高亮无关记录", async () => {
    call.mockRejectedValueOnce(new Error("unavailable")).mockResolvedValueOnce(page(71, "other"));
    const { root, select, state } = mount();
    await select("查看原文");
    expect(root.querySelector('[role="alert"]')?.textContent).toContain("未能加载");
    expect(root.textContent).not.toContain("委托结果");
    await select("刷新");
    expect(call.mock.calls[1]).toEqual(call.mock.calls[0]);
    expect(root.textContent).toContain("未找到这条原文");
    expect(root.querySelector('[aria-current="true"]')).toBeNull();
    expect(state.qqSendBlocked.value).toBe(true);
  });
});
