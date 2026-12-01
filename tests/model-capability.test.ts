import { describe, expect, it } from "vitest";

import {
  buildModelCapability,
  buildReasoningCapability,
  FALLBACK_REASONING_EFFORT_OPTIONS,
} from "../src/features/config/utils/model-capability";

describe("model capability reasoning abstraction", () => {
  it("treats reasoning false as unsupported", () => {
    expect(buildReasoningCapability({ reasoning: false, reasoningOptions: [{ type: "effort", values: ["low", "high"] }] })).toEqual({
      supportsReasoning: false,
      reasoningEffortOptions: [],
    });
  });

  it("extracts explicit effort options without forcing default when known", () => {
    // 思考等级是不透明字符串：去重但保留原始大小写（与端点 id 拼接同一口径）；已知具体档位时不强加 default
    expect(buildReasoningCapability({ reasoning: true, reasoningOptions: [{ type: "effort", values: ["Low", "high", "high"] }] })).toEqual({
      supportsReasoning: true,
      reasoningEffortOptions: ["Low", "high"],
    });
  });

  it("keeps reasoning supported and exposes only default when provider only exposes toggle", () => {
    expect(buildModelCapability({
      reasoning: true,
      reasoningOptions: [{ type: "toggle" }],
      enableTools: true,
    })).toEqual({
      contextWindowMax: undefined,
      maxOutputTokensMax: undefined,
      enableImage: undefined,
      enableVideo: undefined,
      enableAudio: undefined,
      enableTools: true,
      documentationUrl: undefined,
      reasoning: {
        supportsReasoning: true,
        reasoningEffortOptions: ["default"],
      },
    });
  });

  it("uses default plus full fallback union on cache miss", () => {
    expect(buildModelCapability({
      metadataFound: false,
    }).reasoning).toEqual({
      supportsReasoning: true,
      reasoningEffortOptions: ["default", ...FALLBACK_REASONING_EFFORT_OPTIONS],
    });
  });

  it("keeps documentation url on model capability snapshot", () => {
    expect(buildModelCapability({
      reasoning: true,
      reasoningEffortOptions: ["medium"],
      documentationUrl: "https://api-docs.deepseek.com/",
    }).documentationUrl).toBe("https://api-docs.deepseek.com/");
  });
});
