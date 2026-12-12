import { describe, expect, it } from "vitest";
import {
  formatConsoleText,
  formatConsoleTime,
  formatEvalText,
  formatNetworkText,
  formatSnapshotText,
  truncateToolText,
} from "./browser-preview-tools";

/**
 * 只锁「文本长什么样」。抽屉的展开、切换、空态一律真机点着看。
 */
describe("browser-preview-tools", () => {
  it("快照一行一个节点：uid 打头，role 与引号包裹的 name 跟上，有值才带 =", () => {
    const text = formatSnapshotText([
      { uid: "1", role: "document", name: "" },
      { uid: "1-3", role: "button", name: "提交", value: "" },
      { uid: "1-4", role: "textbox", name: "搜索", value: "周报" },
      { uid: "1-5", role: "checkbox", name: "同意", checked: true },
      { uid: "1-6", role: "checkbox", name: "订阅", checked: false },
    ]);
    expect(text.split("\n")).toEqual([
      "1  document",
      '1-3  button  "提交"',
      '1-4  textbox  "搜索"  = 周报',
      '1-5  checkbox  "同意"  checked',
      '1-6  checkbox  "订阅"',
    ]);
    expect(formatSnapshotText([])).toBe("");
    expect(formatSnapshotText(null)).toBe("");
  });

  it("控制台按 [级别] 时间 文本拼行，级别小写也放大写，缺项不留空位", () => {
    const text = formatConsoleText([
      { level: "warn", text: "deprecated", ts: 0 },
      { level: "", text: "no level" },
      { text: "no level no ts" },
    ]);
    const lines = text.split("\n");
    expect(lines[0]).toBe("[WARN] deprecated");
    expect(lines[1]).toBe("no level");
    expect(lines[2]).toBe("no level no ts");
    expect(formatConsoleText([])).toBe("");
  });

  it("控制台时间只认得出就转 HH:MM:SS，认不出原样留着", () => {
    const stamp = new Date(2026, 11, 12, 9, 5, 3).getTime();
    expect(formatConsoleTime(stamp)).toBe("09:05:03");
    // 秒级时间戳也认（小于 1e12 当秒处理）
    expect(formatConsoleTime(Math.floor(stamp / 1000))).toBe("09:05:03");
    expect(formatConsoleTime("2026-12-12 09:05:03")).toBe("2026-12-12 09:05:03");
    expect(formatConsoleTime(undefined)).toBe("");
  });

  it("网络列表没有状态码时写 pending，不写空格", () => {
    const text = formatNetworkText([
      { requestId: "12.3", method: "get", url: "https://a.test/x", status: 200 },
      { requestId: "", method: "", url: "https://a.test/y" },
    ]);
    expect(text.split("\n")).toEqual([
      "200 GET #12.3 https://a.test/x",
      "pending https://a.test/y",
    ]);
  });

  it("求值结果：字符串原样、对象走缩进 JSON、undefined 给空串", () => {
    expect(formatEvalText("派师傅")).toBe("派师傅");
    expect(formatEvalText(42)).toBe("42");
    expect(formatEvalText(null)).toBe("null");
    expect(formatEvalText(undefined)).toBe("");
    expect(formatEvalText({ a: 1 })).toBe('{\n  "a": 1\n}');
  });

  it("超长文本截断并报出原始字数", () => {
    const text = truncateToolText("x".repeat(30), 10);
    expect(text).toContain("…（已截断，共 30 字）");
    expect(text.startsWith("x".repeat(10))).toBe(true);
    expect(truncateToolText("short", 10)).toBe("short");
  });
});
