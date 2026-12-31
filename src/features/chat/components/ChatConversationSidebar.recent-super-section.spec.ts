// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import { i18n } from "../../../i18n";
import type { ChatConversationOverviewItem } from "../../../types/app";

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
  };
});

import ChatConversationSidebar from "./ChatConversationSidebar.vue";

function hoursAgo(hours: number): string {
  return new Date(Date.now() - hours * 3600 * 1000).toISOString();
}

function remoteItem(id: string, lastMessageAt: string): ChatConversationOverviewItem {
  return {
    conversationId: id,
    kind: "remote_im_contact",
    title: id,
    lastMessageAt,
    updatedAt: lastMessageAt,
    channelId: "ch-1",
    channelName: "微信群",
  } as ChatConversationOverviewItem;
}

function localItem(id: string, lastMessageAt: string): ChatConversationOverviewItem {
  return {
    conversationId: id,
    kind: "local_unarchived",
    title: id,
    lastMessageAt,
    updatedAt: lastMessageAt,
  } as ChatConversationOverviewItem;
}

async function mountSidebar(items: ChatConversationOverviewItem[], activeTab: "local" | "contact", activeConversationId = "") {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const props = reactive({
    items,
    activeConversationId,
    userAlias: "红豆",
    userAvatarUrl: "",
    personaNameMap: {},
    personaAvatarUrlMap: {},
    activeTab,
    chatModelOptions: [],
    apiProviders: [],
    currentWorkspaceRootPath: "",
  });
  const app = createApp({ render: () => h(ChatConversationSidebar, props) });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  await nextTick();
  return {
    container,
    props,
    text: () => container.textContent || "",
    recentArea: () => container.querySelector(".super-section") as HTMLElement | null,
    /** 会话行：ChatConversationItem 内层卡片的固定类名 */
    recentRowCount: () =>
      container.querySelector(".super-section")?.querySelectorAll('[class~="group/item"]').length ?? 0,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

function recentHeaderCount(container: HTMLElement): number {
  return Array.from(container.querySelectorAll("button")).filter(
    (button) => String(button.title || "") === i18n.global.t("chat.recentConversations"),
  ).length;
}

async function pickTimeWindowHours(view: { container: HTMLElement }, hours: number) {
  const clockTrigger = Array.from(view.container.querySelectorAll("button")).find(
    (button) => [12, 24, 48, 72].some((count) => button.title === i18n.global.t("chat.recentWithinHours", { count })),
  );
  expect(clockTrigger).toBeTruthy();
  clockTrigger!.click();
  console.log("DEBUG-SYNC", clockTrigger!.getAttribute("aria-expanded"), clockTrigger!.isConnected);
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
  console.log("DEBUG-TRIGGER", hours, JSON.stringify(Array.from(document.querySelectorAll("button.conversation-heading-action")).map((b) => [b.getAttribute("title"), b.getAttribute("aria-expanded")])));
  console.log("DEBUG-BTNS", hours, Array.from(document.body.querySelectorAll("button")).map((b) => b.textContent).slice(-20));
  const option = Array.from(document.body.querySelectorAll("button")).find(
    (button) => String(button.textContent || "").includes(i18n.global.t("chat.recentWithinHours", { count: hours })),
  );
  expect(option).toBeTruthy();
  option!.click();
  await nextTick();
  await nextTick();
}

async function pickGrouping(view: { container: HTMLElement }, triggerIndex: number, label: string) {
  const triggers = view.container.querySelectorAll<HTMLButtonElement>('button[aria-label="切换分类"]');
  triggers[triggerIndex].click();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
  const option = Array.from(document.body.querySelectorAll<HTMLElement>('[role="menuitemradio"]')).find((item) => item.textContent?.trim() === label);
  expect(option).toBeTruthy();
  option!.click();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
  // Reka 菜单关闭后会把焦点还给触发器；等这一拍落定，后续弹出的浮层才不会被焦点检查关掉。
  await new Promise((resolve) => setTimeout(resolve, 20));
  await nextTick();
}

function recentButton(view: { recentArea: () => HTMLElement | null }, label: string) {
  return Array.from(view.recentArea()?.querySelectorAll("button") || []).find((button) => button.textContent?.trim() === label);
}

async function clickRecentButton(view: { recentArea: () => HTMLElement | null }, label: string) {
  const button = recentButton(view, label);
  expect(button).toBeTruthy();
  button!.click();
  await nextTick();
  await nextTick();
}

describe("侧栏「最近」超级区块两个 tab 共用", () => {
  beforeEach(() => {
    // 时间窗口偏好会写 localStorage；每个用例回到默认 24 小时
    window.localStorage.clear();
  });

  it("最近与分类区共用分类状态，入口图标不会随选项改变", async () => {
    const view = await mountSidebar([localItem("local-fresh", hoursAgo(1))], "local");
    try {
      const triggers = view.container.querySelectorAll<HTMLButtonElement>('button[aria-label="切换分类"]');
      expect(triggers).toHaveLength(2);
      expect(view.recentArea()?.contains(triggers[0])).toBe(true);
      const icon = triggers[0].querySelector("svg")!.innerHTML;
      expect(triggers[1].querySelector("svg")!.innerHTML).toBe(icon);
      await pickGrouping(view, 0, i18n.global.t("chat.groupingByWorkspace"));
      expect(view.container.querySelectorAll(".super-section")[1].firstElementChild?.textContent).toContain(i18n.global.t("chat.groupingByWorkspace"));
      expect(document.body.querySelector('[role="menuitemradio"]')).toBeNull();
      triggers[1].click();
      await new Promise((resolve) => setTimeout(resolve, 0));
      const selected = document.body.querySelector('[role="menuitemradio"][aria-checked="true"]');
      expect(selected?.textContent?.trim()).toBe(i18n.global.t("chat.groupingByWorkspace"));
      selected!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      await nextTick();
      await pickGrouping(view, 1, i18n.global.t("chat.groupingByPersona"));
      expect(view.container.querySelectorAll(".super-section")[1].firstElementChild?.textContent).toContain(i18n.global.t("chat.groupingByPersona"));
      expect(triggers[0].querySelector("svg")!.innerHTML).toBe(icon);
      expect(triggers[1].querySelector("svg")!.innerHTML).toBe(icon);
      expect(window.localStorage.getItem("easy-call.chat.conversation-grouping.v1")).toBe("agent");
    } finally {
      view.unmount();
    }
  });

  it("时间筛选按钮的展开状态随打开、关闭和选择同步", async () => {
    const view = await mountSidebar([localItem("fresh", hoursAgo(1)), localItem("older", hoursAgo(30))], "local");
    try {
      const trigger = view.container.querySelector<HTMLButtonElement>(`button[title="${i18n.global.t("chat.recentWithinHours", { count: 24 })}"]`);
      expect(trigger?.getAttribute("aria-expanded")).toBe("false");
      trigger!.click();
      await nextTick();
      expect(trigger?.getAttribute("aria-expanded")).toBe("true");
      trigger!.click();
      await nextTick();
      expect(trigger?.getAttribute("aria-expanded")).toBe("false");
      await pickTimeWindowHours(view, 48);
      expect(trigger?.getAttribute("aria-expanded")).toBe("false");
      expect(trigger?.title).toBe(i18n.global.t("chat.recentWithinHours", { count: 48 }));
      expect(view.recentRowCount()).toBe(2);
    } finally {
      view.unmount();
    }
  });

  it("远程最近也提供分类入口，切换不会影响时间窗口筛选", async () => {
    const view = await mountSidebar([remoteItem("im-fresh", hoursAgo(1)), remoteItem("im-30h", hoursAgo(30))], "contact");
    try {
      expect(view.container.querySelectorAll('button[aria-label="切换分类"]')).toHaveLength(1);
      await pickGrouping(view, 0, i18n.global.t("chat.groupingByPersona"));
      expect(view.recentRowCount()).toBe(1);
      await pickTimeWindowHours(view, 48);
      expect(view.recentRowCount()).toBe(2);
      expect(window.localStorage.getItem("easy-call.chat.conversation-grouping.v1")).toBe("agent");
    } finally {
      view.unmount();
    }
  });

  it.each(["local", "contact"] as const)("%s 初始显示时间窗口内全部，更多每次在窗口外追加五条并可一键收起", async (tab) => {
    const createItem = tab === "local" ? localItem : remoteItem;
    const items = [
      ...Array.from({ length: 7 }, (_, index) => createItem(`fresh-${index}`, hoursAgo((index + 1) / 10))),
      ...Array.from({ length: 12 }, (_, index) => createItem(`stale-${index}`, hoursAgo(30 + index))),
    ];
    const view = await mountSidebar(items, tab);
    const expandFive = i18n.global.t("chat.expandRecentConversations", { count: 5 });
    const collapse = i18n.global.t("chat.collapseSection");
    try {
      expect(view.recentRowCount()).toBe(7);
      expect(recentButton(view, collapse)).toBeUndefined();
      const expandButton = recentButton(view, expandFive);
      expect(expandButton).toBeTruthy();
      expect(expandButton?.querySelector("svg")).toBeTruthy();
      expect(expandButton?.classList.contains("text-xs")).toBe(true);
      expect(expandButton?.classList.contains("recent-expand-more")).toBe(true);
      expect(expandButton?.parentElement?.className).not.toContain("border-t");
      expect(view.recentArea()?.querySelector(".recent-super-toggle")).toBeTruthy();
      await clickRecentButton(view, expandFive);
      expect(view.recentRowCount()).toBe(12);
      await clickRecentButton(view, expandFive);
      expect(view.recentRowCount()).toBe(17);
      await clickRecentButton(view, expandFive);
      expect(view.recentRowCount()).toBe(19);
      expect(recentButton(view, expandFive)).toBeUndefined();
      await clickRecentButton(view, collapse);
      expect(view.recentRowCount()).toBe(7);
      expect(recentButton(view, collapse)).toBeUndefined();
      await clickRecentButton(view, expandFive);
      expect(view.recentRowCount()).toBe(12);
    } finally {
      view.unmount();
    }
  });

  it.each(["local", "contact"] as const)("%s 窗口内不足五条时仍能连续展开更早会话，收起恢复窗口内列表", async (tab) => {
    const createItem = tab === "local" ? localItem : remoteItem;
    const items = [
      createItem("fresh-1", hoursAgo(1)),
      createItem("fresh-2", hoursAgo(2)),
      ...Array.from({ length: 12 }, (_, index) => createItem(`old-${index}`, hoursAgo(48 + index))),
    ];
    const view = await mountSidebar(items, tab);
    const expandFive = i18n.global.t("chat.expandRecentConversations", { count: 5 });
    try {
      expect(view.recentRowCount()).toBe(2);
      expect(recentButton(view, expandFive)).toBeTruthy();
      await clickRecentButton(view, expandFive);
      expect(view.recentRowCount()).toBe(7);
      await clickRecentButton(view, expandFive);
      expect(view.recentRowCount()).toBe(12);
      await clickRecentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 2 }));
      expect(view.recentRowCount()).toBe(14);
      expect(recentButton(view, expandFive)).toBeUndefined();
      await clickRecentButton(view, i18n.global.t("chat.collapseSection"));
      expect(view.recentRowCount()).toBe(2);
      expect(recentButton(view, expandFive)).toBeTruthy();
    } finally {
      view.unmount();
    }
  });

  it("展开数量按本地和远程分开保存，切换分类不会重置", async () => {
    const times = [
      ...Array.from({ length: 5 }, (_, index) => (index + 1) / 10),
      ...Array.from({ length: 7 }, (_, index) => 30 + index),
    ];
    const items = times.flatMap((hour, index) => [
      localItem(`local-${index}`, hoursAgo(hour)),
      remoteItem(`remote-${index}`, hoursAgo(hour)),
    ]);
    const view = await mountSidebar(items, "local");
    const expandFive = i18n.global.t("chat.expandRecentConversations", { count: 5 });
    try {
      await clickRecentButton(view, expandFive);
      await pickGrouping(view, 0, i18n.global.t("chat.groupingByPersona"));
      expect(view.recentRowCount()).toBe(10);
      view.props.activeTab = "contact";
      await vi.waitFor(() => expect(view.recentRowCount()).toBe(5));
      await clickRecentButton(view, expandFive);
      expect(view.recentRowCount()).toBe(10);
      view.props.activeTab = "local";
      await nextTick();
      await vi.waitFor(() => {
        expect(view.container.querySelector('[class*="-leave-active"]')).toBeNull();
        expect(view.recentRowCount()).toBe(10);
      });
      await clickRecentButton(view, i18n.global.t("chat.collapseSection"));
      expect(view.recentRowCount()).toBe(5);
      view.props.activeTab = "contact";
      await vi.waitFor(() => expect(view.recentRowCount()).toBe(10));
    } finally {
      view.unmount();
    }
  });

  it("窗口内全部展示且保留当前、未读、待答和运行中的旧会话，更多只追加窗口外普通会话", async () => {
    const items = [
      ...Array.from({ length: 12 }, (_, index) => localItem(`normal-${index}`, hoursAgo((index + 1) / 10))),
      ...Array.from({ length: 6 }, (_, index) => localItem(`stale-${index}`, hoursAgo(30 + index))),
      localItem("active-old", hoursAgo(72)),
      { ...localItem("unread-old", hoursAgo(73)), unreadCount: 2 },
      { ...localItem("review-old", hoursAgo(74)), questionCount: 1 },
      { ...localItem("busy-old", hoursAgo(75)), runtimeState: "assistant_streaming" as const },
    ].map((item) => ({ ...item, title: `会话 ${item.conversationId}` }));
    const view = await mountSidebar(items, "local", "active-old");
    try {
      expect(view.recentRowCount()).toBe(16);
      for (const id of ["active-old", "unread-old", "review-old", "busy-old"]) {
        expect(view.recentArea()?.textContent).toContain(id);
      }
      await clickRecentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 5 }));
      expect(view.recentRowCount()).toBe(21);
      await clickRecentButton(view, i18n.global.t("chat.collapseSection"));
      expect(view.recentRowCount()).toBe(16);
    } finally {
      view.unmount();
    }
  });

  it("候选缩小时不保留无效的收起按钮", async () => {
    const items = [
      ...Array.from({ length: 10 }, (_, index) => localItem(`local-${index}`, hoursAgo((index + 1) / 10))),
      ...Array.from({ length: 5 }, (_, index) => localItem(`stale-${index}`, hoursAgo(30 + index))),
    ];
    const view = await mountSidebar(items, "local");
    try {
      await clickRecentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 5 }));
      view.props.items = items.slice(0, 3);
      await nextTick();
      await nextTick();
      expect(view.recentRowCount()).toBe(3);
      expect(recentButton(view, i18n.global.t("chat.collapseSection"))).toBeUndefined();
      expect(recentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 5 }))).toBeUndefined();
    } finally {
      view.unmount();
    }
  });

  it("contact tab 顶部渲染同一个超级区块，渠道分组仍在下方", async () => {
    const items = [remoteItem("im-new", hoursAgo(1)), remoteItem("im-old", hoursAgo(72))];
    const view = await mountSidebar(items, "contact");
    expect(recentHeaderCount(view.container)).toBe(1);
    expect(view.text()).toContain(i18n.global.t("chat.recentConversations"));
    expect(view.text()).toContain("微信群");
    view.unmount();
  });

  it("contact 最近初始只放窗口内会话，展开时补充更早的远程会话而不混入本地", async () => {
    const items = [
      remoteItem("im-fresh", hoursAgo(1)),
      ...Array.from({ length: 8 }, (_, index) => remoteItem(`im-stale-${index}`, hoursAgo(72 + index))),
      localItem("local-fresh", hoursAgo(0.5)),
    ];
    const view = await mountSidebar(items, "contact");
    expect(view.recentRowCount()).toBe(1);
    await clickRecentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 5 }));
    expect(view.recentRowCount()).toBe(6);
    await clickRecentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 3 }));
    expect(view.recentRowCount()).toBe(9);
    expect(recentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 1 }))).toBeUndefined();
    view.unmount();
  });

  it("窗口内 0 条时区块照常渲染标题，列表位置给一行空态", async () => {
    const items = [remoteItem("im-ancient", hoursAgo(100))];
    const view = await mountSidebar(items, "contact");
    const area = view.recentArea();
    expect(area).not.toBeNull();
    expect(recentHeaderCount(view.container)).toBe(1);
    expect(area?.textContent || "").toContain(i18n.global.t("chat.recentEmptyWithinWindow"));
    expect(view.recentRowCount()).toBe(0);
    await clickRecentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 1 }));
    expect(view.recentRowCount()).toBe(1);
    expect(view.recentArea()?.textContent).not.toContain(i18n.global.t("chat.recentEmptyWithinWindow"));
    await clickRecentButton(view, i18n.global.t("chat.collapseSection"));
    expect(view.recentRowCount()).toBe(0);
    expect(view.recentArea()?.textContent).toContain(i18n.global.t("chat.recentEmptyWithinWindow"));
    view.unmount();
  });

  it("local tab 同样：窗口内 0 条显示空态，且远程会话不进候选", async () => {
    const items = [localItem("local-ancient", hoursAgo(100)), remoteItem("im-fresh", hoursAgo(0.5))];
    const view = await mountSidebar(items, "local");
    const area = view.recentArea();
    expect(area?.textContent || "").toContain(i18n.global.t("chat.recentEmptyWithinWindow"));
    expect(view.recentRowCount()).toBe(0);
    view.unmount();
  });

  it("contact tab 切换时间窗口会真的改变条数", async () => {
    const items = [
      remoteItem("im-2h", hoursAgo(2)),
      remoteItem("im-20h", hoursAgo(20)),
      remoteItem("im-30h", hoursAgo(30)),
      remoteItem("im-40h", hoursAgo(40)),
      remoteItem("im-50h", hoursAgo(50)),
      remoteItem("im-60h", hoursAgo(60)),
      remoteItem("im-70h", hoursAgo(70)),
      remoteItem("im-100h", hoursAgo(100)),
      remoteItem("im-110h", hoursAgo(110)),
    ];
    const view = await mountSidebar(items, "contact");
    // 默认 24 小时：窗口内 2 条全部显示，窗口外的靠「更多」追加
    expect(view.recentRowCount()).toBe(2);
    await clickRecentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 5 }));
    expect(view.recentRowCount()).toBe(7);
    await pickTimeWindowHours(view, 72);
    // 切窗口重置追加量：72 小时内 7 条全部展示
    expect(view.recentRowCount()).toBe(7);
    await pickTimeWindowHours(view, 24);
    expect(view.recentRowCount()).toBe(2);
    expect(recentButton(view, i18n.global.t("chat.collapseSection"))).toBeUndefined();
    expect(recentButton(view, i18n.global.t("chat.expandRecentConversations", { count: 5 }))).toBeTruthy();
    view.unmount();
  });

  it("本地 tab 只收本地会话：远程会话不出现在最近候选里", async () => {
    const items = [localItem("local-fresh", hoursAgo(1)), remoteItem("im-fresh", hoursAgo(0.5))];
    const view = await mountSidebar(items, "local");
    expect(view.recentRowCount()).toBe(1);
    view.unmount();
  });
});
