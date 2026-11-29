import { describe, expect, it } from "vitest";
import { looksLikeInlineCodeFileHref, parseLocalFileReference } from "./local-link";

// 口径照 Codex 的 File References 规则：绝对路径、工作区相对路径、a/ b/ 前缀、
// 裸文件名/后缀；行号支持 :line[:column] 与 #Lline[Ccolumn]；不接受 URI 与行区间。
describe("looksLikeInlineCodeFileHref", () => {
  it("认 Codex 规则里列的四种形态", () => {
    expect(looksLikeInlineCodeFileHref("src/app.ts")).toBe(true);
    expect(looksLikeInlineCodeFileHref("src/app.ts:42")).toBe(true);
    expect(looksLikeInlineCodeFileHref("b/server/index.js#L10")).toBe(true);
    expect(looksLikeInlineCodeFileHref("C:\\repo\\project\\main.rs:12:5")).toBe(true);
    expect(looksLikeInlineCodeFileHref("E:/github/easy_call_ai/src/main.ts")).toBe(true);
    expect(looksLikeInlineCodeFileHref("main.rs")).toBe(true);
  });

  it("认助手空间前缀与相对前缀", () => {
    expect(looksLikeInlineCodeFileHref("{Assistant Space}/skills/x.md")).toBe(true);
    expect(looksLikeInlineCodeFileHref("./src/app.ts")).toBe(true);
    expect(looksLikeInlineCodeFileHref("../src/app.ts")).toBe(true);
  });

  it("行区间与 URI 不认", () => {
    expect(looksLikeInlineCodeFileHref("src/app.ts:10-20")).toBe(false);
    expect(looksLikeInlineCodeFileHref("src/app.ts#L10-L20")).toBe(false);
    expect(looksLikeInlineCodeFileHref("https://example.com/a.ts")).toBe(false);
    expect(looksLikeInlineCodeFileHref("file:///E:/repo/a.ts")).toBe(false);
    expect(looksLikeInlineCodeFileHref("vscode://file/E:/repo/a.ts")).toBe(false);
  });

  it("命令、配置键、色值不当路径", () => {
    expect(looksLikeInlineCodeFileHref("pnpm tauri dev")).toBe(false);
    expect(looksLikeInlineCodeFileHref("--ecall-home-card-image")).toBe(false);
    expect(looksLikeInlineCodeFileHref("base-100/50")).toBe(false);
    expect(looksLikeInlineCodeFileHref("pnpm typecheck && pnpm test")).toBe(false);
    expect(looksLikeInlineCodeFileHref("")).toBe(false);
  });

  // 后缀一律小写：大写后缀基本不是文件名，而是句中点的延伸、版本号或缩写。
  // 把它当文件会直接去调系统 opener，然后以「找不到指定的文件」收场。
  it("后缀不是全小写就不当文件", () => {
    expect(looksLikeInlineCodeFileHref("README.MD")).toBe(false);
    expect(looksLikeInlineCodeFileHref("src/App.TS")).toBe(false);
    expect(looksLikeInlineCodeFileHref("Foo.Bar")).toBe(false);
    expect(looksLikeInlineCodeFileHref("data.JSON:12")).toBe(false);
    expect(looksLikeInlineCodeFileHref("data.json:12")).toBe(true);
  });
});

describe("parseLocalFileReference", () => {
  it("两种行号写法都解析成 path/line/column", () => {
    expect(parseLocalFileReference("src/app.ts")).toEqual({ path: "src/app.ts", line: undefined, column: undefined });
    expect(parseLocalFileReference("src/app.ts:42")).toEqual({ path: "src/app.ts", line: 42, column: undefined });
    expect(parseLocalFileReference("src/app.ts:42:7")).toEqual({ path: "src/app.ts", line: 42, column: 7 });
    expect(parseLocalFileReference("src/app.ts#L42")).toEqual({ path: "src/app.ts", line: 42, column: undefined });
    expect(parseLocalFileReference("src/app.ts#L42C7")).toEqual({ path: "src/app.ts", line: 42, column: 7 });
  });

  it("Windows 盘符不会被当成行号", () => {
    // normalizeLocalLinkHref 把反斜杠统一成正斜杠，路径部分按这个口径断言
    expect(parseLocalFileReference("C:\\repo\\main.rs")).toEqual({ path: "C:/repo/main.rs", line: undefined, column: undefined });
    expect(parseLocalFileReference("C:\\repo\\main.rs:12:5")).toEqual({ path: "C:/repo/main.rs", line: 12, column: 5 });
  });
});
