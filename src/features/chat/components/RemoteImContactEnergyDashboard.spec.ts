// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { createApp, nextTick } from "vue";
import { renderToString } from "vue/server-renderer";
import RemoteImContactEnergyDashboard from "./RemoteImContactEnergyDashboard.vue";
import type { RemoteImContactDashboardSnapshot } from "../../../types/app";
import { i18n } from "../../../i18n";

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
  app.use(i18n);
  return renderToString(app);
}

async function mountExpanded(patch: Partial<RemoteImContactDashboardSnapshot>) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(RemoteImContactEnergyDashboard, { snapshot: snapshot(patch) });
  app.use(i18n);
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
    expect(html).not.toContain("秘书调度中");
    expect(html).not.toContain("loading-spinner");
  });

  it("有巡检倒计时时胶囊显示巡检中与秒数", async () => {
    const html = await render({
      nextInspectionRemainingSeconds: 8.2,
      nextInspectionKind: "常规巡检",
    });
    expect(html).toContain("巡检中 · 9s");
  });

  it("busyKinds 为空数组时同空闲", async () => {
    const html = await render({ busyKinds: [] });
    expect(html).not.toContain("loading-spinner");
  });

  it("只有 expertReply 时显示应答中，无计数标记", async () => {
    const html = await render({ busyKinds: ["expertReply"] });
    expect(html).toContain("应答中");
    expect(html).toContain("loading-spinner");
    expect(html).not.toContain("秘书调度中");
    expect(html).not.toMatch(/\+\d/);
    expect(html).toContain("在场，能量 84.3/100 · 应答中");
  });

  it("只有 inspection 时显示秘书调度中", async () => {
    const html = await render({ busyKinds: ["inspection"] });
    expect(html).toContain("秘书调度中");
    expect(html).not.toContain("应答中");
    expect(html).not.toMatch(/\+\d/);
  });

  it("两种都有时胶囊只显示应答中并带 +1 计数，title 列出全部", async () => {
    const html = await render({ busyKinds: ["inspection", "expertReply"] });
    expect(html).toContain("应答中");
    expect(html).toContain("+1");
    // 胶囊内部不出现第二个完整文案（展开卡默认收起，SSR 不渲染）；title 属性里仍会带上
    expect(html).not.toMatch(/>秘书调度中</);
    expect(html).toContain("应答中、秘书调度中");
  });

  it("忙碌时在场绿点仍在", async () => {
    const html = await render({ busyKinds: ["expertReply"] });
    expect(html).toContain("bg-success");
  });
});

describe("RemoteImContactEnergyDashboard 展开卡进行中", () => {
  it("空闲时没有「进行中」行", async () => {
    const text = await mountExpanded({});
    expect(text).toContain("远程会话能量");
    expect(text).not.toContain("进行中");
  });

  it("只有 inspection 时列出「秘书判断调度中」", async () => {
    const text = await mountExpanded({ busyKinds: ["inspection"] });
    expect(text).toContain("进行中");
    expect(text).toContain("秘书判断调度中");
    expect(text).not.toContain("专家会话应答中");
  });

  it("两种都有时按专家会话应答在前的顺序列出", async () => {
    const text = await mountExpanded({ busyKinds: ["inspection", "expertReply"] });
    expect(text).toContain("进行中");
    expect(text.indexOf("专家会话应答中")).toBeGreaterThan(-1);
    expect(text.indexOf("专家会话应答中")).toBeLessThan(text.indexOf("秘书判断调度中"));
  });
});
