import { describe, expect, it } from "vitest";
import { resolveExternalModelDisplay } from "./external-agent-model-display";

/**
 * 这组断言锁的是一条容易被悄悄改回去的规则：**模型与档位属于会话**。
 * 谁要是把取值优先级改回「人格配置优先」，第 1 条就会红，并直接指出退化点。
 */
describe("外部模型行显示取值", () => {
  it("会话记录过模型时用会话那份，不被人物上的默认值盖回去", () => {
    const shown = resolveExternalModelDisplay({
      conversationId: "conv-1",
      summaryBindingPresent: true,
      summaryModel: "claude-synth-sonnet",
      summaryThinkingLevel: "high",
      personaModel: "claude-synth-opus",
      personaThinkingLevel: null,
    });
    expect(shown.model).toBe("claude-synth-sonnet");
    expect(shown.thinkingLevel).toBe("high");
  });

  it("会话里显式选了外部智能体默认模型时显示默认，不回落到人格默认值", () => {
    const shown = resolveExternalModelDisplay({
      conversationId: "conv-1",
      summaryBindingPresent: true,
      summaryModel: null,
      personaModel: "claude-synth-opus",
    });
    expect(shown.model).toBeNull();
  });

  it("会话没有绑定记录时用人格默认值", () => {
    const shown = resolveExternalModelDisplay({
      conversationId: "conv-1",
      summaryBindingPresent: false,
      personaModel: "claude-synth-opus",
      personaThinkingLevel: "low",
    });
    expect(shown.model).toBe("claude-synth-opus");
    expect(shown.thinkingLevel).toBe("low");
  });

  it("宿主直接给的会话级信息优先于会话列表与人格默认", () => {
    const shown = resolveExternalModelDisplay({
      conversationId: "conv-1",
      sessionBindingPresent: true,
      sessionModel: "claude-synth-sonnet",
      summaryBindingPresent: true,
      summaryModel: "claude-synth-opus",
      personaModel: "claude-synth-opus",
    });
    expect(shown.model).toBe("claude-synth-sonnet");
  });

  it("宿主明确说「这条会话没有绑定」时以宿主为准，不再看会话列表", () => {
    // 追问面板的快照是权威来源：它说没有绑定就是没有，不能被会话列表里的值盖过去。
    const shown = resolveExternalModelDisplay({
      conversationId: "conv-1",
      sessionBindingPresent: false,
      sessionModel: null,
      summaryBindingPresent: true,
      summaryModel: "claude-synth-sonnet",
      personaModel: "claude-synth-opus",
    });
    expect(shown.model).toBe("claude-synth-opus");
  });

  it("宿主没提供这一路信息（undefined）时才走会话列表", () => {
    const shown = resolveExternalModelDisplay({
      conversationId: "conv-1",
      sessionBindingPresent: undefined,
      summaryBindingPresent: true,
      summaryModel: "claude-synth-sonnet",
      personaModel: "claude-synth-opus",
    });
    expect(shown.model).toBe("claude-synth-sonnet");
  });

  it("刚切过的本地覆盖只在同一条会话上生效", () => {
    const override = { conversationId: "conv-1", model: "claude-synth-opus", thinkingLevel: null };
    const sameConv = resolveExternalModelDisplay({
      conversationId: "conv-1",
      override,
      summaryBindingPresent: true,
      summaryModel: "claude-synth-sonnet",
    });
    const otherConv = resolveExternalModelDisplay({
      conversationId: "conv-2",
      override,
      summaryBindingPresent: true,
      summaryModel: "claude-synth-sonnet",
    });
    expect(sameConv.model).toBe("claude-synth-opus");
    expect(otherConv.model).toBe("claude-synth-sonnet");
  });

  it("只换模型时本地覆盖不带档位，档位沿用会话记录而不是变成空", () => {
    // 后端换模型默认不动档位（update_thinking_level=false），显示必须跟执行一致
    const shown = resolveExternalModelDisplay({
      conversationId: "conv-1",
      override: { conversationId: "conv-1", model: "claude-synth-opus" },
      summaryBindingPresent: true,
      summaryModel: "claude-synth-sonnet",
      summaryThinkingLevel: "high",
    });
    expect(shown.model).toBe("claude-synth-opus");
    expect(shown.thinkingLevel).toBe("high");
  });

  it("显式改档位时本地覆盖的档位生效", () => {
    const shown = resolveExternalModelDisplay({
      conversationId: "conv-1",
      override: { conversationId: "conv-1", model: "claude-synth-opus", thinkingLevel: "low" },
      summaryBindingPresent: true,
      summaryModel: "claude-synth-sonnet",
      summaryThinkingLevel: "high",
    });
    expect(shown.thinkingLevel).toBe("low");
  });
});
