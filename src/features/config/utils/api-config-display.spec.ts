import { describe, expect, it } from "vitest";
import {
  apiConfigDisplayName,
  formatApiConfigOptionLabel,
  formatEndpointDisplay,
  normalizeRawReasoningEffortValue,
  normalizeReasoningEffortValue,
  rawReasoningEffortDisplayLabel,
  reasoningEffortDisplayLabel,
  reasoningEffortsForRequestFormat,
  sortRawReasoningEffortValues,
} from "./api-config-display";

describe("formatApiConfigOptionLabel", () => {
  it("应以 reasoningEffort 实时补全历史 name 缺失的思维等级，并使用中点分隔", () => {
    expect(formatApiConfigOptionLabel({
      name: "cpa/gpt-5.5",
      model: "gpt-5.5",
      reasoningEffort: "medium",
    })).toBe("cpa · gpt-5.5 · 中");
  });

  it("显示名存在时优先用显示名替换模型名本体", () => {
    expect(formatApiConfigOptionLabel({
      name: "cpa/gpt-5.5 · 中",
      model: "gpt-5.5",
      displayName: "鲸鱼妹",
      reasoningEffort: "medium",
    })).toBe("cpa · 鲸鱼妹 · 中");
  });

  it("应仅在聊天显示时把供应商和模型的斜杠改为中点", () => {
    const name = apiConfigDisplayName("惹", "gpt-5.6-terra", "high");
    expect(name).toBe("惹/gpt-5.6-terra · 高");
    expect(formatApiConfigOptionLabel({
      name,
      model: "gpt-5.6-terra",
      reasoningEffort: "high",
    })).toBe("惹 · gpt-5.6-terra · 高");
  });

  it("紧凑显示时供应商最多保留两个字符", () => {
    expect(formatApiConfigOptionLabel({
      name: "超长供应商/gpt-5.6-terra · 高",
      model: "gpt-5.6-terra",
      reasoningEffort: "high",
    }, undefined, { providerMaxCharacters: 2 })).toBe("超长 · gpt-5.6-terra · 高");
  });
});

describe("formatEndpointDisplay", () => {
  it("去掉默认的 https:// 前缀", () => {
    expect(formatEndpointDisplay("https://api.deepseek.com/v1")).toBe("api.deepseek.com/v1");
  });

  it("保留 http:// 以暴露非加密端点", () => {
    expect(formatEndpointDisplay("http://localhost:11434/v1")).toBe("http://localhost:11434/v1");
  });

  it("仅剥离开头的协议前缀，不误伤路径中的 https", () => {
    expect(formatEndpointDisplay("https://gateway.ai.cloudflare.com/v1/https://x")).toBe("gateway.ai.cloudflare.com/v1/https://x");
  });

  it("空值与空白返回空串", () => {
    expect(formatEndpointDisplay("")).toBe("");
    expect(formatEndpointDisplay(undefined)).toBe("");
    expect(formatEndpointDisplay("   ")).toBe("");
  });
});

describe("reasoningEffortsForRequestFormat 档位只由请求协议派生", () => {
  it("openai / deepseek 等文本协议给六档，不含 default 与 minimal", () => {
    expect(reasoningEffortsForRequestFormat("openai")).toEqual(["none", "low", "medium", "high", "xhigh", "max"]);
    expect(reasoningEffortsForRequestFormat("deepseek")).toEqual(["none", "low", "medium", "high", "xhigh", "max"]);
    expect(reasoningEffortsForRequestFormat("anthropic")).toEqual(["none", "low", "medium", "high", "xhigh", "max"]);
  });

  it("codex 固定五档，没有 none", () => {
    expect(reasoningEffortsForRequestFormat("codex")).toEqual(["low", "medium", "high", "xhigh", "max"]);
  });

  it("语音、嵌入、重排六个非文本协议只有 medium 一档", () => {
    const nonTextFormats = [
      "openai_tts",
      "openai_stt",
      "mimo_asr",
      "openai_embedding",
      "openai_rerank",
      "gemini_embedding",
    ];
    for (const format of nonTextFormats) {
      expect(reasoningEffortsForRequestFormat(format)).toEqual(["medium"]);
    }
  });

  it("任何协议都不再提供 minimal 与 default", () => {
    for (const format of ["openai", "codex", "gemini", "openai_tts", "openai_embedding"]) {
      const efforts = reasoningEffortsForRequestFormat(format);
      expect(efforts).not.toContain("minimal");
      expect(efforts).not.toContain("default");
    }
  });
});

describe("default 归一与 raw 原样口径", () => {
  it("普通归一：旧 default（含大小写与空白）一律读作 medium", () => {
    expect(normalizeReasoningEffortValue("default")).toBe("medium");
    expect(normalizeReasoningEffortValue("  Default ")).toBe("medium");
    expect(normalizeReasoningEffortValue("medium")).toBe("medium");
    expect(normalizeReasoningEffortValue("high")).toBe("high");
  });

  it("raw 归一：只去空白，保留 default 哨兵", () => {
    expect(normalizeRawReasoningEffortValue(" default ")).toBe("default");
    expect(normalizeRawReasoningEffortValue("high")).toBe("high");
    expect(normalizeRawReasoningEffortValue("  ")).toBe("");
  });

  it("raw 排序：default 哨兵最前，其余按常规档位序，未知值保持原序排在最后", () => {
    expect(sortRawReasoningEffortValues(["high", "turbo", "default", "low", "max", "alpha"]))
      .toEqual(["default", "low", "high", "max", "turbo", "alpha"]);
  });

  it("raw 标签：default 显示「默认」，其余沿用常规档位标签", () => {
    expect(rawReasoningEffortDisplayLabel("default")).toBe("默认");
    expect(rawReasoningEffortDisplayLabel("high")).toBe("高");
    expect(rawReasoningEffortDisplayLabel("turbo")).toBe("turbo");
    expect(reasoningEffortDisplayLabel("default")).toBe("中");
  });
});
