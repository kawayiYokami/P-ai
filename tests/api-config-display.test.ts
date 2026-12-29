import { describe, expect, it } from "vitest";

import { sortReasoningEffortValues } from "../src/features/config/utils/api-config-display";

describe("sortReasoningEffortValues", () => {
  it("keeps legal efforts in fixed order regardless of input order or checked-first bias", () => {
    // default 已废弃（读作 medium），minimal 不再受支持（按未知值排到合法档位之后）
    expect(sortReasoningEffortValues(["high", "default", "max", "low", "medium", "xhigh", "none", "minimal"])).toEqual([
      "none",
      "low",
      "medium",
      "high",
      "xhigh",
      "max",
      "minimal",
    ]);
  });

  it("does not move selected efforts ahead of capability order", () => {
    // 模拟：已勾选 high/max，能力列表为固定全集
    expect(sortReasoningEffortValues([
      "high",
      "max",
      "default",
      "none",
      "minimal",
      "low",
      "medium",
      "xhigh",
    ])).toEqual([
      "none",
      "low",
      "medium",
      "high",
      "xhigh",
      "max",
      "minimal",
    ]);
  });

  it("places unknown efforts after legal ones and keeps relative order by locale", () => {
    expect(sortReasoningEffortValues(["legacy-b", "high", "legacy-a", "default"])).toEqual([
      "medium",
      "high",
      "legacy-a",
      "legacy-b",
    ]);
  });
});
