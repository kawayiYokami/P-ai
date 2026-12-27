import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { describe, expect, it } from "vitest";

const srcRoot = resolve(process.cwd(), "src");

// 标准档位：text-xs(12px) text-sm(14px) text-base(16px) ... 与 DaisyUI/Tailwind 原生字号一致。
// 任意 text-[*px] 都会绕开原生字号体系，必须禁止。
const TEXT_ARBITRARY_PX = /text-\[\s*\d+px\s*\]/;
// 行内硬写 font-size: *px 同样绕开原生令牌，样式必须走 var(--text-*)。
const FONT_SIZE_HARD_PX = /font-size\s*:\s*\d+(\.\d+)?px/;
// 旧的自定义字号令牌与类名已经移除，不允许回流。
const LEGACY_FONT_TOKEN = /--app-(?:text|chat-message-text)[a-z0-9-]*/;
const LEGACY_FONT_CLASS = /\btext-(?:micro|caption)\b/;

// 这些文件里带着「供沙箱 iframe 演示的内嵌页源码」字符串：那是被演示的独立文档，
// 拿不到宿主的 --text-* 令牌（srcdoc 是隔离文档，没有根变量），px 必须写死。
// 只豁免 font-size 这一项，text-[*px] 仍照常禁止——两处都在同一份内嵌 HTML 的 <style> 里。
const INLINE_SANDBOX_HTML_PATHS = new Set([
  "src/features/file-reader/components/FileReaderPreviewDemo.vue",
]);

function collectFiles(dir: string): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    const stat = statSync(full);
    if (stat.isDirectory()) {
      if (entry === "node_modules" || entry === "dist" || entry === ".pai") continue;
      out.push(...collectFiles(full));
      continue;
    }
    if (/\.(vue|ts|tsx|css)$/.test(entry)) out.push(full);
  }
  return out;
}

// 主题皮肤层：`src/themes/<id>/` 下的整份 CSS 是视觉定义本身，字号由皮肤自己定
// （px 是皮肤基线，不是业务组件的排版选择）。守卫不替它做这个决定。
const THEME_SKIN_PREFIXES = ["src/themes/"];

function findViolations(
  pattern: RegExp,
  exemptPaths: Set<string> = new Set(),
  exemptPrefixes: readonly string[] = [],
): Array<{ file: string; line: number; text: string }> {
  const files = collectFiles(srcRoot);
  const violations: Array<{ file: string; line: number; text: string }> = [];
  for (const file of files) {
    const relativeFile = relative(process.cwd(), file).replace(/\\/g, "/");
    if (exemptPaths.has(relativeFile)) continue;
    if (exemptPrefixes.some((prefix) => relativeFile.startsWith(prefix))) continue;
    const content = readFileSync(file, "utf8");
    const lines = content.split("\n");
    lines.forEach((raw, idx) => {
      // 忽略注释中的示例： markdown-content.css 的注释会提到 16px/28px 基准，仅为文档
      if (raw.trim().startsWith("//") || raw.trim().startsWith("*")) return;
      if (pattern.test(raw)) {
        violations.push({
          file: relativeFile,
          line: idx + 1,
          text: raw.trim().slice(0, 200),
        });
      }
    });
  }
  return violations;
}

describe("排版令牌边界", () => {
  it("禁止 text-[*px] 硬写，必须走 text-xs/text-sm/text-base 等原生档位", () => {
    const violations = findViolations(TEXT_ARBITRARY_PX);
    expect(
      violations,
      `发现 ${violations.length} 处 text-[*px] 硬写：\n` +
        violations.map((v) => `  ${v.file}:${v.line}  ${v.text}`).join("\n") +
        `\n请改为 text-xs(12px) / text-sm(14px) / text-base(16px) 等原生档位`,
    ).toEqual([]);
  });

  it("禁止 font-size: *px 硬写，必须走 var(--text-*) 原生令牌", () => {
    const violations = findViolations(
      FONT_SIZE_HARD_PX,
      INLINE_SANDBOX_HTML_PATHS,
      THEME_SKIN_PREFIXES,
    );
    expect(
      violations,
      `发现 ${violations.length} 处 font-size: *px 硬写：\n` +
        violations.map((v) => `  ${v.file}:${v.line}  ${v.text}`).join("\n") +
        `\n请改为 var(--text-*)；只有隔离的 srcdoc 演示文档可以写死 px`,
    ).toEqual([]);
  });

  it("style.css 不再覆盖 Tailwind/DaisyUI 原生字号，保留字体字重与主题变量", () => {
    const content = readFileSync(resolve(srcRoot, "style.css"), "utf8");
    expect(content).not.toMatch(LEGACY_FONT_TOKEN);
    expect(content).not.toMatch(LEGACY_FONT_CLASS);
    expect(content).not.toMatch(/\.text-(?:xs|sm|base|lg|xl|2xl)\s*\{/);
    // 字体与字重设置仍然保留
    expect(content).toContain("--app-code-font-family");
    expect(content).toContain("--app-font-weight");
    expect(content).toContain("--color-base-100");
  });

  it("全仓不再出现旧的自定义字号令牌与 text-micro/text-caption 类", () => {
    const tokenViolations = findViolations(LEGACY_FONT_TOKEN);
    const classViolations = findViolations(LEGACY_FONT_CLASS);
    expect([...tokenViolations, ...classViolations]).toEqual([]);
  });

  it("chat-export 渲染必须把根元素运行时令牌实际值内联，不得回退硬写", () => {
    // 导出产物脱离宿主后没有运行时根变量，collectRootCustomPropertiesCss 从
    // documentElement 读实际值以 :root 形式内联；这里钉住该事实。
    const content = readFileSync(
      resolve(srcRoot, "features/chat/export/chat-export-render.ts"),
      "utf8",
    );
    expect(content).toContain("getComputedStyle(document.documentElement)");
    expect(content).toContain("collectRootCustomPropertiesCss");
    expect(content).not.toMatch(/--app-(?:text|chat-message-text)[a-z0-9-]*\s*:/);
    expect(content).not.toMatch(FONT_SIZE_HARD_PX);
  });
});
