// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import HoverTip from "./HoverTip.vue";

afterEach(() => {
  document.body.innerHTML = "";
  vi.useRealTimers();
});

function mountTip(props: Record<string, unknown>, slot: Record<string, unknown>) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({
    render: () => h(HoverTip, props, slot),
  });
  app.mount(host);
  return { app, host };
}

describe("HoverTip", () => {
  it("传入 #content 插槽时，悬停后渲染卡片而不是纯文本", async () => {
    vi.useFakeTimers();
    const { app, host } = mountTip(
      { text: "纯文本不该出现" },
      {
        default: () => h("span", "锚点"),
        content: () => h("div", "卡片内容"),
      },
    );
    host.querySelector("span")?.dispatchEvent(new Event("mouseenter"));
    vi.advanceTimersByTime(200);
    await nextTick();

    expect(document.body.textContent).toContain("卡片内容");
    expect(document.body.textContent).not.toContain("纯文本不该出现");
    app.unmount();
  });

  it("只传 text 时保持纯文本提示", async () => {
    vi.useFakeTimers();
    const { app, host } = mountTip(
      { text: "只有文字" },
      { default: () => h("span", "锚点") },
    );
    host.querySelector("span")?.dispatchEvent(new Event("mouseenter"));
    vi.advanceTimersByTime(200);
    await nextTick();

    expect(document.body.textContent).toContain("只有文字");
    app.unmount();
  });

  it("离开锚点后提示收起", async () => {
    vi.useFakeTimers();
    const { app, host } = mountTip(
      { text: "提示" },
      { default: () => h("span", "锚点") },
    );
    const anchor = host.querySelector("span");
    anchor?.dispatchEvent(new Event("mouseenter"));
    vi.advanceTimersByTime(200);
    await nextTick();
    expect(document.body.textContent).toContain("提示");

    anchor?.dispatchEvent(new Event("mouseleave"));
    await nextTick();
    expect(document.body.textContent).not.toContain("提示");
    app.unmount();
  });
});
