import { describe, expect, it } from "vitest";
import { copyRedaction, redactionExample } from "./redaction";

describe("semantic redaction examples", () => {
  it("旧规则缺少标识时不从匹配内容推断标识", () => {
    const rule = { enabled: false, kind: "literal" as const, pattern: "not_a_label" };
    const saved = copyRedaction({ builtins: [], custom: [rule, { ...rule, label: "  Demo_3 " }] });
    expect(saved.custom).toEqual([{ ...rule, label: "" }, { ...rule, label: "Demo_3" }]);
    expect(redactionExample(saved.custom[0].label)).toMatch(/^\{\{CUSTOM_[0-9a-f]{32}\}\}$/);
  });

  it("只把标识转换为大写，保留 32 位小写十六进制示意后缀", () => {
    expect(redactionExample("  \t")).toBe(redactionExample("CUSTOM"));
    expect(redactionExample("  demo_3 ")).toMatch(/^\{\{DEMO_3_[0-9a-f]{32}\}\}$/);
    expect(redactionExample("a".repeat(32))).toMatch(/^\{\{A{32}_[0-9a-f]{32}\}\}$/);
  });

  it.each(["a".repeat(33), "_a", "0a", "a b", "中文", "a-b", "ß"])("非法标识 %s 不生成示意", (label) => {
    expect(redactionExample(label)).toBeNull();
  });
});
