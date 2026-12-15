import { computed, nextTick, ref } from "vue";
import { describe, expect, it, vi } from "vitest";
import {
  buildHomeGitRequestKey,
  isHomeGitStatusOwned,
  useHomeWorkspaceGit,
  type HomeWorkspaceGitSource,
} from "./use-home-workspace-git";
import type { GitPanelLogEntry, GitPanelStatusEntry } from "../../../services/tauri-api";

const flush = async () => {
  await Promise.resolve();
  await nextTick();
  await Promise.resolve();
  await nextTick();
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

function normalize(path: string) {
  return String(path || "").replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

function createFakeSource(branchByRoot: Record<string, string> = {}) {
  const repoRoot = ref("");
  const currentBranch = ref("");
  const statusEntries = ref<GitPanelStatusEntry[]>([]);
  const stagedTotal = ref(0);
  const unstagedTotal = ref(0);
  const statusLoaded = ref(false);
  const statusRepoRoot = ref("");
  const statusSessionKey = ref("");
  const panelCount = ref(0);
  const recentCommits = ref<GitPanelLogEntry[]>([]);
  let lastSessionKey = "";

  const setRepoRoot = vi.fn((root: string) => {
    const next = String(root || "").trim();
    if (next && repoRoot.value && normalize(next) === normalize(repoRoot.value)) {
      repoRoot.value = next;
      return;
    }
    repoRoot.value = next;
    currentBranch.value = "";
    statusEntries.value = [];
    stagedTotal.value = 0;
    unstagedTotal.value = 0;
    statusLoaded.value = false;
    statusRepoRoot.value = "";
    statusSessionKey.value = "";
    recentCommits.value = [];
  });
  const loadStatus = vi.fn(async () => {
    if (!repoRoot.value) return;
    statusLoaded.value = true;
    statusRepoRoot.value = repoRoot.value;
    statusSessionKey.value = lastSessionKey;
    currentBranch.value = branchByRoot[repoRoot.value] ?? "";
    stagedTotal.value = 2;
    recentCommits.value = [{ hash: "abc1234", message: `msg-${repoRoot.value}` }] as unknown as GitPanelLogEntry[];
  });
  const loadRecentCommits = vi.fn(async () => {});
  const discoverRepoRoot = vi.fn(async () => ({ defaultRepoRoot: "", repoPaths: [] as string[] }));
  const readRememberedRepoRoot = vi.fn((_sessionKey: string, _repoPaths: string[]) => "");
  const acquire = vi.fn();
  const release = vi.fn();
  const setSessionKey = vi.fn((key: string) => {
    lastSessionKey = String(key || "").trim();
  });

  const source = {
    repoRoot,
    currentBranch,
    statusEntries,
    stagedTotal,
    unstagedTotal,
    statusLoaded,
    statusRepoRoot,
    statusSessionKey,
    panelCount,
    recentCommits,
    setRepoRoot,
    loadStatus,
    loadRecentCommits,
    discoverRepoRoot,
    readRememberedRepoRoot,
    acquire,
    release,
    isPanelActive: () => panelCount.value > 0,
    setSessionKey,
  };
  return {
    source: source as unknown as HomeWorkspaceGitSource,
    raw: source,
    setLastSessionKey: (key: string) => {
      lastSessionKey = key;
    },
  };
}

function setupHome(initialConversation = "conv-a", initialMode = "home", branchByRoot: Record<string, string> = {}) {
  const conversationId = ref(initialConversation);
  const workspacePath = ref("E:/github/easy_call_ai");
  const panelMode = ref(initialMode);
  const sessionKey = computed(() =>
    conversationId.value ? `easy_call.chat_file_reader_session.${conversationId.value}.v1` : "",
  );
  const fake = createFakeSource(branchByRoot);
  const home = useHomeWorkspaceGit({
    conversationId: () => conversationId.value,
    workspacePath: () => workspacePath.value,
    sessionKey: () => sessionKey.value,
    panelMode: () => panelMode.value,
    source: fake.source,
  });
  return { home, fake, conversationId, workspacePath, panelMode, sessionKey };
}

describe("首页 Git 请求键与归属判定", () => {
  it("同一工作区下不同会话的请求键不同", () => {
    expect(buildHomeGitRequestKey("conv-1", "E:/repo")).not.toBe(buildHomeGitRequestKey("conv-2", "E:/repo"));
    expect(buildHomeGitRequestKey("conv-1", "E:/repo")).toBe(buildHomeGitRequestKey("conv-1", " E:/repo "));
  });

  it("状态归属必须同时匹配请求键、会话与仓库", () => {
    const base = {
      resolvedRequestKey: "k",
      currentRequestKey: "k",
      resolvedRepoRoot: "E:/repo-a",
      sharedRepoRoot: "e:/repo-a/",
      statusRepoRoot: "E:\\repo-a",
      statusSessionKey: "session-a",
      currentSessionKey: "session-a",
      statusLoaded: true,
    };
    expect(isHomeGitStatusOwned(base)).toBe(true);
    expect(isHomeGitStatusOwned({ ...base, statusSessionKey: "session-b" })).toBe(false);
    expect(isHomeGitStatusOwned({ ...base, sharedRepoRoot: "E:/repo-b" })).toBe(false);
    expect(isHomeGitStatusOwned({ ...base, statusRepoRoot: "E:/repo-b" })).toBe(false);
    expect(isHomeGitStatusOwned({ ...base, resolvedRequestKey: "old" })).toBe(false);
    expect(isHomeGitStatusOwned({ ...base, statusLoaded: false })).toBe(false);
  });
});

describe("首页环境卡仓库同步", () => {
  it("切会话后旧请求的慢响应不会覆盖新会话仓库与分支", async () => {
    const { home, fake, conversationId } = setupHome("conv-a", "home", {
      "E:/repo-a": "feat-a",
      "E:/repo-b": "branch-b",
    });
    const first = deferred<{ defaultRepoRoot: string; repoPaths: string[] }>();
    fake.raw.discoverRepoRoot.mockImplementationOnce(() => first.promise);
    fake.raw.discoverRepoRoot.mockResolvedValueOnce({
      defaultRepoRoot: "E:/repo-b",
      repoPaths: ["E:/repo-b"],
    });

    home.syncMode("home");
    await flush();
    expect(home.loading.value).toBe(true);
    expect(home.branch.value).toBe("");

    conversationId.value = "conv-b";
    home.syncMode("home");
    await flush();
    expect(home.repoRoot.value).toBe("E:/repo-b");
    expect(home.branch.value).toBe("branch-b");
    expect(home.loading.value).toBe(false);

    // 旧会话的解析结果晚到：必须丢弃，不能写回共享状态
    first.resolve({ defaultRepoRoot: "E:/repo-a", repoPaths: ["E:/repo-a"] });
    await flush();
    expect(fake.raw.repoRoot.value).toBe("E:/repo-b");
    expect(home.repoRoot.value).toBe("E:/repo-b");
    expect(home.branch.value).toBe("branch-b");
    const setRootCalls = fake.raw.setRepoRoot.mock.calls.map(([root]) => root);
    expect(setRootCalls).not.toContain("E:/repo-a");
    expect(setRootCalls[setRootCalls.length - 1]).toBe("E:/repo-b");
  });

  it("面板仍占用时先显示加载态，占用释放后再解析仓库", async () => {
    const { home, fake, panelMode, sessionKey } = setupHome("conv-p", "reader", {
      "E:/repo-p": "branch-p",
      "E:/repo-old": "feat-old",
    });
    fake.raw.panelCount.value = 1;
    fake.raw.repoRoot.value = "E:/repo-old";
    fake.raw.statusLoaded.value = true;
    fake.raw.statusRepoRoot.value = "E:/repo-old";
    fake.raw.statusSessionKey.value = sessionKey.value;
    fake.raw.currentBranch.value = "feat-old";
    fake.raw.discoverRepoRoot.mockResolvedValue({
      defaultRepoRoot: "E:/repo-p",
      repoPaths: ["E:/repo-p"],
    });

    home.syncMode("reader");
    panelMode.value = "home";
    home.syncMode("home");
    await flush();
    expect(fake.raw.acquire).toHaveBeenCalledTimes(1);
    expect(fake.raw.discoverRepoRoot).not.toHaveBeenCalled();
    expect(home.branch.value).toBe("");
    expect(home.loading.value).toBe(true);

    fake.raw.panelCount.value = 0;
    await flush();
    expect(fake.raw.discoverRepoRoot).toHaveBeenCalledTimes(1);
    expect(fake.raw.repoRoot.value).toBe("E:/repo-p");
    expect(home.repoRoot.value).toBe("E:/repo-p");
    expect(home.branch.value).toBe("branch-p");
    expect(home.loading.value).toBe(false);
  });

  it("共享状态属于其他会话或仓库时不展示分支并保持加载态", async () => {
    const { home, fake, sessionKey } = setupHome("conv-own", "home", {
      "E:/repo-own": "branch-own",
    });
    fake.raw.discoverRepoRoot.mockResolvedValue({
      defaultRepoRoot: "E:/repo-own",
      repoPaths: ["E:/repo-own"],
    });

    home.syncMode("home");
    await flush();
    expect(home.branch.value).toBe("branch-own");
    expect(home.loading.value).toBe(false);
    expect(home.changeCount.value).toBe(2);

    fake.raw.statusSessionKey.value = "session-other";
    fake.raw.currentBranch.value = "feat-other";
    await nextTick();
    expect(home.branch.value).toBe("");
    expect(home.changeCount.value).toBe(0);
    expect(home.loading.value).toBe(true);

    fake.raw.statusSessionKey.value = sessionKey.value;
    fake.raw.statusRepoRoot.value = "E:/repo-other";
    fake.raw.currentBranch.value = "feat-other";
    await nextTick();
    expect(home.branch.value).toBe("");
    expect(home.loading.value).toBe(true);

    fake.raw.statusRepoRoot.value = "E:/repo-own";
    fake.raw.currentBranch.value = "branch-own";
    await nextTick();
    expect(home.branch.value).toBe("branch-own");
    expect(home.loading.value).toBe(false);
  });

  it("同一会话在面板里切仓库后，切回首页跟随面板选中的仓库且不重复探测", async () => {
    const { home, fake, panelMode } = setupHome("conv-adopt", "home", {
      "E:/repo-default": "main",
      "E:/repo-panel": "branch-panel",
    });
    fake.raw.discoverRepoRoot.mockResolvedValue({
      defaultRepoRoot: "E:/repo-default",
      repoPaths: ["E:/repo-default"],
    });
    home.syncMode("home");
    await flush();
    expect(home.repoRoot.value).toBe("E:/repo-default");
    expect(home.branch.value).toBe("main");

    // 进入阅读器，Git 面板里切到另一个仓库并完成加载
    panelMode.value = "reader";
    home.syncMode("reader");
    fake.raw.panelCount.value = 1;
    fake.raw.setRepoRoot("E:/repo-panel");
    fake.raw.discoverRepoRoot.mockClear();
    await fake.raw.loadStatus();
    expect(fake.raw.currentBranch.value).toBe("branch-panel");

    // 切回首页时面板还在卸载：先不展示旧仓库分支
    panelMode.value = "home";
    home.syncMode("home");
    await flush();
    expect(home.branch.value).toBe("");
    expect(home.loading.value).toBe(true);

    fake.raw.panelCount.value = 0;
    await flush();
    expect(fake.raw.discoverRepoRoot).not.toHaveBeenCalled();
    expect(home.repoRoot.value).toBe("E:/repo-panel");
    expect(home.branch.value).toBe("branch-panel");
    expect(home.loading.value).toBe(false);
  });
});
