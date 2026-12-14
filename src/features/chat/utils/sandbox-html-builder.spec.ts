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

  it("显式传入深色主题令牌时，注入对应 CSS 变量并在 head 末尾固定 color-scheme", () => {
    const out = buildSandboxSrcdoc(
      "<!DOCTYPE html><html><head><style>html, body { color-scheme: light dark; }</style></head><body><p>hi</p></body></html>",
      {
        isDark: true,
        textPrimary: "#ffffff",
        textSecondary: "color-mix(in oklab, #ffffff 70%, transparent)",
        surfaceCard: "color-mix(in oklab, #ffffff 6%, transparent)",
        surfaceHover: "color-mix(in oklab, #ffffff 11%, transparent)",
        borderSubtle: "color-mix(in oklab, #ffffff 18%, transparent)",
      },
    );
    expect(out).toContain("--text-primary: #ffffff;");
    expect(out).toContain("--text-secondary:");
    expect(out).toContain("--surface-card:");
    expect(out).toContain("--surface-hover:");
    expect(out).toContain("--border-subtle:");
    expect(out).toContain("color: var(--text-primary);");
    expect(out).toContain("data-pai-theme-override");
    expect(out).toContain(":root, html, body { color-scheme: dark; }");
    expect(out).toContain("widget-theme");
  });

  it("清洗主题令牌中的危险字符，避免样式注入", () => {
    const out = buildSandboxSrcdoc("<p>x</p>", {
      isDark: false,
      textPrimary: "#111;</style><script>alert(1)</script>",
    });
    expect(out).not.toContain("<script>alert(1)</script>");
  });
});
