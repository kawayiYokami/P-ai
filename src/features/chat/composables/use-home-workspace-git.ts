// 首页环境卡的 Git 仓库解析与状态归属
// 职责：
// - 按「会话 + 工作区」请求键解析当前会话的仓库根，丢弃过期响应
// - 等 Git 面板卸载释放占用后再补做解析，避免沿用上一会话 / 面板上次的仓库
// - 只在共享状态确实属于当前会话当前仓库时放行分支、更改数、最近提交
import { computed, ref, watch, type Ref } from "vue";
import { isSameRepoPath, useWorkspaceGitStatus } from "../../file-reader/composables/use-workspace-git-status";
import type { GitPanelLogEntry, GitPanelStatusEntry } from "../../../services/tauri-api";

export interface HomeWorkspaceGitSource {
  repoRoot: Ref<string>;
  currentBranch: Ref<string>;
  statusEntries: Ref<GitPanelStatusEntry[]>;
  stagedTotal: Ref<number>;
  unstagedTotal: Ref<number>;
  statusLoaded: Ref<boolean>;
  statusRepoRoot: Ref<string>;
  statusSessionKey: Ref<string>;
  panelCount: Ref<number>;
  recentCommits: Ref<GitPanelLogEntry[]>;
  setRepoRoot(root: string): void;
  loadStatus(force?: boolean): unknown;
  loadRecentCommits(): unknown;
  discoverRepoRoot(workspacePath: string): Promise<{ defaultRepoRoot: string; repoPaths: string[] }>;
  readRememberedRepoRoot(sessionKey: string, repoPaths: string[]): string;
  acquire(): void;
  release(): void;
  isPanelActive(): boolean;
  setSessionKey(key: string): void;
}

export interface HomeWorkspaceGitOptions {
  conversationId: () => string | undefined;
  workspacePath: () => string | undefined;
  sessionKey: () => string | undefined;
  panelMode: () => string | undefined;
  /** 测试注入用；生产默认走模块级共享状态源 */
  source?: HomeWorkspaceGitSource;
}

export interface HomeGitRequestScope {
  conversationId: string;
  workspacePath: string;
}

/** 请求键：会话与工作区都要参与，同一工作区下切会话也必须判为不同的解析请求 */
export function buildHomeGitRequestKey(conversationId: string, workspacePath: string): string {
  return JSON.stringify([
    String(conversationId || "").trim(),
    String(workspacePath || "").trim(),
  ]);
}

export interface HomeGitStatusOwnership {
  resolvedRequestKey: string;
  currentRequestKey: string;
  resolvedRepoRoot: string;
  sharedRepoRoot: string;
  statusRepoRoot: string;
  statusSessionKey: string;
  currentSessionKey: string;
  statusLoaded: boolean;
}

/** 共享状态是否属于「当前会话当前请求键已解析出的仓库」 */
export function isHomeGitStatusOwned(input: HomeGitStatusOwnership): boolean {
  const resolvedKey = String(input.resolvedRequestKey || "");
  if (!resolvedKey || resolvedKey !== String(input.currentRequestKey || "")) return false;
  const expectedSessionKey = String(input.currentSessionKey || "").trim();
  if (!expectedSessionKey || String(input.statusSessionKey || "").trim() !== expectedSessionKey) return false;
  if (!input.statusLoaded) return false;
  const resolvedRoot = String(input.resolvedRepoRoot || "").trim();
  if (!resolvedRoot) return false;
  return isSameRepoPath(input.sharedRepoRoot, resolvedRoot)
    && isSameRepoPath(input.statusRepoRoot, resolvedRoot);
}

export interface PanelRepoAdoption extends HomeGitStatusOwnership {
  sharedRepoRoot: string;
}

/** 同一请求键下，是否可跟随 Git 面板刚选定并已加载完成的仓库 */
export function canAdoptPanelRepoRoot(input: PanelRepoAdoption): boolean {
  if (String(input.resolvedRequestKey || "") !== String(input.currentRequestKey || "")) return false;
  const expectedSessionKey = String(input.currentSessionKey || "").trim();
  if (!expectedSessionKey || String(input.statusSessionKey || "").trim() !== expectedSessionKey) return false;
  if (!input.statusLoaded) return false;
  const sharedRoot = String(input.sharedRepoRoot || "").trim();
  if (!sharedRoot) return false;
  return isSameRepoPath(sharedRoot, input.statusRepoRoot);
}

