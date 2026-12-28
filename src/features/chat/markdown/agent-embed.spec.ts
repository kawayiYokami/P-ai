// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../i18n";
import { extractWidgetEmbedPath } from "../utils/sandbox-html-builder";

/**
 * 守卫：交互式组件只有一条出口——```html-widget 围栏。
 *
 * 围栏内容两种形态：完整自包含 HTML（内联渲染）或一行 html 文件绝对路径（读磁盘挂载）。
 * 文件形态让页面可以很大、可以多轮重写而不动消息正文；地址必须留在围栏里，围栏外不再有第二条入口。
 */
const readFileMock = vi.fn();

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: (command: string, args?: unknown) => readFileMock(command, args),
  };
});

import AppMarkdownRenderer from "./AppMarkdownRenderer.vue";

afterEach(() => {
  readFileMock.mockReset();
  document.body.innerHTML = "";
});

async function renderMarkdown(text: string, messageId = ""): Promise<string> {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp({ render: () => h(AppMarkdownRenderer, { text, streaming: false, messageId }) });
  app.use(i18n);
  app.mount(container);
  for (let index = 0; index < 8; index += 1) await nextTick();
  await new Promise((resolve) => setTimeout(resolve, 0));
  for (let index = 0; index < 8; index += 1) await nextTick();
  const html = container.innerHTML;
  app.unmount();
  container.remove();
  return html;
}

describe("extractWidgetEmbedPath", () => {
  it("认一行 html / svg 绝对路径，允许带引号或反引号", () => {
    expect(extractWidgetEmbedPath("E:/demo/page.html")).toBe("E:/demo/page.html");
    expect(extractWidgetEmbedPath("  `D:\\demo\\page.svg`  ")).toBe("D:\\demo\\page.svg");
  });

  it("完整 HTML 代码不当成路径", () => {
    expect(extractWidgetEmbedPath("<!DOCTYPE html><html><body>x</body></html>")).toBeNull();
    expect(extractWidgetEmbedPath("<div class=\"page\">x</div>")).toBeNull();
  });

  it("相对路径、非 html/svg、多行内容都不认", () => {
    expect(extractWidgetEmbedPath("demo/page.html")).toBeNull();
    expect(extractWidgetEmbedPath("E:/demo/notes.md")).toBeNull();
    expect(extractWidgetEmbedPath("E:/demo/page.html\n<div>x</div>")).toBeNull();
  });
});

describe("html-widget 围栏的两种形态", () => {
  it("围栏里给绝对路径：读文件后挂成沙箱 iframe", async () => {
    readFileMock.mockImplementation(async (command: string) => {
      if (command === "fileReader.readFile") {
        return { content: "<!DOCTYPE html><html><body><h1>嵌入页</h1></body></html>", virtualized: false };
      }
      return null;
    });
    const html = await renderMarkdown("```html-widget\nE:/demo/page.html\n```");
    expect(html).toContain("iframe");
    expect(html).toContain("interactive-html-sandbox");
    expect(html).toContain("嵌入页");
    expect(html).not.toContain("无法加载嵌入文件");
  });

  it("围栏里给完整 HTML：直接内联渲染，不读文件", async () => {
    const html = await renderMarkdown("```html-widget\n<!DOCTYPE html><html><body><p>内联组件</p></body></html>\n```");
    expect(html).toContain("iframe");
    expect(html).toContain("内联组件");
    expect(readFileMock).not.toHaveBeenCalled();
  });

  it("缓存绑定消息：同一消息重复渲染不重读，新消息读到改后的文件", async () => {
    const src = "E:/demo/cache-bound.html";
    let content = "<!DOCTYPE html><html><body><h1>旧版</h1></body></html>";
    readFileMock.mockImplementation(async (command: string) => {
      if (command === "fileReader.readFile") {
        return { content, virtualized: false, modifiedMs: content.length, len: content.length };
      }
      return null;
    });
    const markdown = ["```html-widget", src, "```"].join("\n");
    const first = await renderMarkdown(markdown, "msg-a");
    expect(first).toContain("旧版");
    const callsAfterFirst = readFileMock.mock.calls.length;
    await renderMarkdown(markdown, "msg-a");
    expect(readFileMock.mock.calls.length).toBe(callsAfterFirst);
    content = "<!DOCTYPE html><html><body><h1>新版</h1></body></html>";
    const second = await renderMarkdown(markdown, "msg-b");
    expect(second).toContain("新版");
  });

  it("围栏外写文件标签不再挂载，避免出现第二条入口", async () => {
    const html = await renderMarkdown('<agent-embed src="E:/demo/page.html"></agent-embed>');
    expect(html).not.toContain("iframe");
    expect(readFileMock).not.toHaveBeenCalled();
  });
});
