import { beforeEach, describe, expect, it, vi } from "vitest";
import { useConversationSearch } from "./use-conversation-search";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("../../../services/tauri-api", () => ({ invokeTauri: invokeMock }));
beforeEach(() => invokeMock.mockReset());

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