export function useHomeWorkspaceGit(options: HomeWorkspaceGitOptions) {
  const source = options.source ?? useWorkspaceGitStatus();

  const readConversationId = () => String(options.conversationId() || "").trim();
  const readWorkspacePath = () => String(options.workspacePath() || "").trim();
  const readSessionKey = () => String(options.sessionKey() || "").trim();
  const readPanelMode = () => String(options.panelMode() || "").trim();

  const currentRequestKey = computed(() =>
    buildHomeGitRequestKey(readConversationId(), readWorkspacePath()),
  );

  /** 已解析出的仓库归属：请求键 + 仓库根，只有二者都对应当前会话才可展示 */
  const resolvedRequestKey = ref("");
  const resolvedRepoRoot = ref("");
  const discovering = ref(false);
  let activeRequestKey = "";
  let activeResolveSeq = 0;
  let consuming = false;

  const ownership = computed<HomeGitStatusOwnership>(() => ({
    resolvedRequestKey: resolvedRequestKey.value,
    currentRequestKey: currentRequestKey.value,
    resolvedRepoRoot: resolvedRepoRoot.value,
    sharedRepoRoot: source.repoRoot.value,
    statusRepoRoot: source.statusRepoRoot.value,
    statusSessionKey: source.statusSessionKey.value,
    currentSessionKey: readSessionKey(),
    statusLoaded: source.statusLoaded.value,
  }));

  const owned = computed(() => isHomeGitStatusOwned(ownership.value));

  const repoRoot = computed(() => {
    if (resolvedRequestKey.value !== currentRequestKey.value) return "";
    return resolvedRepoRoot.value;
  });

  const branch = computed(() => (owned.value ? source.currentBranch.value : ""));

  const changeCount = computed(() => {
    if (!owned.value) return 0;
    const visible = source.statusEntries.value.length;
    return visible || source.stagedTotal.value + source.unstagedTotal.value;
  });

  const recentCommits = computed(() => {
    if (!owned.value) return [];
    return source.recentCommits.value.map((entry) => ({
      hash: String(entry?.hash || ""),
      message: String(entry?.message || ""),
    }));
  });

  /** 未解析完成、等待面板释放或状态未归属当前仓库时都按加载中处理，不展示旧值 */
  const loading = computed(() => {
    if (discovering.value) return true;
    if (!readWorkspacePath()) return false;
    if (resolvedRequestKey.value !== currentRequestKey.value) return true;
    if (!resolvedRepoRoot.value) return false;
    return !owned.value;
  });

  function syncConsume(mode: string) {
    const shouldConsume = mode === "home";
    if (shouldConsume === consuming) return;
    consuming = shouldConsume;
    if (consuming) {
      source.acquire();
      // 离开卡片墙期间仓库监听会停掉，切回来时仓库没换的话 syncRepo 不会重载，
      // 所以在这里补一次：覆盖离开期间发生的提交与外部改动
      if (source.repoRoot.value) {
        void source.loadStatus();
        void source.loadRecentCommits();
      }
      return;
    }
    source.release();
  }

  async function resolveRepository(requestKey: string, sessionKey: string, workspace: string) {
    const seq = ++activeResolveSeq;
    activeRequestKey = requestKey;
    discovering.value = true;
    resolvedRequestKey.value = requestKey;
    // 先清空：解析与状态请求期间不能继续展示上一个会话 / 仓库的分支与提交
    resolvedRepoRoot.value = "";
    source.setRepoRoot("");
    try {
      const discovered = await source.discoverRepoRoot(workspace);
      if (seq !== activeResolveSeq || activeRequestKey !== requestKey) return;
      // 解析期间会话 / 工作区可能已经切走，过期结果直接丢弃
      if (buildHomeGitRequestKey(readConversationId(), readWorkspacePath()) !== requestKey) return;
      const rememberedRoot = source.readRememberedRepoRoot(sessionKey, discovered.repoPaths);
      const root = rememberedRoot || discovered.defaultRepoRoot;
      resolvedRepoRoot.value = root;
      source.setRepoRoot(root);
      if (root) {
        void source.loadStatus();
        void source.loadRecentCommits();
      }
    } finally {
      if (seq === activeResolveSeq) discovering.value = false;
    }
  }

  async function syncRepo() {
    const mode = readPanelMode();
    if (mode !== "home") return;
    const conversationId = readConversationId();
    const sessionKey = readSessionKey();
    const workspace = readWorkspacePath();
    const requestKey = buildHomeGitRequestKey(conversationId, workspace);
    // 会话归属先登记：仓库监听与事件都按会话隔离
    source.setSessionKey(sessionKey);
    // 面板还在卸载 / 占用中：等 panelCount 归零后再补做解析，不能在这里提前 return 漏掉同步
    if (source.isPanelActive()) return;

    if (!workspace) {
      activeResolveSeq += 1;
      activeRequestKey = requestKey;
      resolvedRequestKey.value = requestKey;
      resolvedRepoRoot.value = "";
      discovering.value = false;
      source.setRepoRoot("");
      return;
    }

    if (resolvedRequestKey.value === requestKey) {
      const sharedRoot = String(source.repoRoot.value || "").trim();
      // 同请求键下面板可能刚在本次会话里切了仓库：归属一致就直接跟随其选中仓库
      if (canAdoptPanelRepoRoot(ownership.value)) {
        if (sharedRoot && !isSameRepoPath(sharedRoot, resolvedRepoRoot.value)) {
          resolvedRepoRoot.value = sharedRoot;
        }
        return;
      }
      const resolvedRoot = String(resolvedRepoRoot.value || "").trim();
      if (owned.value) return;
      if (resolvedRoot && sharedRoot && isSameRepoPath(sharedRoot, resolvedRoot)) {
        // 仓库根没变但归属丢失（例如会话键被其他会话覆盖）：仅当状态已加载却归属不对时重拉
        if (!discovering.value && source.statusLoaded.value) {
          void source.loadStatus(true);
          void source.loadRecentCommits();
        }
        return;
      }
      if (discovering.value && activeRequestKey === requestKey) return;
    }

    await resolveRepository(requestKey, sessionKey, workspace);
  }

  function syncMode(mode = readPanelMode()) {
    syncConsume(mode);
    if (mode !== "home") return;
    void syncRepo();
  }

  // Git 面板卸载释放占用后补做首页同步（从阅读器 / Git 面板切回首页的关键路径）
  watch(source.panelCount, (count) => {
    if (count > 0 || !consuming || readPanelMode() !== "home") return;
    void syncRepo();
  });

  return {
    repoRoot,
    branch,
    changeCount,
    recentCommits,
    loading,
    syncMode,
    syncRepo,
  };
}
