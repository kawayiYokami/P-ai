// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createApp, nextTick, ref } from "vue";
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

const REMOTE_URL = "https://example.com/a.png";

function remoteItem(id: string, lastMessageAt: string, patch: Partial<ChatConversationOverviewItem> = {}): ChatConversationOverviewItem {
  return {
    conversationId: id,
    kind: "remote_im_contact",
    title: id,
    lastMessageAt,
    updatedAt: lastMessageAt,
    channelId: "ch-1",
    channelName: "微信群",
    ...patch,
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
    "onUpdate:activeTab": (value: string) => {
      activeTabRef.value = value as "local" | "contact";
    },
  });
  const activeTabRef = ref(activeTab);
  app.use(i18n);
  app.mount(container);
  await nextTick();
  await nextTick();
  return {
    container,
    text: () => container.textContent || "",
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

/** 「最近会话」在这个标签页里出现的次数：超级区块标题按钮只应出现一次 */
function recentHeaderCount(container: HTMLElement): number {
  return Array.from(container.querySelectorAll("button")).filter(
    (button) => String(button.title || "") === i18n.global.t("chat.recentConversations"),
  ).length;
}

describe("侧栏「最近」超级区块两个 tab 共用", () => {
  beforeEach(() => {
    // 时间窗口偏好会写 localStorage；每个用例回到默认 24 小时
    window.localStorage.clear();
  });

  it("contact tab 顶部渲染同一个超级区块，渠道分组仍在下方", async () => {
    const items = [
      remoteItem("im-new", new Date().toISOString()),
      remoteItem("im-old", new Date(Date.now() - 72 * 3600 * 1000).toISOString()),
    ];
    const view = await mountSidebar(items, "contact");
    // 超级区块标题只渲染一次（就是两个 tab 共用的那一份，不是另拼的分组）
    expect(recentHeaderCount(view.container)).toBe(1);
    // 时间窗口下拉（时钟按钮）与折叠箭头都在
    expect(view.text()).toContain(i18n.global.t("chat.recentConversations"));
    expect(view.container.querySelectorAll("button[title]").length).toBeGreaterThan(0);
    // 渠道分组也照常渲染
    expect(view.text()).toContain("微信群");
    view.unmount();
  });

  it("contact tab 的「加载更多」只按远程候选记账，本地会话不计入", async () => {
    const now = Date.now();
    // 9 条远程（1 新 + 8 旧）+ 1 条本地新会话；初始展示量下限 5
    const items = [
      remoteItem("im-fresh", new Date(now - 60 * 1000).toISOString()),
      ...Array.from({ length: 8 }, (_, index) =>
        remoteItem(`im-stale-${index}`, new Date(now - (72 + index) * 3600 * 1000).toISOString())),
      localItem("local-fresh", new Date(now - 30 * 1000).toISOString()),
    ];
    const view = await mountSidebar(items, "contact");
    // 9 - 5 = 4；若把本地会话也算进来就会变成 5
    expect(view.text()).toContain(`${i18n.global.t("chat.loadMore")}（4）`);
    view.unmount();
  });

  it("local tab 仍然只收本地会话：远程会话不出现在最近候选里", async () => {
    const now = Date.now();
    const items = [
      localItem("local-fresh", new Date(now - 60 * 1000).toISOString()),
      remoteItem("im-fresh", new Date(now - 30 * 1000).toISOString()),
    ];
    const view = await mountSidebar(items, "local");
    expect(recentHeaderCount(view.container)).toBe(1);
    // 远程会话不进本地候选，因此它的标题不该出现在最近区块里
    const recentArea = view.container.querySelector(".super-section");
    expect(recentArea?.textContent || "").not.toContain("im-fresh");
    view.unmount();
  });

  it("contact tab 切换时间窗口会真的改变「最近」的条数与加载更多计数", async () => {
    const now = Date.now();
    const hoursAgo = (hours: number) => new Date(now - hours * 3600 * 1000).toISOString();
    // 7 条远程会话：2 条在 24 小时内，另 5 条在 30~70 小时之间（72 小时窗口内）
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
    const recentArea = () => view.container.querySelector(".super-section")?.textContent || "";

    // 默认 24 小时：初始展示量取窗口内的 2 条（下限 5 更高，所以是 5），隐藏 2 条
    expect(recentArea()).toContain(`${i18n.global.t("chat.loadMore")}（2）`);

    // 打开时间窗口下拉，切到 72 小时
    const clockTrigger = Array.from(view.container.querySelectorAll("button")).find(
      (button) => String(button.title || "") === i18n.global.t("chat.recentWithinHours", { count: 24 }),
    );
    expect(clockTrigger).toBeTruthy();
    clockTrigger!.click();
    await nextTick();
    const option = Array.from(document.body.querySelectorAll("button")).find(
      (button) => String(button.textContent || "").includes(i18n.global.t("chat.recentWithinHours", { count: 72 })),
    );
    expect(option).toBeTruthy();
    option!.click();
    await nextTick();

    // 72 小时窗口下 7 条全部在窗口内，初始展示量 7，没有「加载更多」
    expect(recentArea()).not.toContain(i18n.global.t("chat.loadMore"));
    expect(recentArea()).toContain(i18n.global.t("chat.recentConversations"));
    view.unmount();
  });
});
