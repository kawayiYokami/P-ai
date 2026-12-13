import { describe, expect, it } from "vitest";
import {
  applyAfterDelete,
  applyNumberedListKeydown,
  formatNumberedListPrefix,
  parseNumberedListPrefix,
} from "./numbered-list";

function enter(text: string, cursor: number, allowed = true) {
  return applyNumberedListKeydown({
    text,
    selectionStart: cursor,
    selectionEnd: cursor,
    key: "Enter",
    allowed,
  });
}

function backspace(text: string, cursor: number, allowed = true) {
  return applyNumberedListKeydown({
    text,
    selectionStart: cursor,
    selectionEnd: cursor,
    key: "Backspace",
    allowed,
  });
}

function afterDelete(text: string, cursor: number, allowed = true) {
  return applyAfterDelete({ text, cursor, allowed });
}

describe("parseNumberedListPrefix", () => {
  it("识别 `1. ` 英文点号前缀", () => {
    expect(parseNumberedListPrefix("1. 第一条")).toMatchObject({
      number: 1,
      punctuation: ".",
      trailingSpace: true,
      length: 3,
    });
  });

  it("识别 `1) ` 英文右括号前缀", () => {
    expect(parseNumberedListPrefix("12) abc")).toMatchObject({
      number: 12,
      punctuation: ")",
      trailingSpace: true,
    });
  });

  it("识别 `1、` 中文顿号前缀（无尾随空格）", () => {
    expect(parseNumberedListPrefix("3、abc")).toMatchObject({
      number: 3,
      punctuation: "、",
      trailingSpace: false,
      length: 2,
    });
  });

  it("识别 `1）` 全角右括号前缀", () => {
    expect(parseNumberedListPrefix("4）abc")).toMatchObject({
      number: 4,
      punctuation: "）",
      trailingSpace: false,
    });
  });

  it("识别 `（1）` 全角括号包住数字的前缀", () => {
    const prefix = parseNumberedListPrefix("（5）abc");
    expect(prefix).toMatchObject({ number: 5, opener: "（", punctuation: "）", length: 3 });
  });

  it("保留行首缩进并计入前缀长度", () => {
    expect(parseNumberedListPrefix("  2. abc")).toMatchObject({
      indent: "  ",
      number: 2,
      length: 5,
    });
  });

  it("中文数字不识别", () => {
    expect(parseNumberedListPrefix("一、abc")).toBeNull();
  });

  it("无标点或无数字的行不是序号行", () => {
    expect(parseNumberedListPrefix("abc")).toBeNull();
    expect(parseNumberedListPrefix("1abc")).toBeNull();
    expect(parseNumberedListPrefix("第1章")).toBeNull();
  });

  it("formatNumberedListPrefix 按原形态拼回", () => {
    const dun = parseNumberedListPrefix("3、abc");
    expect(dun && formatNumberedListPrefix(dun, 4)).toBe("4、");
    const both = parseNumberedListPrefix("（2） abc");
    expect(both && formatNumberedListPrefix(both, 10)).toBe("（10） ");
  });
});

describe("Enter 续号（验收 1、2）", () => {
  it("验收 1：`1. 第一条` 后回车出现 `2. ` 且光标在后面", () => {
    const result = enter("1. 第一条", "1. 第一条".length);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("1. 第一条\n2. ");
    expect(result.cursor).toBe(result.text.length);
  });

  it("验收 2：`1、` 开头回车给 `2、`", () => {
    const result = enter("1、第一条", "1、第一条".length);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("1、第一条\n2、");
    expect(result.cursor).toBe(result.text.length);
  });

  it("`1) ` 与 `1）`、`（1）` 形态同样续号", () => {
    expect(enter("1) 第一条", 8).text).toBe("1) 第一条\n2) ");
    expect(enter("1）第一条", 5).text).toBe("1）第一条\n2）");
    expect(enter("（1）第一条", 6).text).toBe("（1）第一条\n（2）");
  });

  it("缩进沿用：新行带相同缩进", () => {
    const result = enter("  1. 第一条", "  1. 第一条".length);
    expect(result.text).toBe("  1. 第一条\n  2. ");
    expect(result.cursor).toBe(result.text.length);
  });

  it("光标在正文中部：拆行续号，后半留在新行正文", () => {
    // 光标在 `1. ab|cd` 的 `ab` 后
    const result = enter("1. abcd", 5);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("1. ab\n2. cd");
    expect(result.cursor).toBe("1. ab\n2. ".length);
  });

  it("列表中间拆行：新行取下一号，其后各项顺延避免重号", () => {
    const text = "1. a\n2. b\n3. c";
    const cursor = "1. a\n2. b".length; // 第二项行末
    const result = enter(text, cursor);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("1. a\n2. b\n3. \n4. c");
    expect(result.cursor).toBe("1. a\n2. b\n3. ".length);
  });

  it("验收 4：空项按回车清掉前缀回到普通行，不续号", () => {
    const result = enter("1. ", 3);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("");
    expect(result.cursor).toBe(0);
  });

  it("多行中空项回车：只清该行前缀，其后不重排", () => {
    const text = "1. a\n2. \n3. c";
    const result = enter(text, "1. a\n2. ".length);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("1. a\n\n3. c");
    expect(result.cursor).toBe("1. a\n".length);
  });
});

