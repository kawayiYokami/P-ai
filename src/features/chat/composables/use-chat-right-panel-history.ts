import { computed, ref, watch } from "vue";

/**
 * 右面板的一个标签：种类 + 标识。
 *
 * 文件用路径，追问/队员会话用会话 id；首页、工具审查、看板、内置浏览器这些页没有标识。
 */
export type ChatRightPanelTabKind = "home" | "file" | "monitor" | "sideChat" | "teamMember" | "kanban" | "browser";

export type ChatRightPanelTab = {
  kind: ChatRightPanelTabKind;
  id: string;
};

type StoredBackState = {
  current: ChatRightPanelTab | null;
  previous: ChatRightPanelTab | null;
};

const HISTORY_STORAGE_PREFIX = "easy_call.chat_right_panel_history.v2.";

const TAB_KINDS: ChatRightPanelTabKind[] = ["home", "file", "monitor", "sideChat", "teamMember", "kanban", "browser"];

function normalizeTabKind(value: string): ChatRightPanelTabKind | "" {
  const kind = String(value || "").trim() as ChatRightPanelTabKind;
  return TAB_KINDS.includes(kind) ? kind : "";
}

function normalizeTab(value: unknown): ChatRightPanelTab | null {
  if (!value || typeof value !== "object") return null;
  const raw = value as { kind?: unknown; id?: unknown };
  const kind = normalizeTabKind(String(raw.kind || ""));
  if (!kind) return null;
  const tab: ChatRightPanelTab = { kind, id: String(raw.id || "").trim() };
  return isUnresolvedTab(tab) ? null : tab;
}

function isSameTab(left: ChatRightPanelTab | null | undefined, right: ChatRightPanelTab | null | undefined): boolean {
  if (!left || !right) return false;
  return left.kind === right.kind && left.id === right.id;
}

/** 需要定位到具体对象的标签种类：会话看会话 id，文件看路径。 */
function isConversationKind(kind: ChatRightPanelTabKind): boolean {
  return kind === "sideChat" || kind === "teamMember";
}

/** 还没定位到具体对象的标签不算一次浏览：新建页、子会话列表尚未到达、文件面板还没恢复完。 */
function isUnresolvedTab(tab: ChatRightPanelTab): boolean {
  if (isConversationKind(tab.kind) || tab.kind === "file") return !tab.id;
  return false;
}

function loadStoredState(scope: string): StoredBackState {
  if (!scope || typeof window === "undefined") return { current: null, previous: null };
  try {
    const parsed = JSON.parse(window.localStorage.getItem(`${HISTORY_STORAGE_PREFIX}${scope}`) || "null");
    const current = normalizeTab(parsed?.current);
    const previous = normalizeTab(parsed?.previous);
    return {
      current,
      previous: isSameTab(current, previous) ? null : previous,
    };
  } catch {
    return { current: null, previous: null };
  }
}

function storeState(scope: string, state: StoredBackState) {
  if (!scope || typeof window === "undefined") return;
  window.localStorage.setItem(`${HISTORY_STORAGE_PREFIX}${scope}`, JSON.stringify(state));
}

/**
 * 从某会话的最近状态里找它最近看过的那个子会话标签：
 * 先看当前页，再看上一页；刷新或切回父会话时靠它回到原来的标签。
 */
export function rememberedSideConversationInHistory(scope: string): string {
  const { current, previous } = loadStoredState(String(scope || "").trim());
  if (current && isConversationKind(current.kind) && current.id) return current.id;
  if (previous && isConversationKind(previous.kind) && previous.id) return previous.id;
  return "";
}

/**
 * 右面板的双页快速返回：不记录多步路径栈，只记住「当前页」和「上一页」。
 *
 * 从 B 跳到 A 时，A 的返回目标是 B；从 A 返回到 B 时，B 的返回目标自动变成 A，
 * 让单颗返回按钮能在最近两个页面之间快速来回切换。
 */
export function useChatRightPanelHistory(options: {
  /** 读当前标签；拿不到具体对象（文件面板未就绪等）时 id 留空，这次浏览会被忽略。 */
  currentTab: () => ChatRightPanelTab;
  /** 打开某个标签；返回 false 表示这一页已经打不开（会话被删一类），清掉这个失效的返回目标。 */
  openTab: (tab: ChatRightPanelTab) => boolean;
  /** 状态归属的父会话；为空时只在内存里记，不落盘。 */
  scope?: () => string;
  /**
   * 面板正在切到某一页的过程中（比如阅读器正从旧文件换到新文件）。
   * 这段时间里 currentTab 读到的还是上一页的标识，不能覆盖上一页。
   */
  isSettling?: () => boolean;
}) {
  const scopeOf = options.scope ?? (() => "");
  const isSettling = options.isSettling ?? (() => false);
  const current = ref<ChatRightPanelTab | null>(null);
  const previous = ref<ChatRightPanelTab | null>(null);
  let activeScope = "";
  /** 返回跳转期间标签的变化不能再当成新跳转覆盖上一页。 */
  let replaying: ChatRightPanelTab | null = null;

  function persist() {
    storeState(activeScope, { current: current.value, previous: previous.value });
  }

  watch(
    () => [String(scopeOf() || "").trim(), options.currentTab(), Boolean(isSettling())] as const,
    ([scope, next, settling]) => {
      if (scope !== activeScope) {
        // 换了父会话：换上那个会话自己的最近两页，不把上一个会话的标签带过去
        activeScope = scope;
        const stored = loadStoredState(scope);
        current.value = stored.current;
        previous.value = stored.previous;
        replaying = null;
        // 已有记录时先保留它：此刻 currentTab 可能还停在上一会话或尚未落定
        if (stored.current) return;
        if (settling || isUnresolvedTab(next)) return;
        current.value = next;
        previous.value = null;
        persist();
        return;
      }
      // 正在切页：此刻读到的标识还属于上一页，不能覆盖 previous，也不能清掉待确认的返回目标；
      // 切页结束时 settling 从 true 变回 false，本 watch 会自动再跑一次落定当前页。
      if (settling) return;
      if (replaying && isSameTab(replaying, next)) {
        replaying = null;
        return;
      }
      replaying = null;
      if (isUnresolvedTab(next)) return;
      if (isSameTab(current.value, next)) return;
      previous.value = current.value;
      current.value = next;
      persist();
    },
    { immediate: true },
  );

  const canGoBack = computed(() => previous.value !== null);

  /** 返回上一页，并把刚刚离开的当前页设为新的返回目标，实现两页快速来回切换。 */
  function goBack() {
    const target = previous.value;
    if (!target) return;
    const origin = current.value;
    replaying = target;
    if (!options.openTab(target)) {
      replaying = null;
      previous.value = null;
      persist();
      return;
    }
    previous.value = isSameTab(origin, target) ? null : origin;
    current.value = target;
    persist();
  }

  return { canGoBack, goBack };
}
