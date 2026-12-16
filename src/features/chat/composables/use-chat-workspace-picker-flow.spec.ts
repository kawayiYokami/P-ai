import { ref } from "vue";
import { describe, expect, it, vi } from "vitest";
import type { ShellWorkMode, ShellWorkspaceAccess } from "../../../types/app";
import { useChatWorkspacePickerFlow } from "./use-chat-workspace-picker-flow";

function createFlow(
  access: ShellWorkspaceAccess = "approval",
  mode: ShellWorkMode = "worktree",
  gitRootOk = true,
  remote = false,
) {
  const saveChatWorkspaces = vi.fn(async () => undefined);
  const setStatus = vi.fn();
  const checkChatWorkspaceGitRoot = vi.fn(async () => gitRootOk);
  const flow = useChatWorkspacePickerFlow({
    chatWorkspaceChoices: ref([{
      id: "main-workspace",
      name: "项目",
      path: "E:/project",
      level: "main",
      access,
    }]),
    chatWorkspaceAutonomousMode: ref(false),
    chatWorkspaceWorkMode: ref<ShellWorkMode>(mode),
    chatWorkspaceBranch: ref(""),
    chatWorkspaceWorktreePath: ref(""),
    chatWorkspaceWorktreeExists: ref(false),
    isRemoteConversation: ref(remote),
    openChatWorkspacePickerBase: vi.fn(),
    closeChatWorkspacePickerBase: vi.fn(),
    saveChatWorkspaces,
    setStatus,
    setStatusError: vi.fn(),
    workspaceAlreadyExistsText: "目录已存在",
    worktreeRequiresApprovalText: "工作树模式至少需要审批权限。",
    worktreeUnavailableText: "目录不是 Git 根目录",
    checkChatWorkspaceGitRoot,
  });
  flow.openChatWorkspacePicker();
  return { flow, saveChatWorkspaces, setStatus, checkChatWorkspaceGitRoot };
}

describe("useChatWorkspacePickerFlow", () => {
  it("blocks saving worktree mode when git root check fails", async () => {
    const { flow, saveChatWorkspaces, setStatus } = createFlow("approval", "worktree", false);
    await flow.saveChatWorkspacePicker();
    expect(saveChatWorkspaces).not.toHaveBeenCalled();
    expect(setStatus).toHaveBeenCalledWith("目录不是 Git 根目录");
    expect(flow.chatWorkspaceDraftError.value).toBe("目录不是 Git 根目录");
  });
  it("persists worktree mode when git root check passes", async () => {
    const { flow, saveChatWorkspaces } = createFlow("approval", "worktree", true);
    await flow.saveChatWorkspacePicker();
    expect(saveChatWorkspaces).toHaveBeenCalledWith(expect.any(Array), false, "worktree", expect.any(String), expect.any(String));
  });
  it("persists directory mode regardless of git check", async () => {
    const { flow, saveChatWorkspaces } = createFlow("approval", "directory", false);
    await flow.saveChatWorkspacePicker();
    expect(saveChatWorkspaces).toHaveBeenCalledWith(expect.any(Array), false, "directory", "", "");
  });
  it("binds the picked worktree path when saving", async () => {
    const { flow, saveChatWorkspaces } = createFlow("approval", "worktree", true);
    flow.setChatWorkspaceWorktreePath("E:/repo/.pai/.worktree/20260921-a1b2c3d4");
    flow.setChatWorkspaceBranch("feat/relay");
    await flow.saveChatWorkspacePicker();
    expect(saveChatWorkspaces).toHaveBeenCalledWith(
      expect.any(Array),
      false,
      "worktree",
      "feat/relay",
      "E:/repo/.pai/.worktree/20260921-a1b2c3d4",
    );
  });
  it("远程会话保留 read_only，不收敛成审批", async () => {
    const { flow, saveChatWorkspaces } = createFlow("read_only", "directory", true, true);
    flow.setChatWorkspaceAccess("read_only");
    await flow.saveChatWorkspacePicker();
    const firstCall = saveChatWorkspaces.mock.calls[0] as unknown as [Array<{ access: string }>];
    expect(firstCall?.[0]?.[0]?.access).toBe("read_only");
  });
  it("远程会话不进入工作树模式，也不查 git 根", async () => {
    const { flow, saveChatWorkspaces, checkChatWorkspaceGitRoot } = createFlow("read_only", "worktree", true, true);
    flow.setChatWorkspaceWorkMode("worktree");
    expect(flow.chatWorkspaceDraftWorkMode.value).toBe("directory");
    await flow.saveChatWorkspacePicker();
    expect(checkChatWorkspaceGitRoot).not.toHaveBeenCalled();
    expect(saveChatWorkspaces).toHaveBeenCalledWith(expect.any(Array), false, "directory", "", "");
  });
  it("切换主目录时移除旧主目录，不降级成次要目录", async () => {
    const { flow } = createFlow("approval", "directory", true);
    flow.addSecondaryPath("E:/other");
    flow.setMainPath("E:/next");
    const choices = flow.chatWorkspaceDraftChoices.value;
    expect(choices.filter((item) => item.level === "main").map((item) => item.path)).toEqual(["E:/next"]);
    expect(choices.filter((item) => item.level === "secondary").map((item) => item.path)).toEqual(["E:/other"]);
    expect(choices.some((item) => item.path === "E:/project")).toBe(false);
  });
  it("把已有次要目录设为主目录时同样移除旧主目录", async () => {
    const { flow } = createFlow("approval", "directory", true);
    flow.addSecondaryPath("E:/other");
    const target = flow.chatWorkspaceDraftChoices.value.find((item) => item.path === "E:/other");
    await flow.setChatWorkspaceAsMain(String(target?.id || ""));
    const choices = flow.chatWorkspaceDraftChoices.value;
    expect(choices.filter((item) => item.level === "main").map((item) => item.path)).toEqual(["E:/other"]);
    expect(choices.filter((item) => item.level === "secondary")).toHaveLength(0);
  });
  it("keeps the worktree binding when the branch is checked out in-place", async () => {
    const { flow, saveChatWorkspaces } = createFlow("approval", "worktree", true);
    flow.setChatWorkspaceWorktreePath("E:/repo/.pai/.worktree/20260921-a1b2c3d4");
    // 第三级是选中树的真实 checkout：切分支不动工作树绑定
    flow.setChatWorkspaceBranch("main");
    await flow.saveChatWorkspacePicker();
    expect(saveChatWorkspaces).toHaveBeenCalledWith(
      expect.any(Array),
      false,
      "worktree",
      "main",
      "E:/repo/.pai/.worktree/20260921-a1b2c3d4",
    );
  });
});
