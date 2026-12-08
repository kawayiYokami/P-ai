import { computed, ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeTauriMock = vi.hoisted(() => vi.fn());
const gitPanelBranchMock = vi.hoisted(() => vi.fn());

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: invokeTauriMock,
  gitPanelBranch: gitPanelBranchMock,
}));

vi.mock("vue-i18n", () => ({
  useI18n: () => ({ t: (key: string) => key }),
}));

import { useChatWorkspace } from "./use-chat-workspace";

type Deferred = {
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
  promise: Promise<unknown>;
};

function deferred(): Deferred {
  let resolve!: (value: unknown) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<unknown>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { resolve, reject, promise };
}

function workspaceState(rootPath: string) {
  return {
    rootPath,
    workspaces: [],
    autonomousMode: false,
    shellWorkMode: "directory",
    shellWorkBranch: "",
    workspaceName: rootPath,
  };
}

/** 让已排队的 promise 回调跑完 */
async function flush() {
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
}

function createWorkspace(conversationId: string, remote = false) {
  const activeConversationId = ref(conversationId);
  const workspace = useChatWorkspace({
    activeConversationId: computed(() => activeConversationId.value),
    isRemoteConversation: computed(() => remote),
    setStatus: vi.fn(),
    setStatusError: vi.fn(),
  });
  return { activeConversationId, workspace };
}

function workspaceWithAccess(rootPath: string, access: "approval" | "read_only" | "full_access") {
  return {
    ...workspaceState(rootPath),
    workspaces: [{
      id: "workspace-under-test",
      name: "workspace-under-test",
      path: rootPath,
      level: "main",
      access,
    }],
  };
}

describe("useChatWorkspace 工作区刷新竞态", () => {
  beforeEach(() => {
    invokeTauriMock.mockReset();
    gitPanelBranchMock.mockReset();
  });

  it("读分支只发一次分支查询，不走 status 也不先解析仓库根", async () => {
    const { workspace } = createWorkspace("conv-a");
    gitPanelBranchMock.mockResolvedValueOnce({ branch: "feature/only-branch" });

    await expect(workspace.readChatWorkspaceBranch("E:/repo-a")).resolves.toBe("feature/only-branch");

    expect(gitPanelBranchMock).toHaveBeenCalledWith("E:/repo-a");
    expect(gitPanelBranchMock).toHaveBeenCalledTimes(1);
    expect(invokeTauriMock).not.toHaveBeenCalled();
  });

  it("丢弃过期响应：切会话后晚到的旧会话响应不覆盖新会话工作区", async () => {
    const { activeConversationId, workspace } = createWorkspace("conv-a");
    const pendingA = deferred();
    const pendingB = deferred();
    invokeTauriMock.mockImplementationOnce(() => pendingA.promise as never);
    invokeTauriMock.mockImplementationOnce(() => pendingB.promise as never);

    const first = workspace.refreshChatWorkspaceState();
    activeConversationId.value = "conv-b";
    const second = workspace.refreshChatWorkspaceState();

    // 新会话响应先到
    pendingB.resolve(workspaceState("E:/repo-b"));
    await flush();
    expect(workspace.chatWorkspaceRootPath.value).toBe("E:/repo-b");

    // 旧会话响应晚到，必须被丢弃
    pendingA.resolve(workspaceState("E:/repo-a"));
    await Promise.all([first, second]);
    expect(workspace.chatWorkspaceRootPath.value).toBe("E:/repo-b");
  });

  it("会话切走后，未重发的在途响应也不应用", async () => {
    const { activeConversationId, workspace } = createWorkspace("conv-a");
    const pendingA = deferred();
    invokeTauriMock.mockImplementationOnce(() => pendingA.promise as never);

    const request = workspace.refreshChatWorkspaceState();
    activeConversationId.value = "conv-b";

    pendingA.resolve(workspaceState("E:/repo-a"));
    await request;
    expect(workspace.chatWorkspaceRootPath.value).toBe("");
  });

  it("同一会话内乱序返回时保留最新一次请求的结果", async () => {
    const { workspace } = createWorkspace("conv-a");
    const older = deferred();
    const newer = deferred();
    invokeTauriMock.mockImplementationOnce(() => older.promise as never);
    invokeTauriMock.mockImplementationOnce(() => newer.promise as never);

    const first = workspace.refreshChatWorkspaceState();
    const second = workspace.refreshChatWorkspaceState();

    newer.resolve(workspaceState("E:/repo-new"));
    await flush();
    older.resolve(workspaceState("E:/repo-old"));
    await Promise.all([first, second]);

    expect(workspace.chatWorkspaceRootPath.value).toBe("E:/repo-new");
  });
});

