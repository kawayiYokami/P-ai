// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from "vitest";
import { nextTick, ref } from "vue";
import {
  rememberedSideConversationInHistory,
  useChatRightPanelHistory,
  type ChatRightPanelTab,
} from "./use-chat-right-panel-history";

/** 把 composable 接到一个可手动改的「当前标签」上，模拟真实面板的切换。 */
function mountHistory(options?: { unopenable?: string[]; scope?: string }) {
  const current = ref<ChatRightPanelTab>({ kind: "home", id: "" });
  const scope = ref(options?.scope ?? "parent-1");
  const settling = ref(false);
  const unopenable = new Set(options?.unopenable || []);
  const history = useChatRightPanelHistory({
    scope: () => scope.value,
    currentTab: () => current.value,
    isSettling: () => settling.value,
    openTab: (tab) => {
      if (tab.id && unopenable.has(tab.id)) return false;
      current.value = { ...tab };
      return true;
    },
  });
  async function goTo(tab: ChatRightPanelTab) {
    current.value = { ...tab };
    await nextTick();
  }
  async function back() {
    history.goBack();
    await nextTick();
  }
  return { current, scope, settling, history, goTo, back };
}

const HOME: ChatRightPanelTab = { kind: "home", id: "" };
const FILE_A: ChatRightPanelTab = { kind: "file", id: "E:/repo/src/a.ts" };
const FILE_B: ChatRightPanelTab = { kind: "file", id: "E:/repo/src/b.ts" };
const SIDE_A: ChatRightPanelTab = { kind: "sideChat", id: "conv-a" };
const TEAM_A: ChatRightPanelTab = { kind: "teamMember", id: "team-a" };

beforeEach(() => {
  window.localStorage.clear();
});

