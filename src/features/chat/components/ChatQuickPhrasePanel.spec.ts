import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import ChatQuickPhrasePanel from "./ChatQuickPhrasePanel.vue";
import { i18n } from "../../../i18n";
import type { QuickPhrase } from "../composables/use-chat-quick-phrases";

/**
 * 面板口径：
 * - 列表一行一条，第一行是名称（没填名称就退回正文），第二行才是正文预览。
 * - 每条右侧带编辑按钮，编辑与新增共用同一张表单（名称 + 正文 + 保存/取消，编辑态多一个删除）。
 * - 列表底下常驻「新增短语」，一条都没有时给空态提示而不是留一片空白。
 *
 * 仓库没有 jsdom / @vue/test-utils，只能 SSR：表单交互（点新增、保存、删除）由
 * `use-chat-quick-phrases.spec.ts` 钉住数据层，这里钉结构与文案。
 */

function phrase(id: string, name: string, prompt: string): QuickPhrase {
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
  it("每条短语一行，名称与正文都在，编辑按钮跟着每条走", async () => {
    const html = await render([
      phrase("instruction-1", "甲", "第一条正文"),
      phrase("instruction-2", "乙", "第二条正文"),
    ]);
    expect(html).toContain("第一条正文");
    expect(html).toContain("第二条正文");
    expect(html).toContain('data-quick-phrase-edit="instruction-1"');
    expect(html).toContain('data-quick-phrase-edit="instruction-2"');
    expect(html.match(/data-quick-phrase-option-index=/g)).toHaveLength(2);
  });

  it("没填名称的短语直接拿正文当标题，不显示两遍同样的字", async () => {
    const html = await render([phrase("instruction-1", "", "只有正文")]);
    expect(html.match(/只有正文/g)).toHaveLength(1);
  });

  it("名称与正文一模一样时也只占一行（历史数据常是这个形状）", async () => {
    const html = await render([phrase("instruction-1", "11+2", "11+2")]);
    expect(html.match(/11\+2/g)).toHaveLength(1);
  });

  it("高亮跟着 activeIndex 走", async () => {
    const html = await render(
      [phrase("instruction-1", "甲", "一"), phrase("instruction-2", "乙", "二")],
      1,
    );
    // SSR 会把动态 class 排在最前：命中的那一条以 `bg-base-200 ` 开头。
    const highlighted = [...html.matchAll(/class="bg-base-200 /g)];
    expect(highlighted).toHaveLength(1);
  });

  it("列表底下常驻新增入口", async () => {
    const html = await render([phrase("instruction-1", "甲", "一")]);
    expect(html).toContain("data-quick-phrase-create");
  });

  it("一条都没有时给空态提示，新增入口仍在", async () => {
    const html = await render([]);
    expect(html).toContain("data-quick-phrase-empty");
    expect(html).toContain("data-quick-phrase-create");
  });

  it("SSR 默认不展开表单：表单只在点了新增或编辑之后出现", async () => {
    const html = await render([phrase("instruction-1", "甲", "一")]);
    expect(html).not.toContain("data-quick-phrase-form");
  });
});
