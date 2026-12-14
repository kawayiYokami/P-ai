import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import ChatQuickPhrasePanel from "./ChatQuickPhrasePanel.vue";
// 表单只有一个字段，这条口径靠源码钉住：SSR 不执行点击，展不开表单。
import SFC_SOURCE_RAW from "./ChatQuickPhrasePanel.vue?raw";
import { i18n } from "../../../i18n";
import type { QuickPhrase } from "../composables/use-chat-quick-phrases";

/**
 * 面板口径：
 * - 一条短语就是一句话：列表每项只占一行，显示的是正文本身。
 * - 旧数据带的 `name` 原样留着但不显示、也不让人填，所以列表不会出现「名称 + 正文」两行。
 * - 每条右侧带编辑按钮；编辑与新增共用同一张表单（只有正文一个输入 + 保存/取消，编辑态多一个删除）。
 * - 面板宽度按内容走（`w-max`），不铺满输入框。
 *
 * 仓库没有 jsdom / @vue/test-utils，只能 SSR：交互由 `use-chat-quick-phrases.spec.ts`
 * 钉住数据层，这里钉结构与文案。
 */

const SFC_SOURCE: string = SFC_SOURCE_RAW;

function phrase(id: string, prompt: string, name = ""): QuickPhrase {
  return { id, name, prompt };
}

async function render(phrases: QuickPhrase[], activeIndex = 0): Promise<string> {
  const app = createSSRApp({
    render: () => h(ChatQuickPhrasePanel, { phrases, activeIndex }),
  });
  app.use(i18n);
  return renderToString(app);
}

describe("快捷短语面板", () => {
  it("每条短语只占一行，显示正文本身", async () => {
    const html = await render([
      phrase("instruction-1", "第一条正文"),
      phrase("instruction-2", "第二条正文"),
    ]);
    expect(html).toContain("第一条正文");
    expect(html).toContain("第二条正文");
    expect(html.match(/data-quick-phrase-option-index=/g)).toHaveLength(2);
  });

  it("旧数据带的 name 不占行也不显示", async () => {
    const html = await render([phrase("instruction-1", "11+2", "11+2")]);
    // 只数正文节点：`:title` 上还有一份同样的字，那是悬停提示，不算占行。
    expect(html.match(/>11\+2</g)).toHaveLength(1);
  });

  it("每条都带编辑按钮", async () => {
    const html = await render([phrase("instruction-1", "一"), phrase("instruction-2", "二")]);
    expect(html).toContain('data-quick-phrase-edit="instruction-1"');
    expect(html).toContain('data-quick-phrase-edit="instruction-2"');
  });

  it("高亮跟着 activeIndex 走", async () => {
    const html = await render([phrase("instruction-1", "一"), phrase("instruction-2", "二")], 1);
    // SSR 会把动态 class 排在最前：命中的那一条以 `bg-base-200 ` 开头。
    expect([...html.matchAll(/class="bg-base-200 /g)]).toHaveLength(1);
  });

  it("列表底下常驻新增入口", async () => {
    const html = await render([phrase("instruction-1", "一")]);
    expect(html).toContain("data-quick-phrase-create");
  });

  it("一条都没有时给空态提示，新增入口仍在", async () => {
    const html = await render([]);
    expect(html).toContain("data-quick-phrase-empty");
    expect(html).toContain("data-quick-phrase-create");
  });

  it("宽度按内容决定，不铺满输入框", async () => {
    expect(SFC_SOURCE).toContain("w-max");
    expect(SFC_SOURCE).not.toContain("right-0");
  });

  it("表单只有一个字段：名称不让人填", async () => {
    expect(SFC_SOURCE).toContain("data-quick-phrase-prompt");
    expect(SFC_SOURCE).not.toContain("data-quick-phrase-name");
  });

  it("文本框与主输入框同档：不用 DaisyUI 的 textarea-sm（它把字号压到 12px）", async () => {
    // `.textarea` 的 font-size 取 max(--font-size, --font-size-min)，而 `.textarea-sm`
    // 把 --font-size-min 设成 .75rem，实测比主输入框小一档，所以这里不写尺寸变体。
    expect(SFC_SOURCE).not.toContain("textarea-sm");
    expect(SFC_SOURCE).not.toContain("textarea-xs");
    expect(SFC_SOURCE).toContain("leading-6");
    // 表单按钮同理：`.btn-sm` 的 --fontsize 是 .75rem，比默认档还小。
    expect(SFC_SOURCE).not.toContain("btn-primary btn-sm");
    expect(SFC_SOURCE).toContain("btn btn-primary");
  });

  it("SSR 默认不展开表单：表单只在点了新增或编辑之后出现", async () => {
    const html = await render([phrase("instruction-1", "一")]);
    expect(html).not.toContain("data-quick-phrase-form");
  });
});
