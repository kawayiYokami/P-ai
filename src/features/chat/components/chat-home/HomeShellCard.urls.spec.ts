// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../../i18n";

const { openUrlMock } = vi.hoisted(() => ({
  openUrlMock: vi.fn<(url: string) => Promise<boolean>>(async () => true),
}));

vi.mock("../../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../../services/tauri-api")>();
  return {
    ...actual,
    openTransportExternalUrl: (url: string) => openUrlMock(url),
  };
});

import HomeShellCard from "./HomeShellCard.vue";

/**
 * 守卫：后台服务磁贴上的地址按钮。
 *
 * 钉三件事：没有 urls 不留空壳；有 urls 时按钮数量与文字对得上（label 优先、空 label 退回 host）；
 * 点击必须走宿主能力层 `openTransportExternalUrl`，打不开时要通过 openFailed 说一句。
 * 这三条任何一条掉回原样都不会报错，只会表现为「磁贴上看不到地址」或「点了没反应也没提示」。
 */
function mountCard(props: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const failures: string[] = [];
  const app = createApp({
    render: () =>
      h(HomeShellCard, {
        description: "起后台服务",
        command: "pnpm dev",
        startedAt: "2026-12-14T10:00:00.000Z",
        nowMs: Date.parse("2026-12-14T10:00:00.000Z") + 5_000,
        ...props,
        onOpenFailed: (message: string) => failures.push(message),
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    failures,
    urlButtons: () => Array.from(container.querySelectorAll<HTMLButtonElement>("button[title^='http']")),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

describe("HomeShellCard 服务地址按钮", () => {
  afterEach(() => {
    openUrlMock.mockClear();
    openUrlMock.mockResolvedValue(true);
  });

  it("没有 urls 时不渲染空壳", () => {
    const card = mountCard({ urls: [] });
    expect(card.container.querySelectorAll("button[title^='http']")).toHaveLength(0);
    card.unmount();
  });

  it("urls 缺省（老快照）时同样不渲染", () => {
    const card = mountCard();
    expect(card.container.querySelectorAll("button[title^='http']")).toHaveLength(0);
    card.unmount();
  });

  it("有 urls 时按数量渲染，label 优先、空 label 退回 host", () => {
    const card = mountCard({
      urls: [
        { url: "http://localhost:1420/", label: "前端" },
        { url: "http://localhost:3001/api/", label: "" },
        { url: "https://demo.example.com:8443/", label: "  " },
      ],
    });
    const buttons = card.urlButtons();
    expect(buttons).toHaveLength(3);
    const texts = buttons.map((button) => String(button.textContent || "").trim());
    expect(texts[0]).toBe("前端");
    // 空标签退回 host：不带 scheme、不带末尾斜杠
    expect(texts[1]).toBe("localhost:3001");
    expect(texts[2]).toBe("demo.example.com:8443");
    // title 给完整地址，超长由 CSS 截断
    expect(buttons[1]?.getAttribute("title")).toBe("http://localhost:3001/api/");
    card.unmount();
  });

  it("最多画 4 个，重复地址只画一次", () => {
    const card = mountCard({
      urls: [
        { url: "http://a.test", label: "a" },
        { url: "http://a.test", label: "a-dup" },
        { url: "http://b.test", label: "b" },
        { url: "http://c.test", label: "c" },
        { url: "http://d.test", label: "d" },
        { url: "http://e.test", label: "e" },
      ],
    });
    const texts = card.urlButtons().map((button) => String(button.textContent || "").trim());
    expect(texts).toEqual(["a", "b", "c", "d"]);
    card.unmount();
  });

  it("点击交给宿主能力层打开外部地址", async () => {
    const card = mountCard({ urls: [{ url: "http://localhost:1420", label: "前端" }] });
    card.urlButtons()[0]?.click();
    await nextTick();
    await Promise.resolve();
    expect(openUrlMock).toHaveBeenCalledTimes(1);
    expect(openUrlMock).toHaveBeenCalledWith("http://localhost:1420");
    expect(card.failures).toHaveLength(0);
    card.unmount();
  });

  it("有地址时内容区就是地址列表，不再显示命令与描述", () => {
    const card = mountCard({ urls: [{ url: "http://localhost:1420", label: "前端" }] });
    const html = card.container.innerHTML;
    expect(html).not.toContain("起后台服务");
    expect(html).not.toContain("pnpm dev");
    expect(card.urlButtons()).toHaveLength(1);
    card.unmount();
  });

  it("打开失败时通过 openFailed 说一句，不静默", async () => {
    openUrlMock.mockResolvedValueOnce(false);
    const card = mountCard({ urls: [{ url: "http://localhost:1420", label: "前端" }] });
    card.urlButtons()[0]?.click();
    await nextTick();
    await Promise.resolve();
    expect(card.failures).toHaveLength(1);
    expect(card.failures[0]).toContain("前端");
    card.unmount();
  });
});
