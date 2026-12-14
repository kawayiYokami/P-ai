import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import HomeDelegateCard from "./HomeDelegateCard.vue";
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
    expect(html).toContain("ecall-home-num");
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

describe("HomeDelegateCard", () => {
  it("运行中将计时器归入底栏度量组，顶栏仅保留身份与脉冲点", async () => {
    const html = await renderComponent(HomeDelegateCard, {
      title: "排查后台任务页加载失败",
      elapsedMs: 62_000,
      toolCallCount: 34,
      tokenCount: 29_000,
      pulsing: true,
      starterName: "桑多涅",
    });

    const titleIdx = html.indexOf("排查后台任务页加载失败");
    const timerIdx = html.indexOf("01:02");
    const wrenchIdx = html.indexOf("34 次工具调用");
    const tokenIdx = html.indexOf("29k tok");

    expect(titleIdx).toBeGreaterThan(-1);
    expect(timerIdx).toBeGreaterThan(titleIdx);
    expect(wrenchIdx).toBeGreaterThan(timerIdx);
    expect(tokenIdx).toBeGreaterThan(wrenchIdx);
  });

  it("已结束后顶栏显示状态标签，底栏仍保留总耗时不被顶掉", async () => {
    const html = await renderComponent(HomeDelegateCard, {
      title: "补齐单元测试",
      elapsedMs: 125_000,
      toolCallCount: 8,
      tokenCount: 4_500,
      metaLabel: "已完成",
      pulsing: false,
      starterName: "桑多涅",
    });

    const statusIdx = html.indexOf("已完成");
    const titleIdx = html.indexOf("补齐单元测试");
    const timerIdx = html.indexOf("02:05");

    expect(statusIdx).toBeGreaterThan(-1);
    expect(titleIdx).toBeGreaterThan(statusIdx);
    expect(timerIdx).toBeGreaterThan(titleIdx);
    expect(html).toContain("4.5k tok");
  });
});
