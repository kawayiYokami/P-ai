import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import ActivityTimeline from "./ActivityTimeline.vue";
import ACTIVITY_TIMELINE_SOURCE from "./ActivityTimeline.vue?raw";
import { i18n } from "../../../i18n";
import type { ChatActivityItem } from "../../../types/app";

type TimelineState = {
  expandedOverrides: Record<string, boolean>;
  toolResultOverrides: Record<string, string>;
  toolResultLoading: Record<string, boolean>;
  toolResultErrors: Record<string, string>;
};

function emptyState(): TimelineState {
  return {
    expandedOverrides: {},
    toolResultOverrides: {},
    toolResultLoading: {},
    toolResultErrors: {},
  };
}

function renderTimeline(items: ChatActivityItem[], state = emptyState()): Promise<string> {
  const app = createSSRApp({
    render: () => h(ActivityTimeline, { items, dark: false, state }),
  });
  app.use(i18n);
  return renderToString(app);
}

const reasoningItem: ChatActivityItem = {
  kind: "reasoning",
  id: "r1",
  text: "第一行\n第二行\n第三行\n第四行\n第五行",
};

const toolItem: ChatActivityItem = {
  kind: "tool",
  id: "t1",
  name: "read",
  argsText: JSON.stringify({ path: "/tmp/a.ts" }),
  resultText: "done",
  status: "done",
};

describe("ActivityTimeline 时间轴结构", () => {
  it("图标与标题共属同一标题行，竖线挂在条目上、内容行左缩进对齐", async () => {
    const html = await renderTimeline([reasoningItem, toolItem]);
    expect(html).toContain("pai-activity-rail");
    expect(html).toContain("pai-activity-title");
    expect(html).toContain("pai-fold-node");
    expect(html).toContain("pai-activity-body");
    // 图标节点直接落在标题行内部，不再拆成独立左列
    expect(html).not.toContain("pai-activity-rail-col");
    expect(html).not.toContain("grid-cols-[1rem_minmax(0,1fr)]");
  });

  it("条目外层不带任何颜色类，只用 data-kind 给数据", async () => {
    const html = await renderTimeline([reasoningItem, toolItem]);
    const lis = html.match(/<li[^>]*>/g) ?? [];
    expect(lis.length).toBe(2);
    expect(lis[0]).toContain('data-kind="reasoning"');
    expect(lis[1]).toContain('data-kind="tool"');
    for (const li of lis) {
      expect(li).not.toContain("text-base-content");
      expect(li).not.toContain("text-error");
      expect(li).not.toContain("text-warning");
      expect(li).not.toContain("pai-activity-reasoning-dark");
    }
  });

  it("标题行不写颜色类，配色交给 data-kind 那张表", async () => {
    const html = await renderTimeline([reasoningItem, toolItem]);
    const head = html.match(/<div[^>]*pai-reasoning-head[^>]*>/)?.[0] ?? "";
    expect(head).not.toBe("");
    expect(head).not.toContain("text-base-content");
    // 标题行高度统一到 24px，图标列同高才对得齐
    expect(head).toContain("min-h-6");
    // 工具标题行同样不许自带档位色，否则又会出现一行深一行浅
    const titles = (html.match(/<div[^>]*pai-activity-title[^>]*>/g) ?? []).filter(
      (tag) => !tag.includes("pai-reasoning-head"),
    );
    expect(titles.length).toBeGreaterThan(0);
    for (const tag of titles) expect(tag).not.toContain("text-base-content");
  });

  it("思考内容行默认展开全文，且与标题行隔 8px", async () => {
    const html = await renderTimeline([reasoningItem]);
    const body = html.match(/<div[^>]*pai-reasoning-text[^>]*>/)?.[0] ?? "";
    // 没有 override 记录 = 这一条是本次流式新长出来的，默认就是全文可见
    expect(body).toContain("is-open");
    expect(body).toContain("pt-2");
  });

  it("工具条目不展开时外壳在、内容不渲染", async () => {
    const html = await renderTimeline([toolItem]);
    expect(html).toContain("pai-activity-title");
    // 外壳常驻才能用 CSS 从 0 过渡到 auto；内层 v-if 保住懒渲染
    expect(html).toContain("pai-tool-body");
    expect(html).not.toContain("relative pt-2");
  });

  it("工具条目展开后内容行落在第二行，间距挪到折叠内层", async () => {
    const state = emptyState();
    state.expandedOverrides = { "tool:t1": true };
    const html = await renderTimeline([toolItem], state);
    const body = html.match(/<div[^>]*pai-activity-body[^>]*>/)?.[0] ?? "";
    expect(body).not.toBe("");
    expect(body).toContain("is-open");
    // pt-2 留在外壳上会让收起末帧残留 8px 再跳 0，间距必须落在内容内层里
    expect(body).not.toContain("pt-2");
    expect(html).toContain("relative pt-2");
  });

  it("展开态折叠节点带 is-expanded，下折箭头不靠 hover 才出现", async () => {
    const state = emptyState();
    state.expandedOverrides = { "tool:t1": true };
    const html = await renderTimeline([toolItem], state);
    const node = html.match(/<div[^>]*pai-fold-node[^>]*>/)?.[0] ?? "";
    expect(node).toContain("is-collapsible");
    expect(node).toContain("is-expanded");
    // 三个图标同时存在，靠 is-expanded 的 CSS 只显示下折那个
    expect(html).toContain("pai-fold-open");
    // 注：真正的病根是 v-memo 依赖里漏了展开态（点开后子树停在旧缓存，箭头不刷新）。
    // SSR 不走缓存，这条测不到那一层，只能钉住「状态类有没有正确挂上」。
  });

  it("正文条目只有标题行，没有内容行", async () => {
    const html = await renderTimeline([{ kind: "content", id: "c1", text: "工具之间的一段正文" }]);
    expect(html).toContain("pai-activity-title");
    expect(html).not.toContain("pai-activity-body");
  });

  it("折叠过渡读一次真实高度驱动，不挂持续监听", async () => {
    const source = ACTIVITY_TIMELINE_SOURCE;
    // 量一次是允许的：目标高度是全文高/收起档高，只有布局知道
    expect(source).toContain("getBoundingClientRect");
    expect(source).toContain("scrollHeight");
    // 时长与收尾方式：只认 transitionend，不用定时器
    expect(source).toContain("const FOLD_MS = 200");
    expect(source).toContain('"transitionend"');
    expect(source).not.toContain("setTimeout");
    // 不许退化成持续观察
    expect(source).not.toContain("ResizeObserver");
    expect(source).not.toContain("IntersectionObserver");
    expect(source).not.toContain('addEventListener("scroll"');
  });

  it("收起档用 max-height 封顶，不再用 line-clamp", async () => {
    const source = ACTIVITY_TIMELINE_SOURCE;
    // clamp 的实际高度会把段落间距算进去，和行高乘四对不上，收起落定就会弹一下。
    // max-height 只是上限：短思考按自然高度显示，底下不会多出空白。
    expect(source).not.toContain("-webkit-line-clamp");
    expect(source).toContain(".pai-reasoning-text:not(.is-open) {");
    expect(source).toContain("max-height: calc(1.5em * 4 + 8px)");
    // 思考正文只走一条渲染路径：分块的 content-visibility 会让布局高度失真
    expect(source).not.toContain("content-visibility");
    expect(source).not.toContain("activityItemPlainBody");
  });

  it("流式默认展开、重开容器才收起", async () => {
    const source = ACTIVITY_TIMELINE_SOURCE;
    // 没有 override 记录 = 本次流式新长出来的条目，直接全文可见
    expect(source).toContain("// 没有记录 = 这一条是本次流式新长出来的，直接全文可见；新内容长出来也是展开的");
    // 重开容器 = 重新挂载：只把跑完的那些收成四行，还在流式的不动
    expect(source).toContain("item.kind === \"reasoning\" && item.running !== true");
  });

  it("工具详情靠关键字插值从 0 过渡到 auto，不用 JS 量高", async () => {
    const source = ACTIVITY_TIMELINE_SOURCE;
    expect(source).toContain("interpolate-size: allow-keywords");
    expect(source).toContain("pai-tool-body");
    // 外壳常驻 + 内层 v-if：不能再用 Transition 的钩子
    expect(source).not.toContain("@enter=\"handleToolFoldEnter\"");
    expect(source).not.toContain("<Transition\n        :css=\"false\"");
  });

  it("思考与工具标题行整行统一点击，图标与文案同属一个容器", async () => {
    const html = await renderTimeline([reasoningItem, toolItem]);
    // 图标与文案共用同一个标题行与点击入口，不再拆成两处事件绑定
    expect(html).toMatch(/<div[^>]*pai-activity-title[^>]*>[\s\S]*?pai-fold-node/);
    expect(ACTIVITY_TIMELINE_SOURCE).toContain('@click="handleActivityHeadClick(item, $event)"');
    expect(ACTIVITY_TIMELINE_SOURCE).not.toContain("handleFoldNodeClick");
  });

  it("思考正文收起态底部淡出遮罩区域可点击展开", () => {
    const source = ACTIVITY_TIMELINE_SOURCE;
    expect(source).toContain('class="pai-reasoning-fade-hit"');
    expect(source).toContain('@click.stop="handleReasoningToggle(item, $event)"');
    expect(source).toContain('.pai-reasoning-text:not(.is-open)[data-faded="1"] .pai-reasoning-fade-hit');
  });
});

