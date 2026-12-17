import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { statusMock, logMock, watchStartMock, watchStopMock, notificationListeners } = vi.hoisted(() => ({
  statusMock: vi.fn(),
  logMock: vi.fn(),
  watchStartMock: vi.fn(async (_workspacePath: string, _sessionKey: string, _subscriptionToken: string) => ({})),
  watchStopMock: vi.fn(async (_workspacePath: string, _sessionKey: string, _subscriptionToken: string) => ({})),
  notificationListeners: new Map<string, Set<(payload: unknown) => void>>(),
}));

vi.mock("../../../services/tauri-api", () => ({
  appendTransportProbeLog: () => {},
  gitPanelStatus: statusMock,
  gitPanelLog: logMock,
  gitPanelDiscover: async () => ({ gitAvailable: true, checked: true, repos: [], defaultRepoRoot: "" }),
  gitPanelWatchStart: watchStartMock,
  gitPanelWatchStop: watchStopMock,
  onTransportNotification: (event: string, handler: (payload: unknown) => void) => {
    let listeners = notificationListeners.get(event);
    if (!listeners) {
      listeners = new Set();
      notificationListeners.set(event, listeners);
    }
    listeners.add(handler);
    return () => {
      listeners?.delete(handler);
    };
  },
}));

function emitNotification(event: string, payload: unknown) {
  for (const handler of notificationListeners.get(event) ?? []) handler(payload);
}

import {
  isSameRepoPath,
  readRememberedRepoRoot,
  rememberRepoRoot,
  useWorkspaceGitStatus,
} from "./use-workspace-git-status";

const flushAsync = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("重新进入时对齐仓库状态", () => {
  beforeEach(() => {
    statusMock.mockReset();
    logMock.mockReset();
    statusMock.mockResolvedValue({
      entries: [],
      truncated: false,
      stagedTotal: 0,
      unstagedTotal: 0,
      branch: "main",
      repoRoot: "",
    });
    logMock.mockResolvedValue({ entries: [] });
  });

  it("从没人看回到有人看时强制拉一次状态与最近提交", async () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("E:/repo-reenter");
    statusMock.mockClear();
    logMock.mockClear();
    git.acquire();
    await flushAsync();
    expect(statusMock).toHaveBeenCalledTimes(1);
    expect(logMock).toHaveBeenCalledTimes(1);
    git.release();
  });

  it("已经有人在看时再次 acquire 不重复拉取", async () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("E:/repo-reenter");
    git.acquire();
    await flushAsync();
    statusMock.mockClear();
    git.acquire();
    await flushAsync();
    expect(statusMock).not.toHaveBeenCalled();
    git.release();
    git.release();
  });

  it("卡片墙在场时面板重新接管也要对齐一次", async () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("E:/repo-reenter");
    git.acquire();
    await flushAsync();
    statusMock.mockClear();
    git.acquirePanel();
    await flushAsync();
    expect(statusMock).toHaveBeenCalledTimes(1);
    git.releasePanel();
    git.release();
  });

  it("仓库根为空时不发请求", async () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("");
    statusMock.mockClear();
    git.acquire();
    await flushAsync();
    expect(statusMock).not.toHaveBeenCalled();
    git.release();
  });
});

