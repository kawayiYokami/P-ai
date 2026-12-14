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
 * - 普通行：引导与挂起都是「图标 + 文字」胶囊，文案同时进按钮与 title/aria-label，无排队钮
 * - 挂起行：「排队」钮在（播放三角 + 平静次级样式，不是琥珀实心）、引导钮恢复可点、撤回钮保留
 * - 引导行：只剩「引导中」禁用钮；非 user 来源（远程等）一行动作都没有（D3）
 * - 可视顺序即优先级：引导置顶、正常居中按创建时间、挂起沉底且同批按创建时间；解除后按创建时间落回正常批
 *
 * 第三颗钮的口径翻转了：按钮带图标，但断言只认 data-queue-* 挂点、可见文字与「有没有图标元素」，
 * 不绑死图标名——图标名一改测试就红，那才是当初想避的坑。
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
  const moves: Array<{ eventId: string; beforeEventId: string | null }> = [];
  const app = createApp({
    render: () =>
      h(InputPanelQueue, {
        queueEvents,
        userPersonaName: "红豆",
        ...props,
        onMarkGuided: (eventId: string) => guided.push(eventId),
        onSetHeld: (payload: { eventId: string; held: boolean }) => heldChanges.push(payload),
        onRecallToInput: (event: ChatQueueEvent) => recalled.push(event.id),
        onMoveQueueEvent: (payload: { eventId: string; beforeEventId: string | null }) => moves.push(payload),
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    guided,
    heldChanges,
    recalled,
    moves,
    query: (selector: string) => container.querySelector<HTMLElement>(selector),
    row: (id: string) => container.querySelector<HTMLElement>(`[data-queue-row="${id}"]`),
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
  it("普通行：引导与挂起都是图标加文字胶囊，挂起文案同步进 title", async () => {
    const queue = mountQueue([queueEvent()]);
    await nextTick();

    const recall = queue.query("[data-queue-recall]");
    expect(recall, "普通行必须有撤回钮").not.toBeNull();
    expect(recall!.textContent?.trim()).toBe("撤回");
    expect(recall!.querySelector("svg"), "撤回钮带图标").not.toBeNull();

    const guide = queue.query("[data-queue-guide]");
    expect(guide, "普通行必须有引导钮").not.toBeNull();
    expect(guide!.textContent?.trim()).toBe("引导");
    expect(guide!.getAttribute("title")).toBe("引导");
    expect(guide!.querySelector("svg"), "引导钮带图标").not.toBeNull();
    expect(guide!.classList.contains("btn-square"), "图标文字钮不用方钮规格").toBe(false);

    const hold = queue.query("[data-queue-hold]");
    expect(hold, "普通行必须有挂起钮").not.toBeNull();
    expect(hold!.textContent?.trim()).toBe("挂起");
    expect(hold!.getAttribute("title")).toBe("挂起");
    expect(hold!.querySelector("svg"), "挂起钮带图标").not.toBeNull();
    expect(hold!.classList.contains("btn-square"), "图标文字钮不用方钮规格").toBe(false);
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
    expect(guide!.querySelector("svg"), "引导钮带图标").not.toBeNull();
    expect((guide as HTMLButtonElement).disabled, "挂起行引导钮可点").toBe(false);
    expect(queue.query("[data-queue-held-badge]"), "挂起行不再有 held 徽章").toBeNull();

    const play = queue.query("[data-queue-play]");
    expect(play, "挂起行必须有排队钮").not.toBeNull();
    expect(play!.textContent?.trim()).toBe("排队");
    expect(play!.getAttribute("title")).toBe("解除挂起");
    expect(play!.querySelector("svg"), "排队钮带图标").not.toBeNull();
    expect(play!.classList.contains("btn-square"), "图标文字钮不用方钮规格").toBe(false);
    expect(play!.classList.contains("btn-warning"), "排队钮不再是琥珀实心，走平静次级样式").toBe(false);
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

  // 段内顺序就是后端 pending_queue 的顺序：前端只做「引导置顶、挂起沉底」的分区，
  // 不再按 createdAt 重排，否则拖拽调序改好的结果会被洗回原样。
  it("可视顺序：引导置顶、挂起沉底，同段以内保持后端顺序", async () => {
    const queue = mountQueue([
      queueEvent({ id: "held-late", messagePreview: "垫底二", createdAt: "2026-12-10T22:05:00+08:00", held: true }),
      queueEvent({ id: "normal-early", messagePreview: "正常一", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "guided", messagePreview: "引导", queueMode: "guided", createdAt: "2026-12-10T22:09:00+08:00" }),
      queueEvent({ id: "held-early", messagePreview: "垫底一", createdAt: "2026-12-10T22:02:00+08:00", held: true }),
      queueEvent({ id: "normal-late", messagePreview: "正常二", createdAt: "2026-12-10T22:04:00+08:00" }),
    ]);
    await nextTick();

    expect(queue.previews()).toEqual(["引导", "正常一", "正常二", "垫底二", "垫底一"]);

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

  it("外部会话只禁调序：撤回、挂起、解除都照常可点", async () => {
    const normal = mountQueue([queueEvent()], { reorderDisabled: true });
    await nextTick();
    expect((normal.query("[data-queue-recall]") as HTMLButtonElement).disabled).toBe(false);
    expect((normal.query("[data-queue-hold]") as HTMLButtonElement).disabled).toBe(false);
    normal.unmount();

    const held = mountQueue([queueEvent({ held: true })], { reorderDisabled: true });
    await nextTick();
    expect((held.query("[data-queue-play]") as HTMLButtonElement).disabled).toBe(false);
    held.unmount();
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
      "每个可移动行一个拖拽把手",
    ).toBe(5);
    expect(queue.container.querySelector(".overlay-scroll-area"), "列表容器走 OverlayScrollArea").not.toBeNull();
    expect(
      queue.container.querySelector(".overlay-scroll-area-scroller")?.className || "",
      "滚动区限高约 3.5 张行卡",
    ).toContain("max-h-[178px]");
    queue.unmount();
  });

  it("样板结构：队列卡包行卡（每行各自一张带边框的卡）、序号是块、三颗钮各带图标元素", async () => {
    const queue = mountQueue([queueEvent({ id: "n1", messagePreview: "第一条" })]);
    await nextTick();

    expect(queue.query("[data-queue-card]"), "外层队列卡在").not.toBeNull();
    const cardClass = queue.query("[data-queue-card]")!.className;
    expect(cardClass, "外层不再是一张自带底色的圆角卡").not.toContain("bg-base-100");
    expect(cardClass, "外层不再有圆角").not.toContain("rounded");
    const row = queue.row("n1");
    expect(row, "每行是一张独立卡").not.toBeNull();
    expect(row!.className, "行卡自己带描边").toContain("border");
    expect(row!.className, "行卡是圆角卡而不是平铺行").toContain("rounded-xl");
    expect(
      queue.container.querySelector("[data-queue-index]")!.className,
      "序号是浅灰底圆角块",
    ).toContain("bg-base-200");

    // 三颗钮：只断言「挂点 + 有图标元素 + 可见文字」，不绑死图标名
    for (const [hook, text] of [["[data-queue-guide]", "引导"], ["[data-queue-hold]", "挂起"], ["[data-queue-recall]", "撤回"]] as const) {
      const button = queue.query(hook);
      expect(button, `${text}钮按挂点找得到`).not.toBeNull();
      expect(button!.querySelector("svg"), `${text}钮带图标元素`).not.toBeNull();
      expect(button!.textContent?.trim(), `${text}钮保留可见文字`).toBe(text);
      expect(button!.getAttribute("aria-label"), `${text}钮有 aria-label`).toBeTruthy();
    }

    queue.unmount();
  });

});

/**
 * 调序守卫：「上移一位」只发 chat.queue_move 的一种语义——「放到前一条之前」，
 * 段外行（引导/挂起/非用户来源）不出上移钮，顺序永远等后端快照。
 */
describe("队列调序", () => {
  const threeNormal = () => [
    queueEvent({ id: "n1", messagePreview: "第一条", createdAt: "2026-12-10T22:01:00+08:00" }),
    queueEvent({ id: "n2", messagePreview: "第二条", createdAt: "2026-12-10T22:02:00+08:00" }),
    queueEvent({ id: "n3", messagePreview: "第三条", createdAt: "2026-12-10T22:03:00+08:00" }),
  ];

  /** 拖拽语义：把 source 拖到 target 上＝插到 target 之前。 */
  function dragRow(queue: ReturnType<typeof mountQueue>, sourceId: string, targetId: string) {
    queue.row(sourceId)!.dispatchEvent(new Event("dragstart"));
    queue.row(targetId)!.dispatchEvent(new Event("drop"));
  }

  it("拖到另一行上＝插到那一行之前，只发一条调序事件", async () => {
    const queue = mountQueue(threeNormal());
    await nextTick();
    dragRow(queue, "n3", "n1");
    await nextTick();
    expect(queue.moves).toEqual([{ eventId: "n3", beforeEventId: "n1" }]);
    queue.unmount();
  });

  it("只有段内可移动的行给把手：引导行没有，普通行有", async () => {
    const queue = mountQueue([
      queueEvent({ id: "g1", messagePreview: "引导", queueMode: "guided", createdAt: "2026-12-10T22:00:00+08:00" }),
      queueEvent({ id: "n1", messagePreview: "第一条", createdAt: "2026-12-10T22:01:00+08:00" }),
    ]);
    await nextTick();

    expect(queue.row("g1")!.querySelector("[data-queue-drag-handle]"), "引导行不可拖").toBeNull();
    expect(queue.row("n1")!.querySelector("[data-queue-drag-handle]"), "普通行可拖").not.toBeNull();
    queue.unmount();
  });

  it("外部会话（reorderDisabled）不给调序：没有把手、拖了也不发命令", async () => {
    const queue = mountQueue(threeNormal(), { reorderDisabled: true });
    await nextTick();

    expect(queue.row("n2")!.querySelector("[data-queue-drag-handle]")).toBeNull();
    dragRow(queue, "n3", "n1");
    await nextTick();
    expect(queue.moves).toEqual([]);
    queue.unmount();
  });
});