describe("ActivityTimeline 结果区路径与图片", () => {
  function expandedState(key: string): TimelineState {
    return { ...emptyState(), expandedOverrides: { [key]: true } };
  }

  it("结果正文里的本地路径渲染成可点链接", async () => {
    const item: ChatActivityItem = {
      kind: "tool",
      id: "t2",
      name: "read",
      argsText: JSON.stringify({ path: "C:\tmp\a.ts" }),
      resultText: "已写入 C:/tmp/out.png 完成",
      status: "done",
    };
    const html = await renderTimeline([item], expandedState("tool:t2"));
    expect(html).toContain('data-href="C:/tmp/out.png"');
    expect(html).toContain('href="C:/tmp/out.png"');
  });

  it("结果里内联的 base64 图片直接画成 img，文本里不再摊开 base64", async () => {
    const item: ChatActivityItem = {
      kind: "tool",
      id: "t3",
      name: "read_media",
      argsText: JSON.stringify({ path: "C:\tmp\a.png" }),
      resultText: JSON.stringify({ ok: true, imageMime: "image/png", imageBase64: "QUJD" }),
      status: "done",
    };
    const html = await renderTimeline([item], expandedState("tool:t3"));
    expect(html).toContain('src="data:image/png;base64,QUJD"');
    expect(html).toContain("pai-tool-result-image");
    expect(html).not.toContain("imageBase64");
  });

  it("参数区里的路径也渲染成链接", async () => {
    const item: ChatActivityItem = {
      kind: "tool",
      id: "t4",
      name: "read",
      argsText: JSON.stringify({ path: "C:/tmp/b.ts" }),
      resultText: "done",
      status: "done",
    };
    const html = await renderTimeline([item], expandedState("tool:t4"));
    expect(html).toContain('data-href="C:/tmp/b.ts"');
  });
});
