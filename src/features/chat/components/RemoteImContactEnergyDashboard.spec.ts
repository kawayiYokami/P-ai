// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { createApp, nextTick } from "vue";
import { renderToString } from "vue/server-renderer";
import RemoteImContactEnergyDashboard from "./RemoteImContactEnergyDashboard.vue";
import type { RemoteImContactDashboardSnapshot } from "../../../types/app";

function snapshot(patch: Partial<RemoteImContactDashboardSnapshot> = {}): RemoteImContactDashboardSnapshot {
  return {
    contactId: "contact-1",
    energy: 84.3,
    maximumEnergy: 100,
    energyPercent: 84.3,
    energyRecoveryPerSecond: 0.5,
    presence: "present",
    lastPresenceAt: undefined,
    nextInspectionRemainingSeconds: null,
    nextInspectionKind: null,
    watermark: "w1",
    updatedAt: "2026-11-29T10:00:00Z",
    ...patch,
  };
}

async function render(patch: Partial<RemoteImContactDashboardSnapshot>) {
  const app = createApp(RemoteImContactEnergyDashboard, { snapshot: snapshot(patch) });
  return renderToString(app);
}

async function mountExpanded(patch: Partial<RemoteImContactDashboardSnapshot>) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(RemoteImContactEnergyDashboard, { snapshot: snapshot(patch) });
  app.mount(container);
  const button = container.querySelector("button");
  expect(button).not.toBeNull();
  button!.click();
  await nextTick();
  const text = container.textContent ?? "";
  app.unmount();
  container.remove();
  return text;
}

describe("RemoteImContactEnergyDashboard 忙碌指示", () => {
  it("busyKinds 缺失时与空闲一致：不渲染忙碌文案", async () => {
    const html = await render({});
    expect(html).toContain("在场");
    expect(html).not.toContain("应答中");
    expect(html).not.toContain("巡检中");
    expect(html).not.toContain("loading-spinner");
  });

  it("busyKinds 为空数组时同空闲", async () => {
    const html = await render({ busyKinds: [] });
    expect(html).not.toContain("loading-spinner");
  });

  it("只有 replyDelegate 时显示应答中，无计数标记", async () => {
    const html = await render({ busyKinds: ["replyDelegate"] });
    expect(html).toContain("应答中");
    expect(html).toContain("loading-spinner");
    expect(html).not.toContain("巡检中");
    expect(html).not.toMatch(/\+\d/);
    expect(html).toContain("在场，能量 84.3/100，应答中");
  });

  it("只有 inspection 时显示巡检中", async () => {
    const html = await render({ busyKinds: ["inspection"] });
    expect(html).toContain("巡检中");
    expect(html).not.toContain("应答中");
    expect(html).not.toMatch(/\+\d/);
  });

  it("两种都有时胶囊只显示应答中并带 +1 计数，title 列出全部", async () => {
    const html = await render({ busyKinds: ["inspection", "replyDelegate"] });
    expect(html).toContain("应答中");
    expect(html).toContain("+1");
    // 胶囊内部不出现第二个完整文案（展开卡默认收起，SSR 不渲染）；title 属性里仍会带上
    expect(html).not.toMatch(/>巡检中</);
    expect(html).toContain("应答中、巡检中");
  });

  it("忙碌时在场绿点仍在", async () => {
    const html = await render({ busyKinds: ["replyDelegate"] });
    expect(html).toContain("bg-success");
  });
});

describe("RemoteImContactEnergyDashboard 展开卡进行中", () => {
  it("空闲时没有「进行中」行", async () => {
    const text = await mountExpanded({});
    expect(text).toContain("远程会话能量");
    expect(text).not.toContain("进行中");
  });

  it("只有 inspection 时列出「巡检执行中」", async () => {
    const text = await mountExpanded({ busyKinds: ["inspection"] });
    expect(text).toContain("进行中");
    expect(text).toContain("巡检执行中");
    expect(text).not.toContain("应答委托运行中");
  });

  it("两种都有时按应答委托在前的顺序列出", async () => {
    const text = await mountExpanded({ busyKinds: ["inspection", "replyDelegate"] });
    expect(text).toContain("进行中");
    expect(text.indexOf("应答委托运行中")).toBeGreaterThan(-1);
    expect(text.indexOf("应答委托运行中")).toBeLessThan(text.indexOf("巡检执行中"));
  });
});
