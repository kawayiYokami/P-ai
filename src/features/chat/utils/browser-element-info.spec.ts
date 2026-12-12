import { describe, expect, it } from "vitest";
import { buildElementInfoMarkdown } from "./browser-element-info";

/**
 * 只锁关键行在不在、缺项整行消失，不做整份字符串全比——
 * 文案以后微调不该让单测红一片。
 */
describe("buildElementInfoMarkdown", () => {
  it("全字段：标题、事实行、关键样式与 HTML 都齐", () => {
    const markdown = buildElementInfoMarkdown({
      label: '<input id="t1" placeholder="框1">',
      outerHtml: '<input id="t1" placeholder="框1">',
      rect: { x: 120, y: 380, width: 184, height: 28.8 },
      details: {
        tag: "input",
        id: "t1",
        classes: ["a", "b"],
        path: "div.card > div.row > input#t1",
        styles: [
          ["width", "184px"],
          ["height", "28.8px"],
          ["background-color", "rgb(15, 52, 96)"],
          ["border-radius", "4px"],
          ["border", "1px solid #555"],
          ["color", "rgb(255, 255, 255)"],
          ["font-size", "14px"],
          ["display", "block"],
        ],
        siblings: ["input#t2", "input#t3"],
      },
    });

    expect(markdown).toContain("# 选中元素：input#t1");
    expect(markdown).toContain("- 标签：input");
    expect(markdown).toContain("- id：t1");
    expect(markdown).toContain("- class：a, b");
    expect(markdown).toContain("- 路径：div.card > div.row > input#t1");
    // 高度是小数就保留小数，不四舍五入成 29；宽度整数不带尾巴
    expect(markdown).toContain("- 位置尺寸：x=120 y=380 宽=184 高=28.8（页面坐标）");
    expect(markdown).toContain("- 兄弟元素：input#t2、input#t3");
    expect(markdown).toContain("## 关键样式");
    expect(markdown).toContain("- width: 184px");
    expect(markdown).toContain("- background-color: rgb(15, 52, 96)");
    expect(markdown).toContain("- display: block");
    expect(markdown).toContain("## HTML");
    expect(markdown).toContain('<input id="t1" placeholder="框1">');
  });

  it("details 缺失：只输出标题、标签、路径(label 兜底)、位置尺寸与 HTML，不硬造样式", () => {
    const markdown = buildElementInfoMarkdown({
      label: '<button class="btn primary">',
      outerHtml: '<button class="btn primary">提交</button>',
      rect: { x: 10, y: 20, width: 80, height: 30 },
    });

    expect(markdown).toContain("# 选中元素：button");
    expect(markdown).toContain("- 标签：button");
    expect(markdown).toContain('- 路径：<button class="btn primary">');
    expect(markdown).toContain("- 位置尺寸：x=10 y=20 宽=80 高=30（页面坐标）");
    expect(markdown).toContain("## HTML");
    expect(markdown).toContain('<button class="btn primary">提交</button>');
    // 这些字段只有后端 details 知道，缺失时整行消失，不写「无」
    expect(markdown).not.toContain("关键样式");
    expect(markdown).not.toContain("兄弟元素");
    expect(markdown).not.toContain("- id：");
    expect(markdown).not.toContain("- class：");
    expect(markdown).not.toContain("无");
  });

  it("details 为 null：标签与 id 从 label 解析，标题拼成 tag#id", () => {
    const markdown = buildElementInfoMarkdown({
      label: '<input id="t1" placeholder="框1">',
      outerHtml: '<input id="t1" placeholder="框1">',
      rect: { x: 120, y: 380, width: 184, height: 28.8 },
      details: null,
    });

    expect(markdown).toContain("# 选中元素：input#t1");
    expect(markdown).toContain("- 标签：input");
    expect(markdown).toContain('- 路径：<input id="t1" placeholder="框1">');
    expect(markdown).toContain("高=28.8");
    expect(markdown).not.toContain("关键样式");
  });

  it("字段为空：空 id / 空 class / 空样式值整行消失，全空只剩标题", () => {
    const markdown = buildElementInfoMarkdown({
      label: "",
      outerHtml: "",
      details: {
        tag: "div",
        id: "",
        classes: ["", "  "],
        path: "",
        styles: [["width", ""], ["", "10px"]],
        siblings: ["", " "],
      },
    });

    expect(markdown).toContain("# 选中元素：div");
    expect(markdown).toContain("- 标签：div");
    expect(markdown).not.toContain("- id：");
    expect(markdown).not.toContain("- class：");
    expect(markdown).not.toContain("- 路径：");
    expect(markdown).not.toContain("- 位置尺寸：");
    expect(markdown).not.toContain("兄弟元素");
    expect(markdown).not.toContain("关键样式");
    expect(markdown).not.toContain("## HTML");
    expect(markdown).not.toContain("无");

    const bare = buildElementInfoMarkdown({});
    expect(bare.trim()).toBe("# 选中元素：元素");
  });
});
