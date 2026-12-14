import { describe, expect, it } from "vitest";
import { parseInlineSegments } from "./parse-markdown";
import { findNextMarkdownAutoLink } from "./markdown-auto-link";

describe("Markdown 自动链接", () => {
  it("识别尖括号包裹的 URL、file URI 与 Windows 文件路径", () => {
    const input = "<https://example.com/docs?q=1> <file:///E:/My%20Project/readme.md> <E:/My Project/readme.md:12>";

    expect(parseInlineSegments(input)).toEqual([
      { type: "link", text: "https://example.com/docs?q=1", href: "https://example.com/docs?q=1" },
      { type: "text", text: " " },
      { type: "link", text: "file:///E:/My%20Project/readme.md", href: "file:///E:/My%20Project/readme.md" },
      { type: "text", text: " " },
      { type: "link", text: "E:/My Project/readme.md:12", href: "E:/My Project/readme.md:12" },
    ]);
  });

  it("不会将尖括号 URL 后的空格正文吞入链接", () => {
    expect(findNextMarkdownAutoLink("<https://example.com 后文>", 0)).toBeNull();
  });

  it("裸 URL 遇全角标点即止，不吞后面的中文正文", () => {
    const input = "地址是 http://127.0.0.1:5173/，后端和首页都返回 200。";
    const match = findNextMarkdownAutoLink(input, 0);
    expect(match).toEqual({
      start: 4,
      end: 4 + "http://127.0.0.1:5173/".length,
      href: "http://127.0.0.1:5173/",
    });
    expect(input.slice(match!.end, match!.end + 2)).toBe("，后");
  });

  it("裸 URL 尾部的半角句读留在正文里", () => {
    expect(findNextMarkdownAutoLink("see https://example.com, and", 0)).toEqual({
      start: 4,
      end: 23,
      href: "https://example.com",
    });
    expect(findNextMarkdownAutoLink("https://example.com.", 0)).toEqual({
      start: 0,
      end: 19,
      href: "https://example.com",
    });
  });

  it("保留裸 URL 的既有自动链接行为，并允许尖括号目标包含右括号", () => {
    expect(findNextMarkdownAutoLink("见 https://example.com/a(b)，以及 <https://example.com/a(b)>", 0)).toEqual({
      start: 2,
      end: 23,
      href: "https://example.com/a",
    });
    expect(findNextMarkdownAutoLink("见 https://example.com/a(b)，以及 <https://example.com/a(b)>", 23)).toEqual({
      start: 30,
      end: 56,
      href: "https://example.com/a(b)",
    });
  });
});
