// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../../i18n";
import InputPanelQueue from "./InputPanelQueue.vue";
import type { ChatQueueEvent } from "../../composables/use-chat-queue";

/**
 * 守卫：挂起是「压住这一条」，不是暂停整个队列，也不是引导的翻版。
 *
 * 钉五件事：
 * - 普通行：引导与挂起都是文字钮，文案同时进按钮与 title，无图标、无排队钮
 * - 挂起行：「排队」钮在、引导钮恢复可点、撤回钮保留
 * - 引导行：只剩「引导中」禁用钮；非 user 来源（远程等）一行动作都没有（D3）
 * - 可视顺序即优先级：引导置顶、正常居中按创建时间、挂起沉底且同批按创建时间；解除后按创建时间落回正常批
 * 三个按钮都不再挂图标，断言可见文字而不是 icon 名。
 */

function queueEvent(overrides: Partial<ChatQueueEvent> = {}): ChatQueueEvent {
  return {
    id: "event-1",
    source: "user",
    queueMode: "normal",
    createdAt: "2026-12-10T22:00:00+08:00",
    messagePreview: "排队中的消息",
    conversationId: "conversation-a",
    ...overrides,
  };
}

function mountQueue(queueEvents: ChatQueueEvent[], props: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const guided: string[] = [];
  const heldChanges: Array<{ eventId: string; held: boolean }> = [];
  const recalled: string[] = [];
  const app = createApp({
    render: () =>
      h(InputPanelQueue, {
        queueEvents,
        userPersonaName: "红豆",
        ...props,
        onMarkGuided: (eventId: string) => guided.push(eventId),
        onSetHeld: (payload: { eventId: string; held: boolean }) => heldChanges.push(payload),
        onRecallToInput: (event: ChatQueueEvent) => recalled.push(event.id),
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    guided,
    heldChanges,
    recalled,
    query: (selector: string) => container.querySelector<HTMLElement>(selector),
    previews: () => Array.from(container.querySelectorAll<HTMLElement>("[data-queue-preview]")).map((el) => String(el.textContent || "").trim()),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("队列行的挂起", () => {
  it("普通行：引导与挂起都是文字钮，挂起文案同步进 title", async () => {
    const queue = mountQueue([queueEvent()]);
    await nextTick();

    const recall = queue.query("[data-queue-recall]");
    expect(recall, "普通行必须有撤回钮").not.toBeNull();
    expect(recall!.textContent?.trim()).toBe("撤回");
    expect(recall!.querySelector("svg"), "撤回钮不再挂图标").toBeNull();

    const guide = queue.query("[data-queue-guide]");
    expect(guide, "普通行必须有引导钮").not.toBeNull();
    expect(guide!.textContent?.trim()).toBe("引导");
    expect(guide!.getAttribute("title")).toBe("引导");
    expect(guide!.querySelector("svg"), "引导钮不再挂图标").toBeNull();
    expect(guide!.classList.contains("btn-square"), "文字钮不再用方钮规格").toBe(false);

    const hold = queue.query("[data-queue-hold]");
    expect(hold, "普通行必须有挂起钮").not.toBeNull();
    expect(hold!.textContent?.trim()).toBe("挂起");
    expect(hold!.getAttribute("title")).toBe("挂起");
    expect(hold!.querySelector("svg"), "挂起钮不再挂图标").toBeNull();
    expect(hold!.classList.contains("btn-square"), "文字钮不再用方钮规格").toBe(false);
    expect(queue.query("[data-queue-held-badge]")).toBeNull();
    expect(queue.query("[data-queue-play]"), "普通行没有排队钮").toBeNull();

    queue.unmount();
  });

  it("挂起行：排队钮在、引导钮恢复可点、撤回钮保留", async () => {
    const queue = mountQueue([queueEvent({ held: true })]);
    await nextTick();

    const guide = queue.query("[data-queue-guide]");
    expect(guide, "挂起行引导钮恢复渲染").not.toBeNull();
    expect(guide!.textContent?.trim()).toBe("引导");
    expect(guide!.querySelector("svg"), "引导钮不再挂图标").toBeNull();
    expect((guide as HTMLButtonElement).disabled, "挂起行引导钮可点").toBe(false);
    expect(queue.query("[data-queue-held-badge]"), "挂起行不再有 held 徽章").toBeNull();

    const play = queue.query("[data-queue-play]");
    expect(play, "挂起行必须有排队钮").not.toBeNull();
    expect(play!.textContent?.trim()).toBe("排队");
    expect(play!.getAttribute("title")).toBe("解除挂起");
    expect(play!.querySelector("svg"), "排队钮不再挂图标").toBeNull();
    expect(play!.classList.contains("btn-square"), "文字钮不再用方钮规格").toBe(false);
    expect(play!.classList.contains("btn-warning"), "排队钮染 warning 色").toBe(true);
    expect(queue.container.textContent, "页面上不再出现「留中」").not.toContain("留中");
    expect(queue.query("[data-queue-hold]"), "挂起行不再给挂起钮").toBeNull();
    expect(queue.query("[data-queue-recall]"), "撤回钮保留").not.toBeNull();

    queue.unmount();
  });

  it("引导行：只有引导中，挂起/排队两个都不给也没有徽章", async () => {
    const queue = mountQueue([queueEvent({ queueMode: "guided" })]);
    await nextTick();

    expect(queue.query("[data-queue-guide]")!.textContent).toContain("引导中");
    expect((queue.query("[data-queue-guide]") as HTMLButtonElement).disabled).toBe(true);
    expect(queue.query("[data-queue-hold]")).toBeNull();
    expect(queue.query("[data-queue-play]")).toBeNull();
    expect(queue.query("[data-queue-held-badge]")).toBeNull();

    queue.unmount();
  });

  it("非用户来源（远程联系人）：撤回、引导、挂起一个都不给", async () => {
    const queue = mountQueue([queueEvent({ source: "remote_im", held: true })]);
    await nextTick();

    expect(queue.query("[data-queue-recall]")).toBeNull();
    expect(queue.query("[data-queue-guide]")).toBeNull();
    expect(queue.query("[data-queue-hold]")).toBeNull();
    expect(queue.query("[data-queue-play]")).toBeNull();

    queue.unmount();
  });

  it("点挂起抛 setHeld(true)，点排队抛 setHeld(false)，挂起行点引导只抛 markGuided 不抛 held", async () => {
    const normal = mountQueue([queueEvent()]);
    await nextTick();
    normal.query("[data-queue-hold]")!.click();
    normal.query("[data-queue-guide]")!.click();
    await nextTick();
    expect(normal.heldChanges).toEqual([{ eventId: "event-1", held: true }]);
    expect(normal.guided).toEqual(["event-1"]);
    normal.unmount();

    const held = mountQueue([queueEvent({ held: true })]);
    await nextTick();
    held.query("[data-queue-guide]")!.click();
    await nextTick();
    expect(held.guided).toEqual(["event-1"]);
    expect(held.heldChanges, "点引导不抛 held").toEqual([]);
    held.query("[data-queue-play]")!.click();
    await nextTick();
    expect(held.heldChanges).toEqual([{ eventId: "event-1", held: false }]);
    held.unmount();
  });

  it("可视顺序：引导置顶、正常居中按创建时间、多个挂起沉底且内部按创建时间", async () => {
    const queue = mountQueue([
      queueEvent({ id: "held-late", messagePreview: "垫底二", createdAt: "2026-12-10T22:05:00+08:00", held: true }),
      queueEvent({ id: "normal-early", messagePreview: "正常一", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "guided", messagePreview: "引导", queueMode: "guided", createdAt: "2026-12-10T22:09:00+08:00" }),
      queueEvent({ id: "held-early", messagePreview: "垫底一", createdAt: "2026-12-10T22:02:00+08:00", held: true }),
      queueEvent({ id: "normal-late", messagePreview: "正常二", createdAt: "2026-12-10T22:04:00+08:00" }),
    ]);
    await nextTick();

    expect(queue.previews()).toEqual(["引导", "正常一", "正常二", "垫底一", "垫底二"]);

    queue.unmount();
  });

  it("解除挂起后按创建时间落回正常批：不插队头，也不留在底部", async () => {
    const heldMiddle = mountQueue([
      queueEvent({ id: "normal-early", messagePreview: "正常一", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "was-held", messagePreview: "中段", createdAt: "2026-12-10T22:03:00+08:00", held: true }),
      queueEvent({ id: "normal-late", messagePreview: "正常二", createdAt: "2026-12-10T22:05:00+08:00" }),
    ]);
    await nextTick();
    expect(heldMiddle.previews(), "挂起时沉底").toEqual(["正常一", "正常二", "中段"]);

    heldMiddle.unmount();

    const released = mountQueue([
      queueEvent({ id: "normal-early", messagePreview: "正常一", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "was-held", messagePreview: "中段", createdAt: "2026-12-10T22:03:00+08:00", held: false }),
      queueEvent({ id: "normal-late", messagePreview: "正常二", createdAt: "2026-12-10T22:05:00+08:00" }),
    ]);
    await nextTick();
    expect(released.previews(), "解除后按创建时间回中间").toEqual(["正常一", "中段", "正常二"]);

    released.unmount();
  });

  it("外部会话禁用时挂起钮与排队钮不可点", async () => {
    const normal = mountQueue([queueEvent()], { actionsDisabled: true });
    await nextTick();
    expect((normal.query("[data-queue-hold]") as HTMLButtonElement).disabled).toBe(true);
    normal.unmount();

    const held = mountQueue([queueEvent({ held: true })], { actionsDisabled: true });
    await nextTick();
    expect((held.query("[data-queue-play]") as HTMLButtonElement).disabled).toBe(true);
    held.unmount();
  });

  it("队列头：有挂起时标题拆成等待/挂起两段计数，呼吸灯只在有可发消息时动", async () => {
    const mixed = mountQueue([
      queueEvent({ id: "n1", messagePreview: "正常一", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "h1", messagePreview: "挂起一", createdAt: "2026-12-10T22:02:00+08:00", held: true }),
    ]);
    await nextTick();
    expect(mixed.query("[data-queue-title]")!.textContent).toBe("待发送队列 (1 等待 / 1 挂起)");
    expect(mixed.query("[data-queue-header]")!.querySelector(".animate-ping"), "有可发消息时呼吸灯在动").not.toBeNull();
    mixed.unmount();

    const allHeld = mountQueue([
      queueEvent({ id: "h1", messagePreview: "挂起一", held: true }),
      queueEvent({ id: "h2", messagePreview: "挂起二", held: true }),
    ]);
    await nextTick();
    expect(allHeld.query("[data-queue-title]")!.textContent).toBe("待发送队列 (0 等待 / 2 挂起)");
    expect(allHeld.query("[data-queue-header]")!.querySelector(".animate-ping"), "全挂起时呼吸灯停下").toBeNull();
    expect(allHeld.query("[data-queue-hold-all]")!.textContent?.trim()).toBe("全部恢复");
    allHeld.unmount();
  });

  it("全部挂起逐条只压可挂起行，全部恢复逐条放开挂起行", async () => {
    const queue = mountQueue([
      queueEvent({ id: "g1", messagePreview: "引导", queueMode: "guided", createdAt: "2026-12-10T22:00:00+08:00" }),
      queueEvent({ id: "n1", messagePreview: "正常一", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "n2", messagePreview: "正常二", createdAt: "2026-12-10T22:02:00+08:00" }),
      queueEvent({ id: "r1", source: "remote_im", messagePreview: "远程", createdAt: "2026-12-10T22:03:00+08:00" }),
    ]);
    await nextTick();
    expect(queue.query("[data-queue-title]")!.textContent).toBe("待发送队列 (4)");
    expect(queue.query("[data-queue-hold-all]")!.textContent?.trim()).toBe("全部挂起");

    queue.query("[data-queue-hold-all]")!.click();
    await nextTick();
    expect(queue.heldChanges, "只压用户侧可挂起行，引导行与远程行不动").toEqual([
      { eventId: "n1", held: true },
      { eventId: "n2", held: true },
    ]);
    queue.unmount();

    const heldQueue = mountQueue([
      queueEvent({ id: "h1", messagePreview: "挂起一", createdAt: "2026-12-10T22:01:00+08:00", held: true }),
      queueEvent({ id: "h2", messagePreview: "挂起二", createdAt: "2026-12-10T22:02:00+08:00", held: true }),
      queueEvent({ id: "r1", source: "remote_im", messagePreview: "远程挂起", createdAt: "2026-12-10T22:03:00+08:00", held: true }),
    ]);
    await nextTick();
    heldQueue.query("[data-queue-hold-all]")!.click();
    await nextTick();
    expect(heldQueue.heldChanges, "逐条放开每一行挂起行").toEqual([
      { eventId: "h1", held: false },
      { eventId: "h2", held: false },
      { eventId: "r1", held: false },
    ]);
    heldQueue.unmount();
  });

  it("折叠后只剩单行摘要（首条内容 + 等 N 条排队中），点摘要整行展开", async () => {
    const queue = mountQueue([
      queueEvent({ id: "n1", messagePreview: "第一条内容", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "n2", messagePreview: "第二条内容", createdAt: "2026-12-10T22:02:00+08:00" }),
    ]);
    await nextTick();
    expect(queue.previews()).toEqual(["第一条内容", "第二条内容"]);

    queue.query("[data-queue-collapse]")!.click();
    await nextTick();
    expect(queue.previews(), "折叠后列表行全部收起").toEqual([]);
    expect(queue.query("[data-queue-collapsed-preview]")!.textContent).toBe("第一条内容");
    expect(queue.container.textContent).toContain("等 2 条排队中");
    expect(queue.container.textContent).toContain("展开管理");

    queue.query("[data-queue-collapsed-bar]")!.click();
    await nextTick();
    expect(queue.previews(), "点摘要行展开回完整列表").toEqual(["第一条内容", "第二条内容"]);
    queue.unmount();
  });

  it("行前序号按可视顺序渲染、拖拽挂点在每行、列表走内部滚动容器", async () => {
    const queue = mountQueue([
      queueEvent({ id: "n2", messagePreview: "第二条", createdAt: "2026-12-10T22:02:00+08:00" }),
      queueEvent({ id: "n1", messagePreview: "第一条", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "n3", messagePreview: "第三条", createdAt: "2026-12-10T22:03:00+08:00" }),
      queueEvent({ id: "n4", messagePreview: "第四条", createdAt: "2026-12-10T22:04:00+08:00" }),
      queueEvent({ id: "n5", messagePreview: "第五条", createdAt: "2026-12-10T22:05:00+08:00" }),
    ]);
    await nextTick();

    const indexes = Array.from(queue.container.querySelectorAll<HTMLElement>("[data-queue-index]"))
      .map((el) => String(el.textContent || "").trim());
    expect(indexes).toEqual(["#1", "#2", "#3", "#4", "#5"]);
    expect(
      queue.container.querySelectorAll("[data-queue-drag-handle]").length,
      "每行留一个拖拽手柄挂点（本轮不出按钮、不接拖拽）",
    ).toBe(5);
    expect(queue.container.querySelector(".overlay-scroll-area"), "列表容器走 OverlayScrollArea").not.toBeNull();
    expect(
      queue.container.querySelector(".overlay-scroll-area-scroller")?.className || "",
      "滚动区限高约 3.5 行",
    ).toContain("max-h-[112px]");
    queue.unmount();
  });
});
