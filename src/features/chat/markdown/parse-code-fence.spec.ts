import { describe, expect, it } from "vitest";
import { IncrementalMarkdownBlockParser } from "./incremental-markdown";
import { parseMarkdownBlocks, type MarkdownBlock } from "./parse-markdown";

function codeBlocks(blocks: MarkdownBlock[]) {
  return blocks.filter((block): block is Extract<MarkdownBlock, { type: "code" }> => block.type === "code");
}

function stripKeys(blocks: MarkdownBlock[]): unknown[] {
  return blocks.map((block) => {
    const { key: _key, ...rest } = block;
    return rest;
  });
}

describe("code fence 嵌套", () => {
  it("四反引号容器不被内部三反引号提前闭合，整段仍是一个 code block", () => {
    const input = [
      "````",
      "```rust",
      "let a = 1;",
      "```",
      "",
      "```mermaid",
      "graph TD;",
      "```",
      "````",
      "尾段",
    ].join("\n");

    const blocks = parseMarkdownBlocks(input);
    const codes = codeBlocks(blocks);
    expect(codes).toHaveLength(1);
    // 容器行没有 info string，lang 必须为空
    expect(codes[0].lang).toBe("");
    // 内部三反引号块作为正文保留在代码内容里
    expect(codes[0].text).toContain("```rust");
    expect(codes[0].text).toContain("```mermaid");
    expect(codes[0].text).toContain("graph TD;");
    // 容器闭合之后的内容回到普通块
    expect(blocks.some((block) => block.type === "paragraph" && block.text.includes("尾段"))).toBe(true);
  });

  it("三反引号开、三反引号闭的既有行为不变", () => {
    const blocks = parseMarkdownBlocks(["```ts", "const a = 1;", "```"].join("\n"));
    const codes = codeBlocks(blocks);
    expect(codes).toHaveLength(1);
    expect(codes[0].lang).toBe("ts");
    expect(codes[0].text).toBe("const a = 1;");
  });

  it("比开启围栏更短的反引号行留在代码内容里，不当闭合", () => {
    const input = ["`````", "```", "````", "`````"].join("\n");
    const codes = codeBlocks(parseMarkdownBlocks(input));
    expect(codes).toHaveLength(1);
    expect(codes[0].text).toBe(["```", "````"].join("\n"));
  });

  it("带 info string 的围栏行不能闭合容器", () => {
    const input = ["````", "```rust", "let a = 1;", "````"].join("\n");
    const codes = codeBlocks(parseMarkdownBlocks(input));
    expect(codes).toHaveLength(1);
    expect(codes[0].text).toContain("```rust");
    expect(codes[0].text).toContain("let a = 1;");
  });

  it("流式增量解析与整篇解析同口径", () => {
    const input = [
      "前言",
      "",
      "````",
      "```rust",
      "let a = 1;",
      "```",
      "````",
      "",
      "结尾",
    ].join("\n");

    const parser = new IncrementalMarkdownBlockParser();
    // 逐行追加，校验每一帧都不把容器提前闭合
    const accumulated: string[] = [];
    for (const line of input.split("\n")) {
      accumulated.push(line);
      const blocks = parser.parse(accumulated.join("\n"));
      const codes = codeBlocks(blocks);
      expect(codes.length).toBeLessThanOrEqual(1);
      if (codes.length === 1) {
        expect(codes[0].lang).toBe("");
      }
    }

    expect(stripKeys(parser.parse(input))).toEqual(stripKeys(parseMarkdownBlocks(input)));
  });
});
