import { beforeEach, describe, expect, it, vi } from "vitest";
import { createConversationSearchNavigation, resolveConversationSearchTarget, useConversationSearch, type ConversationSearchNavigationTarget } from "./use-conversation-search";
import type { ChatConversationOverviewItem, ChildConversationSummary } from "../../../types/app";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("../../../services/tauri-api", () => ({ invokeTauri: invokeMock }));
beforeEach(() => invokeMock.mockReset());

const parents: ChatConversationOverviewItem[] = [
  { conversationId: "parent", title: "主会话", messageCount: 0, kind: "local_unarchived" },
  { conversationId: "remote", title: "联系人", messageCount: 0, kind: "remote_im_contact", remoteContactId: "contact" },
  { conversationId: "branch", title: "普通分支", messageCount: 0, kind: "acp_session" },
];

function child(id: string, teamName = ""): ChildConversationSummary {
  return { conversationId: id, parentConversationId: "parent", title: id, status: "active", conversationKind: "side_chat", updatedAt: "", teamName };
}

function navigationFixture(children = [child("discussion"), child("member", "队员")]) {
  let currentId = "old-parent";
  const select = vi.fn();
  const panel = vi.fn();
  const switchConversation = vi.fn(async (target: ConversationSearchNavigationTarget) => { currentId = target.conversationId; });
  const navigate = createConversationSearchNavigation({
    switchConversation,
    currentConversationId: () => currentId,
    sideConversations: () => children,
    selectSideConversation: select,
    updatePanelMode: panel,
  });
  return { navigate, select, panel, switchConversation, setCurrentId: (id: string) => { currentId = id; } };
}

function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((done) => { resolve = done; });
  return { promise, resolve };
}

describe("内容搜索刷新状态", () => {
  it("空关键词不搜索，成功后只在条件不匹配时提醒刷新", async () => {
    const state = useConversationSearch();
    expect(state.searchNeedsRefresh.value).toBe(false);
    await state.search();
    expect(invokeMock).not.toHaveBeenCalled();
    state.query.value = "片段";
    expect(state.searchNeedsRefresh.value).toBe(true);
    invokeMock.mockResolvedValue({ hits: [] });
    await state.search();
    expect(state.searched.value).toBe(true);
    expect(state.searchNeedsRefresh.value).toBe(false);
    state.query.value = "  片段  ";
    expect(state.searchNeedsRefresh.value).toBe(false);
    state.query.value = "新片段";
    expect(state.searchNeedsRefresh.value).toBe(true);
    state.query.value = "片段";
    expect(state.searchNeedsRefresh.value).toBe(false);
    expect(invokeMock).toHaveBeenCalledOnce();
  });

  it.each(["sourceMode", "agentId", "workspacePath", "days"] as const)("改变 %s 提醒刷新，恢复后不重复检索", async (key) => {
    const state = useConversationSearch();
    state.query.value = "关键词";
    invokeMock.mockResolvedValue({ hits: [] });
    await state.search();
    const previous = state[key].value;
    switch (key) {
      case "sourceMode": state.sourceMode.value = "contact"; break;
      case "agentId": state.agentId.value = "agent"; break;
      case "workspacePath": state.workspacePath.value = "/projects/demo"; break;
      case "days": state.days.value = "7"; break;
    }
    expect(state.searchNeedsRefresh.value).toBe(true);
    switch (key) {
      case "sourceMode": state.sourceMode.value = previous as typeof state.sourceMode.value; break;
      case "agentId": state.agentId.value = previous; break;
      case "workspacePath": state.workspacePath.value = previous; break;
      case "days": state.days.value = previous; break;
    }
    expect(state.searchNeedsRefresh.value).toBe(false);
    expect(invokeMock).toHaveBeenCalledOnce();
  });

  it("搜索期间编辑输入，返回结果仍对应提交时的条件", async () => {
    const state = useConversationSearch();
    const gate = deferred();
    invokeMock.mockImplementation(async () => { await gate.promise; return { hits: [] }; });
    state.query.value = "原关键词";
    const pending = state.search();
    state.query.value = "新关键词";
    gate.resolve();
    await pending;
    expect(invokeMock.mock.calls[0][1].input.query).toBe("原关键词");
    expect(state.searchNeedsRefresh.value).toBe(true);
    state.query.value = "原关键词";
    expect(state.searchNeedsRefresh.value).toBe(false);
  });

  it("失败保持可重试提示，重试成功才清除高亮", async () => {
    const state = useConversationSearch();
    state.query.value = "关键词";
    invokeMock.mockResolvedValueOnce({ hits: [] }).mockRejectedValueOnce(new Error("检索失败")).mockResolvedValueOnce({ hits: [] });
    await state.search();
    expect(state.searchNeedsRefresh.value).toBe(false);
    await state.search();
    expect(state.searchNeedsRefresh.value).toBe(true);
    expect(state.error.value).toContain("检索失败");
    await state.search();
    expect(state.searchNeedsRefresh.value).toBe(false);
    expect(state.error.value).toBe("");
  });
});

