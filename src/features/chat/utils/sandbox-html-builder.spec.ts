import { describe, expect, it } from "vitest";
import {
  buildSandboxSrcdoc,
  isInteractiveHtmlLang,
  isPlainHtmlLang,
} from "./sandbox-html-builder";

describe("isInteractiveHtmlLang", () => {
  it("只识别 html-widget", () => {
    expect(isInteractiveHtmlLang("html-widget")).toBe(true);
    expect(isInteractiveHtmlLang("HTML-Widget")).toBe(true);
  });

  it("不识别普通 html 或其他语言", () => {
    expect(isInteractiveHtmlLang("html")).toBe(false);
    expect(isInteractiveHtmlLang("svg")).toBe(false);
    expect(isInteractiveHtmlLang("")).toBe(false);
    expect(isInteractiveHtmlLang("htmlx-widget")).toBe(false);
  });
});

describe("isPlainHtmlLang", () => {
  it("识别 html / htm", () => {
    expect(isPlainHtmlLang("html")).toBe(true);
    expect(isPlainHtmlLang("HTM")).toBe(true);
  });

  it("不识别 html-widget", () => {
    expect(isPlainHtmlLang("html-widget")).toBe(false);
  });
});

describe("buildSandboxSrcdoc", () => {
  it("为裸片段补齐文档骨架", () => {
    const out = buildSandboxSrcdoc("<div>hi</div>");
    expect(out).toContain("<!DOCTYPE html>");
    expect(out).toContain("<div>hi</div>");
  });

  it("注入零外部依赖的 CSP", () => {
    const out = buildSandboxSrcdoc(
      '<!DOCTYPE html><html><head></head><body><p>x</p></body></html>',
    );
    expect(out).toContain("Content-Security-Policy");
    expect(out).toContain("default-src 'none'");
    expect(out).toContain("script-src 'unsafe-inline'");
    expect(out).not.toContain("https://");
  });

  it("替换已有 CSP meta", () => {
    const out = buildSandboxSrcdoc(
      '<html><head><meta http-equiv="Content-Security-Policy" content="default-src *"></head><body>x</body></html>',
    );
    expect(out).toContain("default-src 'none'");
    expect(out).not.toContain("default-src *");
  });

  it("注入固定透明底座", () => {
    const out = buildSandboxSrcdoc("<p>x</p>");
    expect(out).toContain("color-scheme: light dark");
    expect(out).toContain("background: transparent");
    expect(out).toContain("font-size: ");
    expect(out).toContain("13px;");
  });

  it("注入 Bridge 脚本，高度与错误都用规范里的消息", () => {
    const out = buildSandboxSrcdoc("<p>x</p>");
    expect(out).toContain("widget-resize");
    expect(out).toContain("widget-error");
    expect(out).toContain("data-pai-bridge");
  });

  it("空输入返回空串", () => {
    expect(buildSandboxSrcdoc("   ")).toBe("");
  });
});