describe("状态归属标记与过期响应", () => {
  beforeEach(() => {
    statusMock.mockReset();
    logMock.mockReset();
    statusMock.mockResolvedValue({
      entries: [],
      truncated: false,
      stagedTotal: 0,
      unstagedTotal: 0,
      branch: "main",
      repoRoot: "",
    });
    logMock.mockResolvedValue({ entries: [] });
  });

  it("状态回填记录所属仓库与会话，切仓库时一并清空", () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("");
    git.setSessionKey("");
    git.setSessionKey("session-owner");
    git.setRepoRoot("E:/repo-owner");
    git.applyStatus("E:/repo-owner", {
      entries: [],
      truncated: false,
      stagedTotal: 0,
      unstagedTotal: 0,
      branch: "main",
      repoRoot: "E:/repo-owner",
    });
    expect(git.statusRepoRoot.value).toBe("E:/repo-owner");
    expect(git.statusSessionKey.value).toBe("session-owner");
    expect(git.currentBranch.value).toBe("main");

    git.setRepoRoot("E:/repo-next");
    expect(git.statusRepoRoot.value).toBe("");
    expect(git.statusSessionKey.value).toBe("");
    expect(git.currentBranch.value).toBe("");
    expect(git.statusLoaded.value).toBe(false);
  });

  it("仓库为空或已被切走时丢弃旧仓库状态回填", () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("");
    git.setSessionKey("session-discard");
    const staleResult = {
      entries: [],
      truncated: false,
      stagedTotal: 0,
      unstagedTotal: 0,
      branch: "feat-stale",
      repoRoot: "E:/repo-old",
    };
    // 当前没有仓库根：丢弃
    git.applyStatus("E:/repo-old", staleResult);
    expect(git.currentBranch.value).toBe("");

    git.setRepoRoot("E:/repo-current");
    git.applyStatus("E:/repo-old", staleResult);
    expect(git.currentBranch.value).toBe("");
    expect(git.statusLoaded.value).toBe(false);
    expect(git.statusRepoRoot.value).toBe("");
  });

  it("切仓库后先发出的旧仓库状态响应不覆盖新仓库", async () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("");
    git.setSessionKey("session-race");
    let resolveOld!: (value: unknown) => void;
    const oldRequest = new Promise((resolve) => {
      resolveOld = resolve;
    });
    statusMock.mockImplementationOnce(() => oldRequest);
    statusMock.mockResolvedValueOnce({
      entries: [],
      truncated: false,
      stagedTotal: 0,
      unstagedTotal: 0,
      branch: "main",
      repoRoot: "E:/repo-new",
    });

    git.setRepoRoot("E:/repo-old");
    git.acquire();
    await flushAsync();
    git.setRepoRoot("E:/repo-new");
    await flushAsync();

    resolveOld({
      entries: [],
      truncated: false,
      stagedTotal: 0,
      unstagedTotal: 0,
      branch: "feat-old",
      repoRoot: "E:/repo-old",
    });
    await flushAsync();

    expect(git.repoRoot.value).toBe("E:/repo-new");
    expect(git.currentBranch.value).toBe("main");
    expect(git.statusRepoRoot.value).toBe("E:/repo-new");
    git.release();
    git.setRepoRoot("");
  });

  it("带其他会话键的变化事件不会触发当前会话刷新", async () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("");
    git.setSessionKey("");
    git.setRepoRoot("E:/repo-event");
    git.setSessionKey("session-current");
    git.acquire();
    await flushAsync();
    statusMock.mockClear();
    logMock.mockClear();

    emitNotification("gitPanel.watchChanged", {
      workspacePath: "E:/repo-event",
      sessionKey: "session-other",
      headChanged: true,
      refsChanged: true,
    });
    await flushAsync();
    expect(statusMock).not.toHaveBeenCalled();
    expect(logMock).not.toHaveBeenCalled();

    emitNotification("gitPanel.watchChanged", {
      workspacePath: "E:/repo-event",
      sessionKey: "session-current",
      headChanged: true,
      refsChanged: true,
    });
    await flushAsync();
    expect(statusMock).toHaveBeenCalledTimes(1);
    expect(logMock).toHaveBeenCalledTimes(1);

    git.release();
    git.setRepoRoot("");
    git.setSessionKey("");
  });
});

describe("仓库监听订阅令牌", () => {
  beforeEach(() => {
    watchStartMock.mockClear();
    watchStopMock.mockClear();
    statusMock.mockReset();
    logMock.mockReset();
    statusMock.mockResolvedValue({
      entries: [],
      truncated: false,
      stagedTotal: 0,
      unstagedTotal: 0,
      branch: "main",
      repoRoot: "",
    });
    logMock.mockResolvedValue({ entries: [] });
  });

  it("同一窗口同仓库重复 acquire 不重复 start，换会话时旧 stop 带旧令牌", async () => {
    const git = useWorkspaceGitStatus();
    git.setRepoRoot("");
    git.setSessionKey("");
    git.setRepoRoot("E:/repo-token");
    git.setSessionKey("session-a");
    git.acquire();
    await flushAsync();
    expect(watchStartMock).toHaveBeenCalledTimes(1);
    const firstToken = String(watchStartMock.mock.calls[0]?.[2] || "");
    expect(firstToken).not.toBe("");

    // 同一窗口同一仓库同一会话再次 acquire：不重复 start
    git.acquire();
    await flushAsync();
    expect(watchStartMock).toHaveBeenCalledTimes(1);

    // 同窗口换会话：旧订阅按旧令牌 stop，新订阅换新令牌 start
    git.setSessionKey("session-b");
    await flushAsync();
    expect(watchStopMock).toHaveBeenCalledTimes(1);
    expect(watchStopMock.mock.calls[0]?.[0]).toBe("E:/repo-token");
    expect(watchStopMock.mock.calls[0]?.[1]).toBe("session-a");
    expect(watchStopMock.mock.calls[0]?.[2]).toBe(firstToken);
    expect(watchStartMock).toHaveBeenCalledTimes(2);
    expect(watchStartMock.mock.calls[1]?.[1]).toBe("session-b");
    const secondToken = String(watchStartMock.mock.calls[1]?.[2] || "");
    expect(secondToken).not.toBe("");
    expect(secondToken).not.toBe(firstToken);

    git.release();
    git.release();
    git.setSessionKey("");
    git.setRepoRoot("");
  });
});

