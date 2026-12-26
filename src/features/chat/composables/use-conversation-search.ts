import { computed, nextTick, ref } from "vue";
import { invokeTauri } from "../../../services/tauri-api";
import type { ChatConversationOverviewItem, ChildConversationSummary } from "../../../types/app";
import { resolveSideConversationPanel, type SideConversationPanel } from "./side-conversation-panel";

export type ConversationSearchSelection = {
  conversationId: string;
  parentConversationId?: string | null;
  conversationKind?: string;
};

export type ConversationSearchNavigationTarget = {
  conversationId: string;
  kind?: ChatConversationOverviewItem["kind"];
  remoteContactId?: string;
  sideConversationId?: string;
};

export function resolveConversationSearchTarget(
  selection: ConversationSearchSelection,
  conversations: ChatConversationOverviewItem[],
): ConversationSearchNavigationTarget | null {
  const id = selection.conversationId.trim();
  const isSide = selection.conversationKind === "side_chat";
  const targetId = isSide ? String(selection.parentConversationId || "").trim() : id;
  const target = conversations.find((item) => item.conversationId.trim() === targetId);
  if (!id || !target) return null;
  return {
    conversationId: targetId,
    kind: target.kind || "local_unarchived",
    remoteContactId: target.remoteContactId,
    ...(isSide ? { sideConversationId: id } : {}),
  };
}

export function createConversationSearchNavigation(bindings: {
  switchConversation: (target: ConversationSearchNavigationTarget) => Promise<void> | void;
  currentConversationId: () => string;
  sideConversations: () => ChildConversationSummary[];
  selectSideConversation: (id: string) => void;
  updatePanelMode: (panel: SideConversationPanel) => void;
}) {
  let requestId = 0;
  return async (target: ConversationSearchNavigationTarget): Promise<"opened" | "missing" | "superseded"> => {
    const currentRequest = ++requestId;
    await bindings.switchConversation(target);
    if (!target.sideConversationId) return "opened";
    await nextTick();
    if (currentRequest !== requestId || bindings.currentConversationId() !== target.conversationId) return "superseded";
    const child = bindings.sideConversations().find((item) => item.conversationId === target.sideConversationId);
    if (!child) return "missing";
    bindings.selectSideConversation(child.conversationId);
    bindings.updatePanelMode(resolveSideConversationPanel(child.teamName));
    return "opened";
  };
}

/** 来源筛选：本地会话 / 远程联系人，二选一，不提供同时搜两边的入口。 */
export type ConversationSearchSourceMode = "localConversation" | "contact";

export type ConversationSearchHit = ConversationSearchSelection & {
  conversationTitle: string;
  conversationSummaryTitle?: string;
  createdAt: string;
  snippet: string;
  conversationUpdatedAt?: string;
  workspacePath?: string;
  workspaceName?: string;
  agentId?: string;
};

export type ConversationSearchAgentOption = { id: string; name: string };
export type ConversationSearchWorkspaceOption = { path: string; label: string };
/** 命中片段阈值：后端凑够这么多条就不再扫后面的会话，所以实际会略多。 */
const SEARCH_LIMIT = 10;

/**
 * 会话搜索页状态。每次搜索都由后端按当前筛选逐会话扫描，不建任何索引；
 * 结果只缓存在这里，切走再回来不重新请求。
 */
export function useConversationSearch() {
  const query = ref("");
  const sourceMode = ref<ConversationSearchSourceMode>("localConversation");
  const agentId = ref("");
  const workspacePath = ref("");
  /** 时间范围筛选：只在最近 N 天内有更新的会话里检索，"0" 表示不限。 */
  const days = ref("30");
  const hits = ref<ConversationSearchHit[]>([]);
  const loading = ref(false);
  const error = ref("");
  const searched = ref(false);
  const resultSearchKey = ref<string | null>(null);
  const searchInput = computed(() => ({
    query: query.value.trim(),
    limit: SEARCH_LIMIT,
    agentId: agentId.value.trim() || null,
    sourceKinds: [sourceMode.value],
    workspacePath: workspacePath.value.trim() || null,
    days: Number(days.value) || 0,
  }));
  const searchNeedsRefresh = computed(() => resultSearchKey.value === null
    ? Boolean(searchInput.value.query)
    : JSON.stringify(searchInput.value) !== resultSearchKey.value);

  async function search() {
    const input = searchInput.value;
    if (!input.query || loading.value) return;
    const requestSearchKey = JSON.stringify(input);
    loading.value = true;
    // 一开始搜就切到结果态：搜索栏上移、结果区显示转圈，而不是停在居中的初始布局里毫无反馈。
    searched.value = true;
    error.value = "";
    try {
      const result = await invokeTauri<{ hits: ConversationSearchHit[] }>(
        "search_conversation_messages",
        { input },
      );
      hits.value = Array.isArray(result?.hits) ? result.hits : [];
      resultSearchKey.value = requestSearchKey;
    } catch (err) {
      hits.value = [];
      resultSearchKey.value = null;
      error.value = String(err);
    } finally {
      loading.value = false;
    }
  }

  return {
    query,
    sourceMode,
    agentId,
    workspacePath,
    days,
    hits,
    loading,
    error,
    searched,
    searchNeedsRefresh,
    search,
  };
}