describe("Enter 不干扰（验收 5 的选区部分与规格 5）", () => {
  it("非列表行回车不触发", () => {
    const result = enter("hello", 5);
    expect(result.handled).toBe(false);
    expect(result.text).toBe("hello");
  });

  it("光标还在前缀内部（改序号时）回车不触发", () => {
    const result = enter("1. abc", 1);
    expect(result.handled).toBe(false);
  });

  it("有选区时回车不触发续号", () => {
    const result = applyNumberedListKeydown({
      text: "1. abc",
      selectionStart: 3,
      selectionEnd: 5,
      key: "Enter",
      allowed: true,
    });
    expect(result.handled).toBe(false);
    expect(result.text).toBe("1. abc");
  });

  it("验收 6（纯函数层）：allowed=false 时一切不触发，文本与光标原样", () => {
    const result = enter("1. 第一条", "1. 第一条".length, false);
    expect(result.handled).toBe(false);
    expect(result.text).toBe("1. 第一条");
    expect(result.cursor).toBe("1. 第一条".length);
  });
});

describe("Backspace 退格退出（验收 5）", () => {
  it("验收 5：光标紧跟前缀末尾按退格，整段前缀删除", () => {
    const result = backspace("1. abc", 3);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("abc");
    expect(result.cursor).toBe(0);
  });

  it("整行只剩前缀时退格同样整段删前缀，其后不重排", () => {
    const text = "1. a\n2. \n3. c";
    const result = backspace(text, "1. a\n2. ".length);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("1. a\n\n3. c");
    expect(result.cursor).toBe("1. a\n".length);
  });

  it("光标在正文中退格不代劳（放行默认删除，之后走重排）", () => {
    const result = backspace("1. abc", 5);
    expect(result.handled).toBe(false);
    expect(result.text).toBe("1. abc");
  });

  it("非列表行退格不触发", () => {
    expect(backspace("abc", 2).handled).toBe(false);
  });

  it("allowed=false 时退格不触发（验收 6 纯函数层）", () => {
    const result = backspace("1. abc", 3, false);
    expect(result.handled).toBe(false);
    expect(result.text).toBe("1. abc");
  });
});

describe("删项后重排（验收 3）", () => {
  it("验收 3：三项删掉第二项，第三项从 `3. ` 变 `2. `", () => {
    // 删除已由浏览器完成后的文本与光标（选中第二项整行删掉，光标落在第一项行末）
    const result = afterDelete("1. a\n3. c", "1. a".length);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("1. a\n2. c");
    expect(result.cursor).toBe("1. a".length);
  });

  it("删掉正文最后一个字：只剩前缀不连带清前缀（下一步退格在 keydown 清）", () => {
    const text = "1. a\n2. \n3. c";
    const result = afterDelete(text, "1. a\n2. ".length);
    expect(result.handled).toBe(false);
    expect(result.text).toBe(text);
  });

  it("中间隔非列表行断开：不跨段重排，只在后段内重排", () => {
    const text = "1. a\n普通行\n5. c\n7. d";
    const result = afterDelete(text, text.length);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("1. a\n普通行\n5. c\n6. d");
  });

  it("前缀风格不同即断块：顿号行之后点号行不被连带重排", () => {
    const text = "1. a\n2、b\n9. c";
    const result = afterDelete(text, text.length);
    expect(result.handled).toBe(false);
    expect(result.text).toBe(text);
  });

  it("序号本就连续时不动文本（验收 7 纯函数层：粘贴进来的连续序号原样）", () => {
    const text = "1. a\n2. b\n3. c";
    const result = afterDelete(text, "1. a\n2. b".length);
    expect(result.handled).toBe(false);
    expect(result.text).toBe(text);
  });

  it("重排跨位数边界时光标跟随正文相对位置（`10. ` 变 `9. `）", () => {
    const text = "8. a\n10. cx\n11. d";
    const cursor = "8. a\n10. c".length; // 第二项正文中 `c` 与 `x` 之间
    const result = afterDelete(text, cursor);
    expect(result.handled).toBe(true);
    expect(result.text).toBe("8. a\n9. cx\n10. d");
    // 光标仍在 `c` 与 `x` 之间（正文相对位置不变）
    expect(result.text[result.cursor - 1]).toBe("c");
    expect(result.text[result.cursor]).toBe("x");
    // 光标行号不变
    expect(result.text.slice(0, result.cursor).split("\n").length).toBe(2);
  });

  it("非列表行上做删除后处理：原样返回", () => {
    const result = afterDelete("abc\ndef", 5);
    expect(result.handled).toBe(false);
    expect(result.text).toBe("abc\ndef");
  });

  it("allowed=false 时不重排（验收 6 纯函数层）", () => {
    const result = afterDelete("1. a\n3. c", "1. a".length, false);
    expect(result.handled).toBe(false);
    expect(result.text).toBe("1. a\n3. c");
  });
});
