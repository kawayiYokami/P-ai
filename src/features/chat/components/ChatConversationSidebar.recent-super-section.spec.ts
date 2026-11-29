// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick } from "vue";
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

async function mountSidebar(items: ChatConversationOverviewItem[], activeTab: "local" | "contact") {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const app = createApp(ChatConversationSidebar, {
    items,
    activeConversationId: "",
    userAlias: "红豆",
    userAvatarUrl: "",
    personaNameMap: {},
    personaAvatarUrlMap: {},
    activeTab,
    chatModelOptions: [],
    apiProviders: [],
    currentWorkspaceRootPath: "",
  });
  app.use(i18n);
  app.mount(container);
  await nextTick();
  await nextTick();
  return {
    container,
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
    (button) => String(button.title || "") === i18n.global.t("chat.recentWithinHours", { count: 24 }),
  );
  expect(clockTrigger).toBeTruthy();
  clockTrigger!.click();
  await nextTick();
  const option = Array.from(document.body.querySelectorAll("button")).find(
    (button) => String(button.textContent || "").includes(i18n.global.t("chat.recentWithinHours", { count: hours })),
  );
  expect(option).toBeTruthy();
  option!.click();
  await nextTick();
  await nextTick();
}

describe("侧栏「最近」超级区块两个 tab 共用", () => {
  beforeEach(() => {
    // 时间窗口偏好会写 localStorage；每个用例回到默认 24 小时
    window.localStorage.clear();
  });

  it("contact tab 顶部渲染同一个超级区块，渠道分组仍在下方", async () => {
    const items = [remoteItem("im-new", hoursAgo(1)), remoteItem("im-old", hoursAgo(72))];
    const view = await mountSidebar(items, "contact");
    expect(recentHeaderCount(view.container)).toBe(1);
    expect(view.text()).toContain(i18n.global.t("chat.recentConversations"));
    expect(view.text()).toContain("微信群");
    view.unmount();
  });

  it("contact tab 的「最近」只放窗口内的远程会话，窗口外一条都不放、也没有加载更多", async () => {
    const items = [
      remoteItem("im-fresh", hoursAgo(1)),
      ...Array.from({ length: 8 }, (_, index) => remoteItem(`im-stale-${index}`, hoursAgo(72 + index))),
      localItem("local-fresh", hoursAgo(0.5)),
    ];
    const view = await mountSidebar(items, "contact");
    // 24 小时窗口内只有 1 条远程会话；本地那条不属于远程候选
    expect(view.recentRowCount()).toBe(1);
    expect(view.recentArea()?.textContent || "").not.toContain(i18n.global.t("chat.loadMore"));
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
    expect(area?.textContent || "").not.toContain(i18n.global.t("chat.loadMore"));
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
    ];
    const view = await mountSidebar(items, "contact");
    // 默认 24 小时：只有 2 条在窗口内，够不到固定初始页（5），全部显示
    expect(view.recentRowCount()).toBe(2);
    expect(view.recentArea()?.textContent || "").not.toContain(i18n.global.t("chat.loadMore"));

    await pickTimeWindowHours(view, 72);
    // 72 小时窗口：7 条全部进候选并全部显示（初始量 = 窗口内条数，无固定页上限）
    expect(view.recentRowCount()).toBe(7);
    expect(view.recentArea()?.textContent || "").not.toContain(i18n.global.t("chat.loadMore"));
    view.unmount();
  });

  it("本地 tab 只收本地会话：远程会话不出现在最近候选里", async () => {
    const items = [localItem("local-fresh", hoursAgo(1)), remoteItem("im-fresh", hoursAgo(0.5))];
    const view = await mountSidebar(items, "local");
    expect(view.recentRowCount()).toBe(1);
    view.unmount();
  });
});
