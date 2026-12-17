import { describe, expect, it } from "vitest";
import { segmentDiffStats } from "./tool-review-segments";
import type { ToolReviewSegment } from "./use-chat-tool-review";

function segment(overrides: Partial<ToolReviewSegment>): ToolReviewSegment {
  return {
    path: "src/a.ts",
    action: "update",
    diffLines: [],
    ...overrides,
  };
}

describe("segmentDiffStats", () => {
  it("counts add and remove lines", () => {
    const stats = segmentDiffStats(segment({
      diffLines: [
        "@@ -10,2 +10,3 @@",
        "-old line",
        "+new line",
        "+another new line",
      ],
    }));
    expect(stats).toEqual({ add: 2, remove: 1 });
  });

  it("ignores hunk headers and context lines", () => {
    const stats = segmentDiffStats(segment({
      diffLines: [
        "@@ -1,1 +1,1 @@",
        " context",
        "+++ not a removal",
        "--- not an addition",
      ],
    }));
    expect(stats).toEqual({ add: 0, remove: 0 });
  });

  it("counts empty plus/minus lines", () => {
    const stats = segmentDiffStats(segment({
      diffLines: ["+", "-", "+x"],
    }));
    expect(stats).toEqual({ add: 2, remove: 1 });
  });

  it("handles missing diffLines", () => {
    expect(segmentDiffStats(segment({ diffLines: undefined as unknown as string[] }))).toEqual({ add: 0, remove: 0 });
  });
});