describe("搜索结果导航", () => {
  it("主会话直接打开，有父 id 的普通分支不按侧会话处理", () => {
    expect(resolveConversationSearchTarget({ conversationId: "parent" }, parents)).toEqual({ conversationId: "parent", kind: "local_unarchived", remoteContactId: undefined });
    expect(resolveConversationSearchTarget({ conversationId: "branch", conversationKind: "chat", parentConversationId: "parent" }, parents)).toEqual({ conversationId: "branch", kind: "acp_session", remoteContactId: undefined });
  });

  it.each(["discussion", "member"])("子会话 %s 不在主列表也能解析父会话", (id) => {
    expect(resolveConversationSearchTarget({ conversationId: id, conversationKind: "side_chat", parentConversationId: "parent" }, parents)).toEqual({ conversationId: "parent", kind: "local_unarchived", remoteContactId: undefined, sideConversationId: id });
  });

  it("联系人父会话保留来源与联系人 id", () => {
    expect(resolveConversationSearchTarget({ conversationId: "secretary", conversationKind: "side_chat", parentConversationId: "remote" }, parents)).toEqual({ conversationId: "remote", kind: "remote_im_contact", remoteContactId: "contact", sideConversationId: "secretary" });
  });

  it.each([
    { conversationId: "missing" },
    { conversationId: "discussion", conversationKind: "side_chat" },
    { conversationId: "discussion", conversationKind: "side_chat", parentConversationId: "missing" },
    { conversationId: "", conversationKind: "side_chat", parentConversationId: "parent" },
  ])("不存在的导航目标不切换", (selection) => {
    expect(resolveConversationSearchTarget(selection, parents)).toBeNull();
  });

  it.each([["discussion", "sideChat"], ["member", "teamMember"]])("先切父会话再选 %s 并展开 %s", async (id, panel) => {
    const fixture = navigationFixture();
    const gate = deferred();
    fixture.switchConversation.mockImplementationOnce(async (target) => {
      await gate.promise;
      fixture.setCurrentId(target.conversationId);
    });
    const target = { conversationId: "parent", sideConversationId: id };
    const pending = fixture.navigate(target);
    expect(fixture.select).not.toHaveBeenCalled();
    expect(fixture.panel).not.toHaveBeenCalled();
    gate.resolve();
    expect(await pending).toBe("opened");
    expect(fixture.switchConversation).toHaveBeenCalledExactlyOnceWith(target);
    expect(fixture.select).toHaveBeenCalledExactlyOnceWith(id);
    expect(fixture.panel).toHaveBeenCalledExactlyOnceWith(panel);
    expect(fixture.switchConversation.mock.invocationCallOrder[0]).toBeLessThan(fixture.select.mock.invocationCallOrder[0]);
    expect(fixture.select.mock.invocationCallOrder[0]).toBeLessThan(fixture.panel.mock.invocationCallOrder[0]);
  });

  it("主会话选择不改变侧栏", async () => {
    const fixture = navigationFixture();
    expect(await fixture.navigate({ conversationId: "parent" })).toBe("opened");
    expect(fixture.select).not.toHaveBeenCalled();
    expect(fixture.panel).not.toHaveBeenCalled();
  });

  it("已删除子会话不打开父会话里的其他标签", async () => {
    const fixture = navigationFixture();
    expect(await fixture.navigate({ conversationId: "parent", sideConversationId: "deleted" })).toBe("missing");
    expect(fixture.select).not.toHaveBeenCalled();
    expect(fixture.panel).not.toHaveBeenCalled();
  });

  it("切换后当前父会话已改变时不展开错误侧栏", async () => {
    const fixture = navigationFixture();
    fixture.switchConversation.mockImplementationOnce(async () => { fixture.setCurrentId("another-parent"); });
    expect(await fixture.navigate({ conversationId: "parent", sideConversationId: "member" })).toBe("superseded");
    expect(fixture.select).not.toHaveBeenCalled();
    expect(fixture.panel).not.toHaveBeenCalled();
  });

  it("较新的主会话选择取代等待中的子会话选择", async () => {
    const fixture = navigationFixture();
    const gate = deferred();
    fixture.switchConversation.mockImplementationOnce(async () => { await gate.promise; });
    const pending = fixture.navigate({ conversationId: "parent", sideConversationId: "member" });
    expect(await fixture.navigate({ conversationId: "parent" })).toBe("opened");
    gate.resolve();
    expect(await pending).toBe("superseded");
    expect(fixture.select).not.toHaveBeenCalled();
    expect(fixture.panel).not.toHaveBeenCalled();
  });

  it("同一父会话的两个搜索选择只打开最新子会话", async () => {
    const fixture = navigationFixture();
    const gate = deferred();
    fixture.switchConversation.mockImplementationOnce(async () => { await gate.promise; });
    const first = fixture.navigate({ conversationId: "parent", sideConversationId: "discussion" });
    expect(await fixture.navigate({ conversationId: "parent", sideConversationId: "member" })).toBe("opened");
    gate.resolve();
    expect(await first).toBe("superseded");
    expect(fixture.select).toHaveBeenCalledExactlyOnceWith("member");
  });
});