describe("右面板双页快速返回", () => {
  it("刚打开时还不能返回", async () => {
    const { history } = mountHistory();
    await nextTick();
    expect(history.canGoBack.value).toBe(false);
  });

  it("A 返回到 B 时，B 的返回目标自动变成 A，支持两页快速来回切", async () => {
    const { current, history, goTo, back } = mountHistory();
    await nextTick();
    await goTo(TEAM_A);
    await goTo(FILE_A);
    expect(history.canGoBack.value).toBe(true);

    // 文档页 A 返回到对话页 B
    await back();
    expect(current.value).toEqual(TEAM_A);
    expect(history.canGoBack.value).toBe(true);

    // 对话页 B 再按返回，直接切回文档页 A（不往更早的 HOME 退）
    await back();
    expect(current.value).toEqual(FILE_A);
    expect(history.canGoBack.value).toBe(true);

    // 再次返回仍回 B，可连续两页切换
    await back();
    expect(current.value).toEqual(TEAM_A);
  });

  it("不记录多步路径栈：从 B 跳到 C 后只记住 B，不再保留更早的页", async () => {
    const { current, goTo, back } = mountHistory();
    await nextTick();
    await goTo(TEAM_A);
    await goTo(FILE_A);
    await goTo(FILE_B);

    await back();
    expect(current.value).toEqual(FILE_A);
    await back();
    expect(current.value).toEqual(FILE_B);
  });

  it("重复停在同一标签上不覆盖上一页", async () => {
    const { current, goTo, back } = mountHistory();
    await nextTick();
    await goTo(TEAM_A);
    await goTo(FILE_A);
    await goTo(FILE_A);
    await goTo(FILE_A);

    await back();
    expect(current.value).toEqual(TEAM_A);
  });

  it("返回目标已经打不开时清掉该返回目标，不会卡在错误页", async () => {
    const { current, history, goTo, back } = mountHistory({ unopenable: ["conv-a"] });
    await nextTick();
    await goTo(SIDE_A);
    await goTo(FILE_A);
    expect(history.canGoBack.value).toBe(true);

    await back();
    expect(current.value).toEqual(FILE_A);
    expect(history.canGoBack.value).toBe(false);
  });

  it("还没定位到具体对象的瞬态标签不进返回状态", async () => {
    const { history, goTo } = mountHistory();
    await nextTick();
    await goTo({ kind: "sideChat", id: "" });
    await goTo({ kind: "file", id: "" });
    expect(history.canGoBack.value).toBe(false);
  });

  it("从对话页异步打开文档时，切页途中的旧路径与异步落定都不影响返回对话页", async () => {
    const { current, history, settling, goTo, back } = mountHistory();
    await nextTick();
    await goTo(TEAM_A);

    // 真实切页顺序：readerOpenPending=true -> 面板切 reader 恢复旧路径 A -> openPath 同步把 activePath
    // 设为目标 B 后再 await 读文件，期间 watch 被 settling 拦截；读完后只把 settling 置 false。
    settling.value = true;
    await goTo(FILE_A);
    await goTo(FILE_B);
    settling.value = false;
    await nextTick();

    expect(history.canGoBack.value).toBe(true);
    await back();
    expect(current.value).toEqual(TEAM_A);
    await back();
    expect(current.value).toEqual(FILE_B);
  });

  it("异步返回文件页期间的中间空态不会冲掉待确认目标，也不会覆盖 B 的返回目标", async () => {
    const current = ref<ChatRightPanelTab>({ kind: "home", id: "" });
    const settling = ref(false);
    const replayTimers: Array<() => void> = [];
    const history = useChatRightPanelHistory({
      scope: () => "parent-async-replay",
      currentTab: () => current.value,
      isSettling: () => settling.value,
      openTab: (tab) => {
        if (tab.kind === "file") {
          settling.value = true;
          current.value = { kind: "file", id: "" };
          replayTimers.push(() => {
            current.value = { ...tab };
            settling.value = false;
          });
          return true;
        }
        current.value = { ...tab };
        return true;
      },
    });
    await nextTick();
    current.value = { ...TEAM_A };
    await nextTick();
    current.value = { ...FILE_A };
    await nextTick();

    // FILE_A -> TEAM_A
    history.goBack();
    await nextTick();
    expect(current.value).toEqual(TEAM_A);

    // TEAM_A -> FILE_A（异步回放）
    history.goBack();
    await nextTick();
    replayTimers.shift()?.();
    await nextTick();
    expect(current.value).toEqual(FILE_A);

    // 落定后从 FILE_A 再次返回仍回 TEAM_A
    history.goBack();
    await nextTick();
    expect(current.value).toEqual(TEAM_A);
  });

  it("按父会话分片：切走再切回来各自保持最近两页，互不串页", async () => {
    const { current, scope, history, goTo, back } = mountHistory();
    await nextTick();
    await goTo(SIDE_A);
    await goTo(FILE_A);

    scope.value = "parent-2";
    await nextTick();
    expect(history.canGoBack.value).toBe(false);
    await goTo(FILE_B);

    scope.value = "parent-1";
    await nextTick();
    expect(history.canGoBack.value).toBe(true);
    await back();
    expect(current.value).toEqual(SIDE_A);
  });

  it("能找回最近看过的子会话标签（当前页优先，否则上一页）", async () => {
    const { goTo } = mountHistory({ scope: "parent-recall" });
    await nextTick();
    await goTo(TEAM_A);
    await goTo(FILE_A);

    expect(rememberedSideConversationInHistory("parent-recall")).toBe("team-a");
    expect(rememberedSideConversationInHistory("parent-none")).toBe("");
  });

  it("内置浏览器与主页等无标识页也参与双页来回切换", async () => {
    const { current, goTo, back } = mountHistory();
    await nextTick();
    await goTo({ kind: "browser", id: "" });
    await goTo(FILE_A);

    await back();
    expect(current.value).toEqual({ kind: "browser", id: "" });
    await back();
    expect(current.value).toEqual(FILE_A);

    await goTo(HOME);
    await back();
    expect(current.value).toEqual(FILE_A);
  });
});
