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
    handle: (id: string) => container.querySelector<HTMLElement>(`[data-queue-row="${id}"] [data-queue-drag-handle]`),
    previews: () => Array.from(container.querySelectorAll<HTMLElement>("[data-queue-preview]")).map((el) => String(el.textContent || "").trim()),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

/**
 * 合成拖拽事件：happy-dom 不做真实拖拽，这里只做「事件路由 + 状态机」层面的验证。
 * clientY 传负值表示落在行的上沿（放到该行之前），正值表示下沿（放到下一行之前）。
 */
function fireDrag(el: Element, type: string, clientY = -1): Event {
  const event = Object.assign(new Event(type, { bubbles: true, cancelable: true }), { clientY });
  el.dispatchEvent(event);
  return event;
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
      "每行都留一个拖拽手柄挂点",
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

  it("副标题：有执行者名且主会话在忙才出现，空闲或没名字时整段不渲染", async () => {
    const busy = mountQueue([queueEvent()], { executorName: "桑多涅", sessionState: "assistant_streaming" });
    await nextTick();
    const subtitle = busy.query("[data-queue-subtitle]");
    expect(subtitle, "忙碌时有副标题").not.toBeNull();
    expect(subtitle!.textContent).toContain("桑多涅");
    expect(subtitle!.textContent).toContain("正在执行当前任务");
    expect(busy.query("[data-queue-hint]")!.textContent).toContain("桑多涅");
    busy.unmount();

    const idle = mountQueue([queueEvent()], { executorName: "桑多涅", sessionState: "idle" });
    await nextTick();
    expect(idle.query("[data-queue-subtitle]"), "空闲时不说正在执行").toBeNull();
    idle.unmount();

    const nameless = mountQueue([queueEvent()], { sessionState: "assistant_streaming" });
    await nextTick();
    expect(nameless.query("[data-queue-subtitle]"), "没有执行者名时不编名字").toBeNull();
    nameless.unmount();
  });
});

/**
 * 调序守卫：拖拽与「上移」都只发 chat.queue_move 的一种语义——「放到某条之前」，
 * 段外行（引导/挂起/非用户来源）不给手柄交互也不接落点，顺序永远等后端快照。
 */
