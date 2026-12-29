import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import HomeDelegateBlock from "./HomeDelegateBlock.vue";
import HomeShellCard from "./HomeShellCard.vue";
import { i18n } from "../../../../i18n";

async function renderComponent(component: unknown, props: Record<string, unknown>) {
  const app = createSSRApp({
    render: () => h(component as never, props),
  });
  app.use(i18n);
  return renderToString(app);
}

describe("HomeShellCard", () => {
  it("将打断按钮留在顶栏右上角，计时器与命令沉入底栏并使用等宽数字", async () => {
    const startedAt = "2026-12-14T10:00:00.000Z";
    const nowMs = Date.parse(startedAt) + 154_000;
    const html = await renderComponent(HomeShellCard, {
      description: "后台启动开发服务器",
      command: "pnpm dev",
      startedAt,
      nowMs,
      interruptible: true,
      starterName: "桑多涅",
    });

    const headerStopIdx = html.indexOf("打断");
    const bodyDescIdx = html.indexOf("后台启动开发服务器");
    const timerIdx = html.indexOf("02:34");

    expect(headerStopIdx).toBeGreaterThan(-1);
    expect(bodyDescIdx).toBeGreaterThan(headerStopIdx);
    expect(timerIdx).toBeGreaterThan(bodyDescIdx);
    expect(html).toContain("ml-auto");
    expect(html).toContain("pai-home-num");
    expect(html).toContain("已运行 2分34秒");
    expect(html).toContain("pnpm dev");
  });

  it("无描述时不在底栏重复输出命令文本", async () => {
    const startedAt = "2026-12-14T10:00:00.000Z";
    const nowMs = Date.parse(startedAt) + 9_000;
    const html = await renderComponent(HomeShellCard, {
      description: "",
      command: "pnpm typecheck",
      startedAt,
      nowMs,
    });

    const matches = html.match(/>pnpm typecheck</g) || [];
    expect(matches).toHaveLength(1);
    expect(html).toContain("00:09");
  });
  it("有服务地址时顶栏仍仅留打断按钮，底栏展示发起者与等宽计时器", async () => {
    const startedAt = "2026-12-14T10:00:00.000Z";
    const nowMs = Date.parse(startedAt) + 75_000;
    const html = await renderComponent(HomeShellCard, {
      description: "起开发服务",
      command: "pnpm dev",
      urls: [
        { url: "http://localhost:1420/", label: "前端预览" },
        { url: "http://localhost:3001/api/", label: "" },
      ],
      startedAt,
      nowMs,
      interruptible: true,
      starterName: "桑多涅",
    });

    const stopIdx = html.indexOf("打断");
    const urlIdx = html.indexOf("前端预览");
    const starterIdx = html.indexOf("桑多涅");
    const timerIdx = html.indexOf("01:15");

    expect(html).toContain("服务器");
    expect(html).not.toContain("终端");
    expect(stopIdx).toBeGreaterThan(-1);
    expect(urlIdx).toBeGreaterThan(stopIdx);
    expect(starterIdx).toBeGreaterThan(urlIdx);
    expect(timerIdx).toBeGreaterThan(starterIdx);
    expect(html).not.toContain("pnpm dev");
  });
});

describe("HomeDelegateBlock", () => {
  // 最近 24 小时窗口按当前时间过滤，固定日期会随时间推移落到窗外
  const baseTime = Date.now() - 60_000;

  it("全部运行中的委托都列在同一张卡里，不显示头像，标题行给运行中与已完成计数", async () => {
    const html = await renderComponent(HomeDelegateBlock, {
      delegates: [
        {
          delegateId: "d-1",
          title: "排查后台任务页加载失败",
          status: "running",
          active: true,
          elapsedMs: 62_000,
          updatedAt: new Date(baseTime).toISOString(),
          sourceAgentId: "agent-a",
        },
        {
          delegateId: "d-2",
          title: "补齐单元测试",
          status: "delivered",
          active: true,
          elapsedMs: 125_000,
          updatedAt: new Date(baseTime + 1000).toISOString(),
          sourceAgentId: "agent-b",
        },
        {
          delegateId: "d-3",
          title: "整理发布说明",
          status: "completed",
          active: false,
          elapsedMs: 30_000,
          updatedAt: new Date(baseTime - 1000).toISOString(),
          sourceAgentId: "agent-c",
        },
      ],
    });

    expect(html).toContain("2 运行中");
    expect(html).toContain("1 已完成");
    const firstRunningIdx = html.indexOf("补齐单元测试");
    const secondRunningIdx = html.indexOf("排查后台任务页加载失败");
    const finishedIdx = html.indexOf("整理发布说明");
    expect(firstRunningIdx).toBeGreaterThan(-1);
    expect(secondRunningIdx).toBeGreaterThan(firstRunningIdx);
    expect(finishedIdx).toBeGreaterThan(secondRunningIdx);
    expect(html).toContain("02:05");
    expect(html).toContain("01:02");
    expect(html).toContain("00:30");
    expect(html).not.toContain("<img");
  });

  it("没有委托时计数区不显示，只留空态文案", async () => {
    const html = await renderComponent(HomeDelegateBlock, { delegates: [] });

    expect(html).toContain("最近 24 小时无委托记录");
    expect(html).not.toContain("运行中");
    expect(html).not.toContain("已完成");
  });
});
