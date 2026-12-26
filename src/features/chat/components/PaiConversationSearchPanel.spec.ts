// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, ref, type App } from "vue";
import { i18n } from "../../../i18n";
import type { ChatConversationOverviewItem } from "../../../types/app";
import PaiConversationSearchPanel from "./PaiConversationSearchPanel.vue";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("../../../services/tauri-api", () => ({ invokeTauri: invokeMock }));

const apps: App[] = [];

async function settle() {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
}

function conversation(conversationId: string, updatedAt: string, extra: Partial<ChatConversationOverviewItem> = {}): ChatConversationOverviewItem {
  return { conversationId: `id-${conversationId}`, title: conversationId, updatedAt, messageCount: 0, kind: "local_unarchived", ...extra };
}

function mountPanel(items: ChatConversationOverviewItem[], agentOptions: Array<{ id: string; name: string }> = [], workspaceOptions: Array<{ path: string; label: string }> = []) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const conversations = ref(items);
  const open = ref(true);
  const select = vi.fn();
  const app = createApp({
    render: () => h(PaiConversationSearchPanel, { open: open.value, conversations: conversations.value, agentOptions, workspaceOptions, onSelect: select }),
  });
  app.use(i18n);
  app.mount(host);
  apps.push(app);
  return { conversations, open, select };
}

function titles() {
  return Array.from(document.body.querySelectorAll("button .truncate.text-sm")).map((item) => item.textContent?.trim());
}

function clickButton(text: string) {
  const button = Array.from(document.body.querySelectorAll("button")).find((item) => item.textContent?.trim() === text
    || item.querySelector(".truncate.text-sm")?.textContent?.trim() === text);
  expect(button).toBeTruthy();
  button!.click();
}

async function inputQuery(value: string) {
  const input = document.body.querySelector('input[type="search"]') as HTMLInputElement;
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await settle();
}

async function selectSort(label: string) {
  const trigger = document.body.querySelector<HTMLButtonElement>('button[aria-label="排序方式"]')!;
  trigger.click();
  await settle();
  const option = Array.from(document.body.querySelectorAll<HTMLElement>('[role="menuitemradio"]')).find((item) => item.textContent?.trim() === label);
  expect(option).toBeTruthy();
  option!.click();
  await settle();
  expect(trigger.getAttribute("aria-expanded")).toBe("false");
}

const SORT_CASES = [
  ["按名称", ["Alpha", "Birch", "Cedar", "Delta"]],
  ["按时间", ["Delta", "Cedar", "Birch", "Alpha"]],
  ["按项目", ["Delta", "Birch", "Alpha", "Cedar"]],
  ["按智能体", ["Cedar", "Delta", "Birch", "Alpha"]],
] as const;

const SORT_AGENTS = [
  { id: "agent-z", name: "Amber" },
  { id: "agent-a", name: "Cobalt" },
  { id: "agent-b", name: "Birch" },
];

const SORT_WORKSPACES = [
  { path: "/projects/z", label: "Alpha" },
  { path: "/projects/a", label: "Gamma" },
];

function sortConversations() {
  return [
    conversation("Cedar", "2026-01-03T00:00:00Z", { workspaceRootPath: "/projects/a", agentId: "agent-z" }),
    conversation("Alpha", "2026-01-01T00:00:00Z", { workspaceLabel: "Beta", agentId: "agent-a" }),
    conversation("Birch", "2026-01-02T00:00:00Z", { workspaceRootPath: "/projects/z", agentId: "agent-b" }),
    conversation("Delta", "2026-01-04T00:00:00Z", { workspaceRootPath: "/projects/z", agentId: "agent-b" }),
  ];
}

afterEach(() => {
  for (const app of apps.splice(0)) app.unmount();
  invokeMock.mockReset();
  document.body.innerHTML = "";
});

