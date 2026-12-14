import { describe, expect, it } from "vitest";
import { createSSRApp, h } from "vue";
import { renderToString } from "vue/server-renderer";
import HomeTimerCard from "./HomeTimerCard.vue";
import { i18n } from "../../../../i18n";

describe("HomeTimerCard", () => {
  it("将触发倒计时下沉到底栏，顶栏仅保留标题与运行脉冲点", async () => {
    const nowMs = Date.parse("2026-12-14T10:00:00.000Z");
    const nextRunAt = new Date(nowMs + 125 * 60_000).toISOString();
    const app = createSSRApp({
      render: () =>
        h(HomeTimerCard, {
          nowMs,
          timer: {
            id: "timer-1",
            message: "每周整理一次 changelog 未发布条目",
            conversationId: "conv-1",
            dispatchMode: "direct",
            enabled: true,
            runAt: new Date(nowMs - 60_000).toISOString(),
            cron: "0 9 * * 1",
            endAt: null,
            lastTriggeredAt: null,
            nextRunAt,
            createdAt: new Date(nowMs).toISOString(),
          },
        }),
    });
    app.use(i18n);
    const html = await renderToString(app);

    const headerIdx = html.indexOf("定时器");
    const messageIdx = html.indexOf("每周整理一次 changelog 未发布条目");
    const countdownIdx = html.indexOf("2小时后");

    expect(headerIdx).toBeGreaterThan(-1);
    expect(messageIdx).toBeGreaterThan(headerIdx);
    expect(countdownIdx).toBeGreaterThan(messageIdx);
    expect(html).toContain("ecall-home-num");
  });
});
