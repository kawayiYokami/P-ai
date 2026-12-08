export type ToolCallResultStatus = {
  isDenied: boolean;
  isFailed: boolean;
  blockedReason?: string;
  message?: string;
};

const toolCallStatusCache = new Map<string, ToolCallResultStatus>();
const STATUS_CACHE_MAX = 200;

export function parseToolCallResultStatus(resultText?: string): ToolCallResultStatus {
  const text = String(resultText || "").trim();
  if (!text) {
    return { isDenied: false, isFailed: false };
  }
  const cached = toolCallStatusCache.get(text);
  if (cached) return cached;

  let status: ToolCallResultStatus;
  try {
    const data = JSON.parse(text);
    if (typeof data === "object" && data !== null) {
      const ok = data.ok;
      const approved = data.approved;
      const blockedReason = String(data.blockedReason || "");
      const isDenied = approved === false
        || blockedReason.includes("denied")
        || blockedReason === "rejected"
        || blockedReason.includes("refused");
      const isFailed = ok === false
        || isDenied
        || !!data.error
        || (typeof data.exitCode === "number" && data.exitCode !== 0);
      status = {
        isDenied,
        isFailed,
        blockedReason: blockedReason || undefined,
        message: String(data.message || data.error || data.failure?.message || "").trim() || undefined,
      };
    } else {
      status = { isDenied: false, isFailed: false };
    }
  } catch {
    if (text.startsWith("Error:") || text.startsWith("error:")) {
      status = { isDenied: false, isFailed: true, message: text };
    } else {
      status = { isDenied: false, isFailed: false };
    }
  }

  if (toolCallStatusCache.size >= STATUS_CACHE_MAX) {
    const firstKey = toolCallStatusCache.keys().next().value;
    if (firstKey !== undefined) toolCallStatusCache.delete(firstKey);
  }
  toolCallStatusCache.set(text, status);
  return status;
}