describe("PaiConversationSearchPanel", () => {
  it("移除可见标题，搜索框与模式切换保持同一行", async () => {
    mountPanel([]);
    await settle();
    const input = document.body.querySelector('input[type="search"]')!;
    const modes = document.body.querySelector('[aria-label="搜索方式"]')!;
    const row = input.closest(".join")!.parentElement!;
    expect(row).toBe(modes.parentElement!.parentElement);
    expect(row.classList.contains("flex")).toBe(true);
    expect(row.classList.contains("flex-wrap")).toBe(false);
    expect(row.textContent).not.toContain("搜索历史");
    expect(row.querySelector('button[aria-label="关闭"]')).toBeTruthy();
    clickButton("搜内容");
    await settle();
    expect(input.closest(".join")!.parentElement).toBe(row);
    expect(row.querySelector('[aria-label="搜索方式"]')).toBeTruthy();
  });

  it.each(["overview", "content"])("%s 结果的项目和智能体紧贴标题，仅时间占据右侧空白", async (mode) => {
    const item = conversation("短标题", "2026-01-03T00:00:00Z", { workspaceLabel: "测试项目", agentId: "agent" });
    invokeMock.mockResolvedValue({ hits: [{ conversationId: item.conversationId, conversationTitle: item.title, createdAt: item.updatedAt, workspaceName: item.workspaceLabel, agentId: item.agentId, snippet: "关键词" }] });
    mountPanel([item], [{ id: "agent", name: "测试智能体" }]);
    await settle();
    if (mode === "content") {
      clickButton("搜内容");
      await settle();
      await inputQuery("关键词");
      clickButton("搜索");
      await settle();
    }
    const title = document.body.querySelector("button .truncate.text-sm")!;
    const fields = Array.from(title.parentElement!.children);
    expect(title.classList.contains("flex-1")).toBe(false);
    expect(title.classList.contains("min-w-0")).toBe(true);
    expect(title.classList.contains("truncate")).toBe(true);
    expect(fields[1].textContent?.trim()).toBe("测试项目");
    expect(fields[2].textContent?.trim()).toBe("测试智能体");
    expect(fields[3].classList.contains("ml-auto")).toBe(true);
    expect(fields[3].classList.contains("shrink-0")).toBe(true);
  });

  it("默认标题模式空关键词展示所有概览项，内容模式未搜索时不展示会话", async () => {
    const items = [
      conversation("最旧置顶", "2026-01-01T00:00:00Z", { isPinned: true }),
      conversation("远程会话", "2026-01-03T00:00:00Z", { kind: "remote_im_contact", lastMessageAt: "2025-01-01T00:00:00Z" }),
      conversation("外部会话", "2026-01-02T00:00:00Z", { kind: "acp_session" }),
      conversation("系统通知", "2026-01-04T00:00:00Z", { isSystemNotificationConversation: true }),
    ];
    mountPanel(items);
    await settle();
    expect(titles()).toEqual(["系统通知", "远程会话", "外部会话", "最旧置顶"]);
    expect(items.map((item) => item.title)).toEqual(["最旧置顶", "远程会话", "外部会话", "系统通知"]);
    expect(invokeMock).not.toHaveBeenCalled();
    expect(document.body.querySelector(".join button")).toBeNull();
    clickButton("搜内容");
    await settle();
    expect(titles()).toEqual([]);
    expect(document.body.textContent).toContain("输入关键词后按回车");
    clickButton("搜标题");
    await settle();
    expect(titles()).toEqual(["系统通知", "远程会话", "外部会话", "最旧置顶"]);
  });

  it("不截断会话列表，概览变化即时更新并支持按 id 选择", async () => {
    const items = Array.from({ length: 60 }, (_, index) => conversation(`会话-${index}`, new Date(index * 60_000).toISOString()));
    const { conversations, select } = mountPanel(items);
    await settle();
    expect(titles()).toHaveLength(60);
    expect(titles()[0]).toBe("会话-59");
    clickButton("会话-59");
    expect(select).toHaveBeenCalledExactlyOnceWith({ conversationId: "id-会话-59", parentConversationId: undefined, conversationKind: undefined });
    conversations.value = [conversation("新会话", "2026-02-01T00:00:00Z")];
    await settle();
    expect(titles()).toEqual(["新会话"]);
  });

  it("标题搜索保留标题和预览匹配，清空或空白关键词恢复全部会话", async () => {
    mountPanel([
      conversation("旧会话", "2026-01-01T00:00:00Z", { previewMessages: [{ messageId: "m", role: "user", createdAt: "2026-01-01T00:00:00Z", textPreview: "特殊预览" }] }),
      conversation("新会话", "2026-01-02T00:00:00Z"),
    ]);
    await settle();
    clickButton("搜标题");
    await settle();
    await inputQuery("新会话");
    expect(titles()).toEqual(["新会话"]);
    await inputQuery("特殊预览");
    expect(titles()).toEqual(["旧会话"]);
    await inputQuery("找不到的关键词");
    expect(titles()).toEqual([]);
    expect(document.body.textContent).toContain("没有匹配的记录");
    await inputQuery("   ");
    expect(titles()).toEqual(["新会话", "旧会话"]);
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it("内容搜索手动触发，条件改变后保留已提交结果并高亮搜索按钮", async () => {
    invokeMock.mockResolvedValue({ hits: [{ conversationId: "命中", conversationTitle: "内容命中", createdAt: "2026-01-03T00:00:00Z", snippet: "上次片段" }] });
    mountPanel([conversation("未归档会话", "2026-01-02T00:00:00Z")]);
    await settle();
    clickButton("搜内容");
    await settle();
    await inputQuery("片段");
    expect(invokeMock).not.toHaveBeenCalled();
    clickButton("搜索");
    await settle();
    expect(invokeMock).toHaveBeenCalledOnce();
    expect(document.body.textContent).toContain("上次片段");
    const button = document.body.querySelector<HTMLButtonElement>(".join button")!;
    expect(button.classList.contains("btn-primary")).toBe(false);
    await inputQuery("新片段");
    expect(titles()).toEqual(["内容命中"]);
    expect(button.classList.contains("btn-primary")).toBe(true);
    await inputQuery("  片段  ");
    expect(button.classList.contains("btn-primary")).toBe(false);
    await inputQuery("");
    expect(titles()).toEqual(["内容命中"]);
    expect(document.body.textContent).toContain("上次片段");
    expect(button.disabled).toBe(true);
    expect(button.classList.contains("btn-primary")).toBe(true);
    expect(invokeMock).toHaveBeenCalledOnce();
  });

  it.each(SORT_CASES)("概览列表支持%s，过滤和模式切换不重置排序", async (label, expected) => {
    const items = sortConversations();
    mountPanel(items, SORT_AGENTS, SORT_WORKSPACES);
    await settle();
    await selectSort(label);
    expect(titles()).toEqual(expected);
    expect(items.map((item) => item.title)).toEqual(["Cedar", "Alpha", "Birch", "Delta"]);
    clickButton("搜标题");
    await settle();
    await inputQuery("a");
    expect(titles()).toEqual(expected.filter((name) => name.toLowerCase().includes("a")));
    await inputQuery("");
    expect(titles()).toEqual(expected);
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it.each(SORT_CASES)("内容命中支持%s，切换排序不重复检索", async (label, expected) => {
    const items = sortConversations();
    const hits = items.map((item) => ({
      conversationId: item.conversationId,
      conversationTitle: item.title,
      conversationUpdatedAt: item.updatedAt,
      createdAt: "2025-01-01T00:00:00Z",
      snippet: "命中片段",
      workspacePath: item.workspaceRootPath,
      workspaceName: item.workspaceLabel,
      agentId: item.agentId,
    }));
    invokeMock.mockResolvedValue({ hits });
    const { select } = mountPanel(items, SORT_AGENTS, SORT_WORKSPACES);
    await settle();
    clickButton("搜内容");
    await settle();
    await inputQuery("片段");
    clickButton("搜索");
    await settle();
    await selectSort(label);
    expect(titles()).toEqual(expected);
    expect(hits.map((hit) => hit.conversationTitle)).toEqual(["Cedar", "Alpha", "Birch", "Delta"]);
    clickButton(expected[0]);
    expect(select).toHaveBeenCalledExactlyOnceWith({ conversationId: `id-${expected[0]}`, parentConversationId: undefined, conversationKind: undefined });
    await inputQuery("");
    expect(titles()).toEqual(expected);
    expect(invokeMock).toHaveBeenCalledOnce();
  });

  it("名称自然排序，缺少项目或智能体仍能切换排序", async () => {
    mountPanel([
      conversation("项目10", "2026-01-02T00:00:00Z"),
      conversation("项目2", "2026-01-01T00:00:00Z"),
    ]);
    await settle();
    await selectSort("按名称");
    expect(titles()).toEqual(["项目2", "项目10"]);
    await selectSort("按项目");
    expect(titles()).toEqual(["项目10", "项目2"]);
    await selectSort("按智能体");
    expect(titles()).toEqual(["项目10", "项目2"]);
  });

  it("内容命中的子会话选择保留父 id 与侧会话类型", async () => {
    invokeMock.mockResolvedValue({ hits: [{ conversationId: "discussion", parentConversationId: "parent", conversationKind: "side_chat", conversationTitle: "讨论命中", createdAt: "2026-01-03T00:00:00Z", snippet: "关键词" }] });
    const { select } = mountPanel([conversation("parent", "2026-01-02T00:00:00Z")]);
    await settle();
    clickButton("搜内容");
    await settle();
    await inputQuery("关键词");
    clickButton("搜索");
    await settle();
    clickButton("讨论命中");
    expect(select).toHaveBeenCalledExactlyOnceWith({ conversationId: "discussion", parentConversationId: "parent", conversationKind: "side_chat" });
  });

  it("重新打开默认回到标题模式，内容模式空命中不列出全部会话", async () => {
    invokeMock.mockResolvedValue({ hits: [] });
    const { open } = mountPanel([conversation("未归档会话", "2026-01-02T00:00:00Z")]);
    await settle();
    clickButton("搜内容");
    await settle();
    const button = document.body.querySelector<HTMLButtonElement>(".join button")!;
    expect(button.disabled).toBe(true);
    expect(button.classList.contains("btn-primary")).toBe(false);
    await inputQuery("没有命中");
    expect(titles()).toEqual([]);
    expect(button.classList.contains("btn-primary")).toBe(true);
    clickButton("搜索");
    await settle();
    expect(titles()).toEqual([]);
    expect(document.body.textContent).toContain("没有匹配的记录");
    expect(button.classList.contains("btn-primary")).toBe(false);
    await inputQuery("");
    expect(titles()).toEqual([]);
    open.value = false;
    await settle();
    open.value = true;
    await settle();
    expect(document.body.querySelector(".join button")).toBeNull();
    expect(titles()).toEqual(["未归档会话"]);
  });

  it("没有未归档会话时显示空态而不是输入提示", async () => {
    mountPanel([]);
    await settle();
    expect(titles()).toEqual([]);
    expect(document.body.textContent).toContain("没有匹配的记录");
    expect(document.body.textContent).not.toContain("输入关键词后按回车");
    expect(invokeMock).not.toHaveBeenCalled();
  });
});