describe("isSameRepoPath", () => {
  it("斜杠方向与盘符大小写差异视为同一仓库", () => {
    expect(isSameRepoPath("E:\\github\\easy_call_ai", "e:/github/easy_call_ai")).toBe(true);
  });

  it("尾斜杠不影响比较", () => {
    expect(isSameRepoPath("E:/repo/", "E:/repo")).toBe(true);
  });

  it("不同仓库不视为同一个", () => {
    expect(isSameRepoPath("E:/repo-a", "E:/repo-b")).toBe(false);
  });

  it("空路径不与任何路径（含空路径）视为同一个", () => {
    expect(isSameRepoPath("", "")).toBe(false);
    expect(isSameRepoPath("", "E:/repo")).toBe(false);
    expect(isSameRepoPath("E:/repo", "")).toBe(false);
  });
});

// 共享源按 globalThis.localStorage 存取会话级仓库记忆；node 环境没有 localStorage，测试里注入最小实现
function installMemoryStorage(): Map<string, string> {
  const store = new Map<string, string>();
  (globalThis as { localStorage?: Storage }).localStorage = {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, String(value));
    },
    removeItem: (key: string) => {
      store.delete(key);
    },
    clear: () => {
      store.clear();
    },
    key: (index: number) => Array.from(store.keys())[index] ?? null,
    get length() {
      return store.size;
    },
  } as unknown as Storage;
  return store;
}

describe("会话级仓库选择记忆", () => {
  const sessionKey = "easy_call.chat_file_reader_session.conv-1.v1";
  const otherSessionKey = "easy_call.chat_file_reader_session.conv-2.v1";
  let store: Map<string, string>;
  let originalStorage: Storage | undefined;

  beforeEach(() => {
    originalStorage = (globalThis as { localStorage?: Storage }).localStorage;
    store = installMemoryStorage();
  });

  afterEach(() => {
    if (originalStorage) {
      (globalThis as { localStorage?: Storage }).localStorage = originalStorage;
    } else {
      delete (globalThis as { localStorage?: Storage }).localStorage;
    }
  });

  it("记住的仓库仍在探测列表里时，返回列表里的那份路径", () => {
    rememberRepoRoot(sessionKey, "E:\\repos\\sub");
    expect(readRememberedRepoRoot(sessionKey, ["E:/repos/root", "e:/repos/sub"])).toBe("e:/repos/sub");
  });

  it("记住的仓库已不在列表里时回落默认，并清掉记忆", () => {
    rememberRepoRoot(sessionKey, "E:/repos/gone");
    expect(readRememberedRepoRoot(sessionKey, ["E:/repos/root"])).toBe("");
    expect(store.has(`${sessionKey}:git-panel-repo`)).toBe(false);
  });

  it("探测列表为空时保留记忆，不做破坏性清理", () => {
    rememberRepoRoot(sessionKey, "E:/repos/sub");
    expect(readRememberedRepoRoot(sessionKey, [])).toBe("");
    expect(store.get(`${sessionKey}:git-panel-repo`)).toBe("E:/repos/sub");
  });

  it("记忆按会话隔离，不互相影响", () => {
    rememberRepoRoot(sessionKey, "E:/repos/a");
    expect(readRememberedRepoRoot(otherSessionKey, ["E:/repos/a"])).toBe("");
    expect(readRememberedRepoRoot(sessionKey, ["E:/repos/a"])).toBe("E:/repos/a");
  });

  it("sessionKey 为空时不写也不读", () => {
    rememberRepoRoot("", "E:/repos/a");
    expect(store.size).toBe(0);
    expect(readRememberedRepoRoot("", ["E:/repos/a"])).toBe("");
  });
});
