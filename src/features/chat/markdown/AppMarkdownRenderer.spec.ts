import { describe, expect, it, vi } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import { i18n } from "../../../i18n";

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => ({ content: "<!DOCTYPE html><html><body>hi</body></html>" })),
  };
});

import AppMarkdownRenderer from "./AppMarkdownRenderer.vue";

async function renderMarkdown(text: string): Promise<string> {
  const app = createSSRApp({
    render: () => h(AppMarkdownRenderer, { text, streaming: false }),
  });
  app.use(i18n);
  return renderToString(app);
}

describe("AppMarkdownRenderer", () => {
  it("renders display math blocks nested inside blockquotes", async () => {
    const html = await renderMarkdown([
      "> The force of interest, \\( \\delta(t) \\), is a function of time ...",
      ">",
      "> \\[",
      "> \\delta(t)=",
      "> \\begin{cases}",
      "> 0.07-0.005t, & t\\le 8,\\\\",
      "> 0.06, & t>8.",
      "> \\end{cases}",
      "> \\]",
      ">",
      "> Calculate the present value ...",
    ].join("\n"));

    expect(html).toContain("pai-md-quote");
    expect(html).toContain("pai-md-math-block-shell");
    expect(html).toContain("\\delta(t)=");
    expect(html).toContain("Calculate the present value");
  });

  it("does not render toolcall markers as special pill buttons", async () => {
    const html = await renderMarkdown("前文[toolcall:a][toolcall:b] 后文");
    expect(html).not.toContain('data-toolcall-pill="true"');
    expect(html).not.toContain("pai-md-toolcall-ref");
    expect(html).toContain("前文");
    expect(html).toContain("后文");
  });

  it("shows the target line for local file links", async () => {
    const html = await renderMarkdown("[README.md](E:/github/easy_call_ai/README.md:57)");
    expect(html).toContain(">README.md:57</a>");
    expect(html).toContain("data-href=\"E:/github/easy_call_ai/README.md:57\"");
  });

  it("does not attach animation words to quote block during streaming", async () => {
    const app = createSSRApp({
      render: () => h(AppMarkdownRenderer, {
        text: "> 已经渲染好的引用文本\n\n后续正文内容正在流式输出",
        streaming: true,
      }),
    });
    app.use(i18n);
    const html = await renderToString(app);
    expect(html).toContain("pai-md-quote");
    expect(html).toContain("已经渲染好的引用文本");
    const quoteHtml = html.match(/<blockquote[\s\S]*?<\/blockquote>/)?.[0] || "";
    expect(quoteHtml).not.toContain("pai-md-animate-word");
  });

  it("renders html-widget blocks as sandboxed iframe instead of code block", async () => {
    const html = await renderMarkdown([
      "```html-widget",
      "<!DOCTYPE html><html><body><button>点我</button></body></html>",
      "```",
    ].join("\n"));
    expect(html).toContain("pai-sandbox");
    expect(html).toContain("iframe");
    expect(html).toContain("sandbox=");
    expect(html).not.toContain("pai-md-code-block");
  });

  it("renders plain html blocks as normal code blocks", async () => {
    const html = await renderMarkdown("```html\n<div>x</div>\n```");
    expect(html).toContain("pai-md-code-block");
  });

  it("renders unfinished math blocks during streaming without discarding content", async () => {
    const app = createSSRApp({
      render: () => h(AppMarkdownRenderer, {
        text: "前文说明\n\n$$\nE = mc^2",
        streaming: true,
      }),
    });
    app.use(i18n);
    const html = await renderToString(app);
    expect(html).toContain("前文说明");
    expect(html).toContain("E = mc^2");
  });

  it("不传 isDark 时跟随当前主题，显式传了则以传入为准", async () => {
    // 默认生成主题是暗色：没传 isDark 的调用点（技能页预览）不再落到 pai-md-light
    expect(await renderMarkdown("正文")).toContain("pai-md-dark");

    const app = createSSRApp({
      render: () => h(AppMarkdownRenderer, { text: "正文", isDark: false }),
    });
    app.use(i18n);
    const lightHtml = await renderToString(app);
    expect(lightHtml).toContain("pai-md-light");
    expect(lightHtml).not.toContain("pai-md-dark");
  });

  it("行内代码里的文件路径渲染成可点链接，命令行不算", async () => {
    const html = await renderMarkdown("看 `src/features/chat/utils/local-link.ts:12` 与 `pnpm tauri dev`");
    expect(html).toContain('data-inline-code-link="true"');
    expect(html).toContain('data-href="src/features/chat/utils/local-link.ts:12"');
    // 只有那一处是路径；命令仍按普通行内代码渲染
    expect((html.match(/data-inline-code-link/g) || []).length).toBe(1);
    expect(html).toContain("pnpm tauri dev");
  });
});
