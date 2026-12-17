import type { ToolReviewSegment } from "./use-chat-tool-review";

export function segmentDiffStats(segment: ToolReviewSegment): { add: number; remove: number } {
  let add = 0;
  let remove = 0;
  for (const line of segment.diffLines ?? []) {
    const normalized = String(line || "");
    if (normalized.startsWith("+") && !normalized.startsWith("++")) add += 1;
    if (normalized.startsWith("-") && !normalized.startsWith("--")) remove += 1;
  }
  return { add, remove };
}
