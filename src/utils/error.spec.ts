import { describe, expect, it } from "vitest";
import { formatI18nError } from "./error";

type TranslateCall = { key: string; params?: Record<string, unknown> };

function createTranslator() {
  const calls: TranslateCall[] = [];
  const translate = (key: string, params?: Record<string, unknown>) => {
    calls.push({ key, params });
    const reason = typeof params?.reason === "string" ? params.reason : "";
    const err = typeof params?.err === "string" ? params.err : "";
    return `[${key}|${reason}|${err}]`;
  };
  return { calls, translate };
}

function friendlyFor(error: unknown): string {
  const { calls, translate } = createTranslator();
  formatI18nError(translate, "status.fallbackKey", error);
  const friendlyCall = calls.find((call) => call.key === "status.requestFriendlyWithRaw");
  return friendlyCall ? String(friendlyCall.params?.reason) : "";
}

function resolveKeyFor(error: unknown): string {
  const { calls, translate } = createTranslator();
  formatI18nError(translate, "status.fallbackKey", error);
  const knownCall = calls.find(
    (call) =>
      call.key !== "status.fallbackKey"
      && call.key !== "status.requestUnknownReason"
      && call.key !== "status.requestFriendlyWithRaw",
  );
  if (!knownCall) return "";
  if (knownCall.key === "status.requestAbortedByUser") return knownCall.key;
  const friendly = friendlyFor(error);
  return friendly.slice(1, friendly.indexOf("|"));
}

describe("formatI18nError", () => {
  it("识别用户中止", () => {
    const { translate } = createTranslator();
    expect(formatI18nError(translate, "status.fallbackKey", "CHAT_ABORTED_BY_USER")).toBe(
      "[status.requestAbortedByUser||]",
    );
    expect(resolveKeyFor("CHAT_ABORTED_BY_USER")).toBe("status.requestAbortedByUser");
  });

  it("识别 429 限流", () => {
    expect(resolveKeyFor("HTTP 429")).toBe("status.requestRateLimited");
    expect(resolveKeyFor("Error 429: too many requests")).toBe("status.requestRateLimited");
    expect(resolveKeyFor("Rate limit exceeded")).toBe("status.requestRateLimited");
    expect(resolveKeyFor("quota exceeded")).toBe("status.requestRateLimited");
  });

  it("识别 503 服务不可用", () => {
    expect(resolveKeyFor("HTTP 503")).toBe("status.requestServiceUnavailable");
    expect(resolveKeyFor("Service Unavailable")).toBe("status.requestServiceUnavailable");
    expect(resolveKeyFor("server overloaded")).toBe("status.requestServiceUnavailable");
  });

  it("识别鉴权与权限错误", () => {
    expect(resolveKeyFor("HTTP 401")).toBe("status.requestUnauthorized");
    expect(resolveKeyFor("invalid api key")).toBe("status.requestUnauthorized");
    expect(resolveKeyFor("HTTP 403")).toBe("status.requestForbidden");
    expect(resolveKeyFor("permission denied")).toBe("status.requestForbidden");
  });

  it("识别超时与网络错误", () => {
    expect(resolveKeyFor("request timed out")).toBe("status.requestTimedOut");
    expect(resolveKeyFor("ETIMEDOUT")).toBe("status.requestTimedOut");
    expect(resolveKeyFor("failed to fetch")).toBe("status.requestNetworkError");
    expect(resolveKeyFor("ECONNRESET")).toBe("status.requestNetworkError");
  });

  it("识别模型不可用", () => {
    expect(resolveKeyFor("HTTP 404")).toBe("status.requestModelUnavailable");
    expect(resolveKeyFor("model not found")).toBe("status.requestModelUnavailable");
  });

  it("识别上下文过长", () => {
    expect(resolveKeyFor("maximum context length exceeded")).toBe("status.requestContextTooLong");
    expect(resolveKeyFor("prompt is too long")).toBe("status.requestContextTooLong");
  });

  it("识别余额不足", () => {
    expect(resolveKeyFor("insufficient_quota")).toBe("status.requestInsufficientBalance");
    expect(resolveKeyFor("billing issue")).toBe("status.requestInsufficientBalance");
    expect(resolveKeyFor("Your balance is low")).toBe("status.requestInsufficientBalance");
    expect(resolveKeyFor("payment required")).toBe("status.requestInsufficientBalance");
  });

  it("识别服务维护", () => {
    expect(resolveKeyFor("service under maintenance")).toBe("status.requestServiceMaintenance");
    expect(resolveKeyFor("temporarily unavailable")).toBe("status.requestServiceMaintenance");
    expect(resolveKeyFor("try again later")).toBe("status.requestServiceMaintenance");
  });

  it("未知错误走回退", () => {
    const { calls, translate } = createTranslator();
    const result = formatI18nError(translate, "status.fallbackKey", "some mysterious failure");
    expect(result).toBe("[status.fallbackKey||some mysterious failure]");
    expect(calls.map((call) => call.key)).toEqual(["status.fallbackKey"]);
  });

  it("通用错误文本先翻译为未知原因", () => {
    const { calls, translate } = createTranslator();
    const result = formatI18nError(translate, "status.fallbackKey", "unknown");
    expect(result.startsWith("[status.fallbackKey||")).toBe(true);
    expect(calls[0]?.key).toBe("status.requestUnknownReason");
  });

  it("状态码边界匹配不误伤更长数字", () => {
    expect(resolveKeyFor("error 14290")).toBe("");
    expect(resolveKeyFor("error 4290")).toBe("");
    expect(resolveKeyFor("429")).toBe("status.requestRateLimited");
  });
});
