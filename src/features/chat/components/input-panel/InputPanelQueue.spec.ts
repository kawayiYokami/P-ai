// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../../i18n";
import InputPanelQueue from "./InputPanelQueue.vue";
import type { ChatQueueEvent } from "../../composables/use-chat-queue";

/**
 * 守卫：留中是「压住这一条」，不是暂停整个队列，也不是引导的翻版。
 *
 * 钉五件事：
 * - 普通行：引导图标钮（arrow-up）与暂停图标钮并存可选，文案只在 title、无播放钮
 * - 留中行：播放图标钮（与暂停同位置同规格）在、引导图标钮恢复且可点、没有「解除留中」文字钮，撤回钮保留
 * - 引导行：暂停/播放两个都不给，只剩「引导中」禁用钮；非 user 来源（远程等）一行动作都没有（D3）
 * - 可视顺序即优先级：引导置顶、正常居中按创建时间、留中沉底且同批按创建时间；解除后按创建时间落回正常批
 * 暂停/播放钮的文案只进 title，按钮里只有图标——断言里同时检查 title 与可见文字。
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

describe("队列行的留中", () => {
  it("普通行：引导钮在、暂停钮在，暂停钮是图标钮且文案只在 title", async () => {
    const queue = mountQueue([queueEvent()]);
    await nextTick();

    const guide = queue.query("[data-queue-guide]");
    const hold = queue.query("[data-queue-hold]");
    expect(guide, "普通行必须有引导钮").not.toBeNull();
    expect(guide!.textContent?.trim(), "引导钮不铺可见文字").toBe("");
    expect(guide!.getAttribute("title")).toBe("引导");
    expect(guide!.classList.contains("btn-square"), "与撤回同一套方钮规格").toBe(true);
    const guideIcon = guide!.querySelector("svg");
    expect(guideIcon, "引导钮里要有 arrow-up 图标").not.toBeNull();
    expect(guideIcon!.querySelector("path")?.getAttribute("d"), "arrow-up 图标路径").toBe(
      "M17.9998 15C17.9998 15 13.5809 9.00001 11.9998 9C10.4187 8.99999 5.99985 15 5.99985 15",
    );
    expect(hold, "普通行必须有留中钮").not.toBeNull();
    expect(hold!.getAttribute("title")).toBe("留中");
    expect(hold!.textContent?.trim(), "暂停钮里不铺文字").toBe("");
    expect(hold!.querySelector("svg"), "暂停钮里要有图标").not.toBeNull();
    expect(hold!.classList.contains("btn-square"), "与撤回同一套方钮规格").toBe(true);
    expect(queue.query("[data-queue-held-badge]")).toBeNull();
    expect(queue.query("[data-queue-play]"), "普通行没有播放钮").toBeNull();

    queue.unmount();
  });

  it("留中行：播放钮在、引导钮恢复可点、没有解除留中文字钮，撤回钮保留", async () => {
    const queue = mountQueue([queueEvent({ held: true })]);
    await nextTick();

    const guide = queue.query("[data-queue-guide]");
    expect(guide, "留中行引导钮恢复渲染").not.toBeNull();
    expect(guide!.textContent?.trim(), "引导钮不铺可见文字").toBe("");
    expect(guide!.getAttribute("title")).toBe("引导");
    expect(guide!.classList.contains("btn-square"), "与撤回同一套方钮规格").toBe(true);
    const heldGuideIcon = guide!.querySelector("svg");
    expect(heldGuideIcon, "留中行引导钮里要有 arrow-up 图标").not.toBeNull();
    expect(heldGuideIcon!.querySelector("path")?.getAttribute("d"), "arrow-up 图标路径").toBe(
      "M17.9998 15C17.9998 15 13.5809 9.00001 11.9998 9C10.4187 8.99999 5.99985 15 5.99985 15",
    );
    expect((guide as HTMLButtonElement).disabled, "留中行引导钮可点").toBe(false);
    expect(queue.query("[data-queue-held-badge]"), "留中行不再有 held 徽章").toBeNull();

    const play = queue.query("[data-queue-play]");
    expect(play, "留中行必须有播放钮").not.toBeNull();
    expect(play!.getAttribute("title")).toBe("解除留中");
    expect(play!.textContent?.trim(), "播放钮里不铺文字").toBe("");
    expect(play!.querySelector("svg"), "播放钮里要有图标").not.toBeNull();
    expect(play!.classList.contains("btn-square"), "与暂停钮同一套方钮规格").toBe(true);
    expect(play!.classList.contains("btn-warning"), "播放钮染 warning 色").toBe(true);
    expect(queue.container.textContent, "没有解除留中文字钮").not.toContain("解除留中");
    expect(queue.query("[data-queue-hold]"), "留中行不再给暂停钮").toBeNull();
    expect(queue.query("[data-queue-recall]"), "撤回钮保留").not.toBeNull();

    queue.unmount();
  });

  it("引导行：只有引导中，暂停/播放两个都不给也没有徽章", async () => {
    const queue = mountQueue([queueEvent({ queueMode: "guided" })]);
    await nextTick();

    expect(queue.query("[data-queue-guide]")!.textContent).toContain("引导中");
    expect((queue.query("[data-queue-guide]") as HTMLButtonElement).disabled).toBe(true);
    expect(queue.query("[data-queue-hold]")).toBeNull();
    expect(queue.query("[data-queue-play]")).toBeNull();
    expect(queue.query("[data-queue-held-badge]")).toBeNull();

    queue.unmount();
  });

  it("非用户来源（远程联系人）：撤回、引导、留中一个都不给", async () => {
    const queue = mountQueue([queueEvent({ source: "remote_im", held: true })]);
    await nextTick();

    expect(queue.query("[data-queue-recall]")).toBeNull();
    expect(queue.query("[data-queue-guide]")).toBeNull();
    expect(queue.query("[data-queue-hold]")).toBeNull();
    expect(queue.query("[data-queue-play]")).toBeNull();

    queue.unmount();
  });

  it("点暂停抛 setHeld(true)，点播放抛 setHeld(false)，留中行点引导只抛 markGuided 不抛 held", async () => {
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

  it("可视顺序：引导置顶、正常居中按创建时间、多个留中沉底且内部按创建时间", async () => {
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

  it("解除留中后按创建时间落回正常批：不插队头，也不留在底部", async () => {
    const heldMiddle = mountQueue([
      queueEvent({ id: "normal-early", messagePreview: "正常一", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "was-held", messagePreview: "中段", createdAt: "2026-12-10T22:03:00+08:00", held: true }),
      queueEvent({ id: "normal-late", messagePreview: "正常二", createdAt: "2026-12-10T22:05:00+08:00" }),
    ]);
    await nextTick();
    expect(heldMiddle.previews(), "留中时沉底").toEqual(["正常一", "正常二", "中段"]);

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

  it("外部会话禁用时暂停钮与播放钮不可点", async () => {
    const normal = mountQueue([queueEvent()], { actionsDisabled: true });
    await nextTick();
    expect((normal.query("[data-queue-hold]") as HTMLButtonElement).disabled).toBe(true);
    normal.unmount();

    const held = mountQueue([queueEvent({ held: true })], { actionsDisabled: true });
    await nextTick();
    expect((held.query("[data-queue-play]") as HTMLButtonElement).disabled).toBe(true);
    held.unmount();
  });
});
