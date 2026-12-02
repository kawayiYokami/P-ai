import { describe, expect, it } from "vitest";
import { isExternalAgentSession } from "./external-agent-session";

/**
 * 守卫：外部 CLI 执行的会话不能再摆 PAI 内部模型选择器。
 *
 * 判据只有一条——会话绑定的智能体在外部名单里。这条链断过的表现是
 * 「界面照旧显示内部模型」，所以这里的用例都钉住「什么时候必须为真、什么时候必须为假」，
 * 而不是钉住某个函数怎么实现。
 */
describe("isExternalAgentSession", () => {
  it("会话绑定的智能体在外部名单里时为真", () => {
    expect(isExternalAgentSession({ agentId: "ext-opencode", externalAgentIds: ["ext-opencode"] })).toBe(true);
  });

  it("外部名单里混着内置智能体时不影响判定", () => {
    expect(isExternalAgentSession({
      agentId: "ext-qoder",
      externalAgentIds: ["agent-builtin", "ext-qoder", "agent-custom"],
    })).toBe(true);
  });

  it("会话绑定的智能体不在外部名单里时为假", () => {
    expect(isExternalAgentSession({ agentId: "agent-builtin", externalAgentIds: ["ext-opencode"] })).toBe(false);
  });

  it("id 两侧多余空白不影响判定", () => {
    expect(isExternalAgentSession({ agentId: " ext-opencode ", externalAgentIds: ["ext-opencode"] })).toBe(true);
  });

  it("拿不到外部名单时按内置渲染，不假设会话是外部的", () => {
    expect(isExternalAgentSession({ agentId: "ext-opencode", externalAgentIds: [] })).toBe(false);
    expect(isExternalAgentSession({ agentId: "ext-opencode" })).toBe(false);
    expect(isExternalAgentSession({ agentId: "ext-opencode", externalAgentIds: null })).toBe(false);
  });

  it("会话还没有执行者时按内置渲染", () => {
    expect(isExternalAgentSession({ agentId: "", externalAgentIds: ["ext-opencode"] })).toBe(false);
    expect(isExternalAgentSession({ agentId: null, externalAgentIds: ["ext-opencode"] })).toBe(false);
  });
});