describe("队列调序", () => {
  const threeNormal = () => [
    queueEvent({ id: "n1", messagePreview: "第一条", createdAt: "2026-12-10T22:01:00+08:00" }),
    queueEvent({ id: "n2", messagePreview: "第二条", createdAt: "2026-12-10T22:02:00+08:00" }),
    queueEvent({ id: "n3", messagePreview: "第三条", createdAt: "2026-12-10T22:03:00+08:00" }),
  ];

  it("拖到某行上沿：被拖行 id + 目标行 id 一起抛出（放到目标行之前）", async () => {
    const queue = mountQueue(threeNormal());
    await nextTick();

    fireDrag(queue.handle("n1")!, "dragstart");
    await nextTick();
    fireDrag(queue.row("n3")!, "dragover", -1);
    fireDrag(queue.row("n3")!, "drop", -1);
    await nextTick();

    expect(queue.moves).toEqual([{ eventId: "n1", beforeEventId: "n3" }]);
    queue.unmount();
  });

  it("拖到末行下沿：落到段尾，beforeEventId 传 null", async () => {
    const queue = mountQueue(threeNormal());
    await nextTick();

    fireDrag(queue.handle("n1")!, "dragstart");
    await nextTick();
    fireDrag(queue.row("n3")!, "dragover", 5);
    fireDrag(queue.row("n3")!, "drop", 5);
    await nextTick();

    expect(queue.moves).toEqual([{ eventId: "n1", beforeEventId: null }]);
    queue.unmount();
  });

  it("顺序没变的落点不发命令（拖到当前下一条之前）", async () => {
    const queue = mountQueue(threeNormal());
    await nextTick();

    fireDrag(queue.handle("n1")!, "dragstart");
    await nextTick();
    fireDrag(queue.row("n2")!, "dragover", -1);
    fireDrag(queue.row("n2")!, "drop", -1);
    await nextTick();

    expect(queue.moves, "n1 本来就在 n2 前面，这次拖拽不该发命令").toEqual([]);
    queue.unmount();
  });

  it("跨段行不给手柄拖拽、也不接落点：引导行与挂起行都不触发调用", async () => {
    const queue = mountQueue([
      queueEvent({ id: "g1", messagePreview: "引导", queueMode: "guided", createdAt: "2026-12-10T22:00:00+08:00" }),
      queueEvent({ id: "n1", messagePreview: "正常", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "h1", messagePreview: "挂起", createdAt: "2026-12-10T22:02:00+08:00", held: true }),
    ]);
    await nextTick();

    expect(queue.handle("g1")!.getAttribute("draggable"), "引导行不可拖").not.toBe("true");
    expect(queue.handle("h1")!.getAttribute("draggable"), "挂起行不可拖").not.toBe("true");
    expect(queue.handle("n1")!.getAttribute("draggable"), "段内行可拖").toBe("true");

    fireDrag(queue.handle("n1")!, "dragstart");
    await nextTick();
    fireDrag(queue.row("g1")!, "dragover", -1);
    fireDrag(queue.row("g1")!, "drop", -1);
    fireDrag(queue.row("h1")!, "dragover", -1);
    fireDrag(queue.row("h1")!, "drop", -1);
    await nextTick();

    expect(queue.moves, "落点是段外行时一律不触发调序").toEqual([]);
    queue.unmount();
  });

  it("拖拽中：被拖行降透明度、落点行显示上边线", async () => {
    const queue = mountQueue(threeNormal());
    await nextTick();

    fireDrag(queue.handle("n1")!, "dragstart");
    await nextTick();
    expect(queue.row("n1")!.className, "被拖行降透明度").toContain("opacity-40");

    fireDrag(queue.row("n3")!, "dragover", -1);
    await nextTick();
    expect(queue.row("n3")!.className, "落点上沿画一条 primary 边线").toContain("inset_0_2px_0");
    expect(queue.row("n3")!.className, "上沿不画下边线").not.toContain("inset_0_-2px_0");

    fireDrag(queue.handle("n1")!, "dragend");
    await nextTick();
    expect(queue.row("n1")!.className, "拖完复位").not.toContain("opacity-40");
    expect(queue.row("n3")!.className, "落点提示复位").not.toContain("inset_0_2px_0");
    queue.unmount();
  });

  it("上移钮只在上一行也在段内时出现，点了移到前一条之前", async () => {
    const queue = mountQueue(threeNormal());
    await nextTick();

    expect(queue.row("n1")!.querySelector("[data-queue-move-up]"), "第一行没有上移钮").toBeNull();
    const second = queue.row("n2")!.querySelector<HTMLElement>("[data-queue-move-up]");
    expect(second, "第二行有上移钮").not.toBeNull();
    second!.click();
    await nextTick();
    expect(queue.moves).toEqual([{ eventId: "n2", beforeEventId: "n1" }]);
    queue.unmount();
  });

  it("上邻是引导行时该行也不出上移钮（跨段不能调）", async () => {
    const queue = mountQueue([
      queueEvent({ id: "g1", messagePreview: "引导", queueMode: "guided", createdAt: "2026-12-10T22:00:00+08:00" }),
      queueEvent({ id: "n1", messagePreview: "第一条", createdAt: "2026-12-10T22:01:00+08:00" }),
      queueEvent({ id: "n2", messagePreview: "第二条", createdAt: "2026-12-10T22:02:00+08:00" }),
    ]);
    await nextTick();

    expect(queue.row("n1")!.querySelector("[data-queue-move-up]"), "上邻是引导，不给上移").toBeNull();
    expect(queue.row("n2")!.querySelector("[data-queue-move-up]"), "上邻同为段内行，给上移").not.toBeNull();
    queue.unmount();
  });

  it("外部会话（actionsDisabled）不给调序：手柄不可拖、没有上移钮、不触发命令", async () => {
    const queue = mountQueue(threeNormal(), { actionsDisabled: true });
    await nextTick();

    expect(queue.handle("n2")!.getAttribute("draggable")).not.toBe("true");
    expect(queue.row("n2")!.querySelector("[data-queue-move-up]")).toBeNull();

    fireDrag(queue.handle("n1")!, "dragstart");
    await nextTick();
    fireDrag(queue.row("n3")!, "dragover", -1);
    fireDrag(queue.row("n3")!, "drop", -1);
    await nextTick();

    expect(queue.moves).toEqual([]);
    queue.unmount();
  });
});
