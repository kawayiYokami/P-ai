import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import PaiIntelCard from "./PaiIntelCard.vue";
import { i18n } from "../../../i18n";

async function render(props: Record<string, unknown>): Promise<string> {
  const app = createSSRApp({ render: () => h(PaiIntelCard as never, props) });
  app.use(i18n);
  return renderToString(app);
}

describe("PaiIntelCard", () => {
  it("有模型、议题与待办时逐段渲染：进度、状态图标、完成数", async () => {
    const html = await render({
      title: "纳西妲-2",
      state: "busy",
      stateLabel: "忙碌",
      facts: [{ label: "模型", value: "deepseek-flash", mono: true }],
      issue: { number: "#5", title: "修复舌战手牌文字错位" },
      todos: [
        { content: "定位根因", status: "in_progress" },
        { content: "复现问题", status: "completed" },
        { content: "补回归", status: "pending" },
      ],
    });

    expect(html).toContain("纳西妲-2");
    expect(html).toContain("忙碌");
    expect(html).toContain("模型");
    expect(html).toContain("deepseek-flash");
    expect(html).toContain("#5");
    expect(html).toContain("修复舌战手牌文字错位");
    expect(html).toContain("1/3");
    // 进行中转圈、完成删除线、待办保留空心槽
    expect(html).toContain("animate-spin");
    expect(html).toContain("line-through");
    expect(html.match(/grid-cols-\[14px_minmax\(0,1fr\)\]/g)).toHaveLength(3);
  });

  it("没有待办时不渲染待办区与进度条", async () => {
    const html = await render({ title: "流浪者-1", facts: [{ label: "模型", value: "gpt-5.2" }] });
    expect(html).not.toContain("待办");
    expect(html).not.toContain("animate-spin");
  });

  it("facts 不带 label 时整行只显示 value", async () => {
    const html = await render({ title: "委托任务", facts: [{ value: "用时 1分" }] });
    expect(html).toContain("用时 1分");
    expect(html).not.toContain("text-base-content/40\">模型");
  });

  it("状态点按 busy / idle / error 取灰阶与语义色", async () => {
    const busy = await render({ title: "A", state: "busy" });
    const idle = await render({ title: "B", state: "idle" });
    const error = await render({ title: "C", state: "error" });
    expect(busy).toContain("bg-base-content/70");
    expect(idle).toContain("bg-base-content/25");
    expect(error).toContain("bg-error/70");
  });
});
