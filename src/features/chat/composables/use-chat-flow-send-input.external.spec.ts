import { describe, expect, it, vi } from "vitest";
import { ref } from "vue";
import { useChatFlowSendInput } from "./use-chat-flow-send-input";

/**
 * 发送前的本地校验。
 *
 * 这里守的是两句必须同时成立的规则：
 * 1. 外部会话的执行交给外部智能体，它没有内部模型配置——不能因为 apiConfigId 为空就把消息吞掉；
 * 2. 内置会话缺模型、缺执行者时，必须把原因交回界面，不能静默 return null。
 */
function setup(options: {
  apiConfigId: string;
  agentId: string;
  isExternalSession?: () => boolean;
}) {
  const blocked: string[] = [];
  const input = useChatFlowSendInput({
    chatInput: ref("你好"),
    clipboardImages: ref([]),
    selectedMentions: ref([]),
    latestUserText: ref(""),
    latestUserImages: ref([]),
    getSession: () => ({ apiConfigId: options.apiConfigId, agentId: options.agentId }),
    getConversationId: () => "conv-1",
    isExternalSession: options.isExternalSession,
    onSendBlocked: (reason) => blocked.push(reason),
    buildQueuedAttachmentPayload: () => [],
    buildImageAttachmentPayload: () => [],
    mergeAttachmentPayloads: (primary) => primary,
  });
  return { input, blocked };
}

describe("外部会话的发送校验", () => {
  it("外部会话没有内部 apiConfigId 也能发出", () => {
    const { input, blocked } = setup({
      apiConfigId: "",
      agentId: "agent-external",
      isExternalSession: () => true,
    });
    const prepared = input.prepareSendInput();
    expect(prepared).not.toBeNull();
    expect(prepared?.sendSession.agentId).toBe("agent-external");
    expect(prepared?.plainText).toBe("你好");
    expect(blocked).toEqual([]);
  });

  it("内置会话缺模型时返回 null 并说明原因，不是静默丢弃", () => {
    const { input, blocked } = setup({ apiConfigId: "", agentId: "agent-builtin" });
    expect(input.prepareSendInput()).toBeNull();
    expect(blocked).toHaveLength(1);
    expect(blocked[0]).toContain("模型");
  });

  it("没有绑定智能体时同样要有可见原因", () => {
    const { input, blocked } = setup({ apiConfigId: "api-1", agentId: "" });
    expect(input.prepareSendInput()).toBeNull();
    expect(blocked).toHaveLength(1);
    expect(blocked[0]).toContain("智能体");
  });

  it("内置会话配置齐全时照常发出", () => {
    const { input, blocked } = setup({ apiConfigId: "api-1", agentId: "agent-builtin" });
    expect(input.prepareSendInput()).not.toBeNull();
    expect(blocked).toEqual([]);
  });
});
