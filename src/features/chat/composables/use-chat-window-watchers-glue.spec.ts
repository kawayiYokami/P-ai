import { nextTick, ref } from "vue";
import { describe, expect, it, vi } from "vitest";

const invokeTauriMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: invokeTauriMock,
  isTauriRuntimeAvailable: () => true,
  chatStreamNeedsFrontendBind: () => false,
}));

import { useChatForegroundOrchestrator } from "./use-chat-foreground-orchestrator";
import { useChatWindowWatchersGlue } from "./use-chat-window-watchers-glue";
import { buildRecentConversationSections } from "../utils/conversation-sections";

const SECTION_TITLES = {
  recent: "最近",
  pinned: "系统通知",
  other: "其他",
  defaultWorkspace: "默认会话目录",
  currentProject: "当前项目",
  unknownPersona: "未知人格",
};

function currentDraftItem(workspaceLabel: string, workspaceRootPath: string) {
  return {
    conversationId: "conv-draft",
    kind: "local_unarchived" as const,
    isDraft: true,
    agentId: "",
    title: "",
    messageCount: 0,
    bodyMessageCount: 0,
    bodyTextLength: 0,
    hasAssistantReply: false,
    unreadCount: 0,
    questionCount: 0,
    automationCount: 0,
    updatedAt: "2026-12-28T07:00:00Z",
    lastMessageAt: "2026-12-28T07:00:00Z",
    previewMessages: [],
    chapters: [],
    currentTodo: "",
    currentTodos: [],
    workspaceLabel,
    workspaceRootPath,
  };
}

describe("改项目后侧边栏分组跟随当前会话工作区", () => {
  it("保存工作区后草稿会话项换到新项目分组，不再停在旧项目下", async () => {
    const flow = {
      clearForegroundRuntimeState: vi.fn(),
      unbindActiveConversationStream: vi.fn(async () => {}),
      bindActiveConversationStream: vi.fn(async () => {}),
      resumeForegroundRuntimeRound: vi.fn(),
    };
    const bindings: Record<string, any> = {
      currentChatConversationId: ref("conv-draft"),
      currentChatPreferredApiConfigId: ref(""),
      currentChatTodos: ref([]),
      currentForegroundAgentId: ref(""),
      conversationForegroundSyncing: ref(false),
      allMessages: ref([]),
      foregroundTailLatestReady: ref(true),
      unarchivedConversations: ref([currentDraftItem("proj-a", "E:/proj-a")]),
      trimming: ref(false),
      trimmingConversationId: ref(""),
      compactingConversation: ref(false),
      compactingConversationId: ref(""),
      hasMoreBackendHistory: ref(false),
      FOREGROUND_SNAPSHOT_RECENT_LIMIT: 80,
      perfNow: () => 1,
      cacheConversationMessages: vi.fn(),
      clearConversationBadge: vi.fn(),
      markConversationReadPersisted: vi.fn(),
      clearPendingManualScrollToBottom: vi.fn(),
      beginForegroundPaintTrace: vi.fn(() => ({})),
      applyConversationSnapshot: vi.fn(),
      triggerConversationScrollToBottom: vi.fn(),
      logForegroundPaintTrace: vi.fn(),
      getChatFlow: () => flow,
      chatWorkspaceName: ref("proj-a"),
      chatWorkspaceRootPath: ref("E:/proj-a"),
      chatWorkspaceStateConversationId: ref("conv-draft"),
    };
    bindings.syncCurrentConversationWorkspaceLabel =
      useChatForegroundOrchestrator(bindings).syncCurrentConversationWorkspaceLabel;

    useChatWindowWatchersGlue({
      ...bindings,
      viewMode: ref("chat"),
      config: { uiFont: "sans", codeFont: "mono", uiLanguage: "zh" },
      currentForegroundApiConfigId: ref(""),
      currentForegroundApiConfig: ref(null),
      hasVisionFallback: ref(false),
      remoteImContactConversations: ref([]),
      startupDataReady: ref(true),
      scheduleChatWindowActiveStateSync: vi.fn(),
      handleGoalConversationChanged: vi.fn(),
      clearMatchingConversationChatErrors: vi.fn(),
      refreshChatWorkspaceState: vi.fn(),
      handleWindowFocusForMicPrewarm: vi.fn(),
      applyUiFont: vi.fn(),
      applyCodeFont: vi.fn(),
    });
    await nextTick();

    // 保存工作区后 applyChatWorkspaceState 写回的就是这两个值
    bindings.chatWorkspaceName.value = "proj-b";
    bindings.chatWorkspaceRootPath.value = "E:/proj-b";
    await nextTick();

    const sections = buildRecentConversationSections(bindings.unarchivedConversations.value, {
      includeKinds: ["local_unarchived"],
      titles: SECTION_TITLES,
      currentWorkspaceRootPath: "",
      activeConversationId: "conv-draft",
    });

    expect(sections.map((section) => section.title)).toEqual(["proj-b"]);
  });
});