describe("useChatWorkspace 权限档归属", () => {
  beforeEach(() => {
    invokeTauriMock.mockReset();
    gitPanelBranchMock.mockReset();
  });

  it("远程会话保留 read_only，不收敛成审批", async () => {
    const { workspace } = createWorkspace("conv-remote", true);
    invokeTauriMock.mockResolvedValueOnce(workspaceWithAccess("E:/remote-contacts/c1", "read_only"));

    await workspace.refreshChatWorkspaceState();

    expect(workspace.chatWorkspaceChoices.value[0]?.access).toBe("read_only");
    expect(workspace.chatWorkspacePermissionLabel.value).toBe("chat.workspaceStatusPermissionReadOnly");
  });

  it("本地会话历史 read_only 收敛为审批", async () => {
    const { workspace } = createWorkspace("conv-local", false);
    invokeTauriMock.mockResolvedValueOnce(workspaceWithAccess("E:/repo-local", "read_only"));

    await workspace.refreshChatWorkspaceState();

    expect(workspace.chatWorkspaceChoices.value[0]?.access).toBe("approval");
    expect(workspace.chatWorkspacePermissionLabel.value).toBe("chat.workspaceStatusPermissionApproval");
  });

  it("远程会话打开面板不发起 git 探测", async () => {
    const { workspace } = createWorkspace("conv-remote", true);
    invokeTauriMock.mockResolvedValueOnce(workspaceState("E:/remote-contacts/c1"));
    await workspace.refreshChatWorkspaceState();
    invokeTauriMock.mockClear();

    workspace.openChatWorkspacePicker();
    await flush();

    expect(invokeTauriMock).not.toHaveBeenCalledWith("workspace.gitRootCheck", expect.anything());
  });

  it("本地会话打开面板仍发起 git 探测", async () => {
    const { workspace } = createWorkspace("conv-local", false);
    invokeTauriMock.mockResolvedValueOnce(workspaceState("E:/repo-local"));
    await workspace.refreshChatWorkspaceState();
    invokeTauriMock.mockClear();
    invokeTauriMock.mockResolvedValueOnce({ isGitRoot: true, checked: true });

    workspace.openChatWorkspacePicker();
    await flush();

    expect(invokeTauriMock).toHaveBeenCalledWith("workspace.gitRootCheck", { workspacePath: "E:/repo-local" });
  });
});

describe("useChatWorkspace 进入带残留预选的草稿", () => {
  beforeEach(() => {
    invokeTauriMock.mockReset();
    gitPanelBranchMock.mockReset();
  });

  it("本地清零预选并调用 resetDraftTeamMembers 清后端残留", async () => {
    const { workspace, activeConversationId } = createWorkspace("conv-a");
    invokeTauriMock.mockResolvedValueOnce(workspaceState("E:/repo-a"));
    await workspace.refreshChatWorkspaceState();
    await flush();

    activeConversationId.value = "conv-b";
    invokeTauriMock.mockResolvedValueOnce({
      ...workspaceState("E:/repo-b"),
      isDraft: true,
      teamPendingMemberAgents: ["agent-x"],
    });
    await workspace.refreshChatWorkspaceState();
    await flush();

    expect(workspace.chatWorkspaceTeamAgentIds.value).toEqual([]);
    expect(invokeTauriMock).toHaveBeenCalledWith("conversation.resetDraftTeamMembers", {
      conversationId: "conv-b",
    });
  });

  it("同一草稿重复刷新不重复调复位命令", async () => {
    const { workspace, activeConversationId } = createWorkspace("conv-a");
    invokeTauriMock.mockResolvedValueOnce(workspaceState("E:/repo-a"));
    await workspace.refreshChatWorkspaceState();
    await flush();

    activeConversationId.value = "conv-b";
    invokeTauriMock.mockResolvedValueOnce({
      ...workspaceState("E:/repo-b"),
      isDraft: true,
      teamPendingMemberAgents: ["agent-x"],
    });
    await workspace.refreshChatWorkspaceState();
    await flush();
    invokeTauriMock.mockClear();

    invokeTauriMock.mockResolvedValueOnce({
      ...workspaceState("E:/repo-b"),
      isDraft: true,
      teamPendingMemberAgents: ["agent-x"],
    });
    await workspace.refreshChatWorkspaceState();
    await flush();

    expect(invokeTauriMock).not.toHaveBeenCalledWith(
      "conversation.resetDraftTeamMembers",
      expect.anything(),
    );
  });
});
