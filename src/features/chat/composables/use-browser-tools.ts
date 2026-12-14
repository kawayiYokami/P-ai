import { computed, ref, shallowRef } from "vue";
import { invokeTauri } from "../../../services/tauri-api";
import {
  BROWSER_CONSOLE_LINES,
  browserCommandErrorText,
  formatConsoleText,
  formatEvalText,
  formatNetworkText,
  formatSnapshotText,
  truncateToolText,
  type BrowserConsoleEntry,
  type BrowserConsoleLevelFilter,
  type BrowserNetworkEntry,
  type BrowserSnapshotNode,
} from "../utils/browser-preview-tools";

/**
 * 抽屉里四类「看」的能力：结构快照、控制台、网络、求值。
 *
 * 口径：
 * - 两份结果并存：原始结构（给抽屉按行渲染、按级别与状态码着色）与压好的文本
 *   （拿不到结构时兜底，也方便整段复制）。渲染不读文本，文本不当作唯一数据源。
 * - 命令名与参数形状集中在 `TOOL_COMMANDS`，后端改字段只动这一处。
 * - 「拉过但没内容」与「还没拉过」分开记：否则抽屉一打开一片空白，用户会以为按钮没生效。
 * - 控制台级别只是前端筛已拉到的条目，不改命令参数、不发新请求。
 */

export type BrowserToolTab = "snapshot" | "console" | "network" | "eval";

export const BROWSER_TOOL_TABS: readonly BrowserToolTab[] = Object.freeze([
  "snapshot",
  "console",
  "network",
  "eval",
] as const);

const TOOL_COMMANDS = Object.freeze({
  snapshot: "browser_snapshot",
  console: "browser_console_logs",
  network: "browser_network",
  eval: "browser_eval",
} as const);

/** 控制台级别留空表示不筛：这一层不做级别选择器，排查时要的是上下文而不是过滤。 */
const CONSOLE_LEVEL_ALL = "";
/** 网络过滤留空表示全部请求；按 mime 前缀筛是后端的活，前端不自造语法。 */
const NETWORK_FILTER_ALL = "";

type ToolTexts = Record<BrowserToolTab, string>;

function emptyTexts(): ToolTexts {
  return { snapshot: "", console: "", network: "", eval: "" };
}

/**
 * @param getConversationId 当前会话 id 的取值函数，与其余浏览器 composable 同一写法。
 * 后端按会话取实例，四个工具命令都必须带真实会话 id；取不到时不发请求、返回空结果。
 */
export function useBrowserTools(getConversationId: () => string | null) {
  const tab = ref<BrowserToolTab>("snapshot");
  const texts = ref<ToolTexts>(emptyTexts());
  const loaded = ref<Record<BrowserToolTab, boolean>>({
    snapshot: false,
    console: false,
    network: false,
    eval: false,
  });
  const loading = ref(false);
  const errorText = ref("");
  const evalExpression = ref("");
  /** 最近一次求值的完整结果（可能很长，抽屉里按行渲染并省略超长行）。 */
  const lastEvalValue = shallowRef<unknown>(null);
  /** 原始结构：抽屉按行渲染的数据源，`texts` 只在拿不到结构时兜底。 */
  const snapshotNodes = shallowRef<BrowserSnapshotNode[]>([]);
  const consoleEntries = shallowRef<BrowserConsoleEntry[]>([]);
  const networkEntries = shallowRef<BrowserNetworkEntry[]>([]);
  /** 控制台级别筛选：只作用于已拉到的条目。 */
  const consoleLevel = ref<BrowserConsoleLevelFilter>("all");

  /** 按级别筛过的控制台条目；选中「全部」时原样给。 */
  const visibleConsoleEntries = computed<BrowserConsoleEntry[]>(() => {
    const filter = consoleLevel.value;
    if (filter === "all") return consoleEntries.value;
    return consoleEntries.value.filter(
      (entry) => String(entry?.level ?? "").trim().toLowerCase() === filter,
    );
  });

  function resolveConversationId(): string {
    try {
      return String(getConversationId() ?? "").trim();
    } catch {
      return "";
    }
  }

  /** 结构行只渲染对象条目；同一条过滤也用在文本兜底上，两处口径一致。 */
  function readableNodes(nodes: BrowserSnapshotNode[] | null | undefined): BrowserSnapshotNode[] {
    return Array.isArray(nodes) ? nodes.filter((node) => !!node && typeof node === "object") : [];
  }

  function readableEntries<T extends object>(entries: T[] | null | undefined): T[] {
    return Array.isArray(entries) ? entries.filter((entry) => !!entry && typeof entry === "object") : [];
  }

  async function fetchSnapshot(): Promise<string> {
    const conversationId = resolveConversationId();
    if (!conversationId) return "";
    const nodes = await invokeTauri<BrowserSnapshotNode[] | null>(TOOL_COMMANDS.snapshot, { conversationId });
    // 等待期间切了会话：旧会话的结构不落进新会话，原样返回空。
    if (resolveConversationId() !== conversationId) return "";
    const list = readableNodes(nodes);
    snapshotNodes.value = list;
    return formatSnapshotText(list);
  }

  async function fetchConsole(): Promise<string> {
    const conversationId = resolveConversationId();
    if (!conversationId) return "";
    const entries = await invokeTauri<BrowserConsoleEntry[] | null>(TOOL_COMMANDS.console, {
      level: CONSOLE_LEVEL_ALL,
      lines: BROWSER_CONSOLE_LINES,
      conversationId,
    });
    if (resolveConversationId() !== conversationId) return "";
    const list = readableEntries(entries);
    consoleEntries.value = list;
    return formatConsoleText(list);
  }

  async function fetchNetwork(): Promise<string> {
    const conversationId = resolveConversationId();
    if (!conversationId) return "";
    const entries = await invokeTauri<BrowserNetworkEntry[] | null>(TOOL_COMMANDS.network, {
      filter: NETWORK_FILTER_ALL,
      conversationId,
    });
    if (resolveConversationId() !== conversationId) return "";
    const list = readableEntries(entries);
    networkEntries.value = list;
    return formatNetworkText(list);
  }

  async function fetchEval(): Promise<string> {
    const expression = evalExpression.value.trim();
    if (!expression) return "";
    const conversationId = resolveConversationId();
    if (!conversationId) return "";
    const value = await invokeTauri<unknown>(TOOL_COMMANDS.eval, { expression, conversationId });
    // 等待期间切了会话：旧会话的求值结果不写进新会话状态。
    if (resolveConversationId() !== conversationId) return "";
    lastEvalValue.value = value;
    return formatEvalText(value);
  }

  /** 没有会话、不发请求时把该 tab 的原始数据也一并清掉，免得旧会话的结构留在新会话里。 */
  function clearRawOutput(target: BrowserToolTab): void {
    if (target === "snapshot") snapshotNodes.value = [];
    else if (target === "console") consoleEntries.value = [];
    else if (target === "network") networkEntries.value = [];
    else lastEvalValue.value = null;
  }

  /**
   * 按当前 tab 拉一次。求值 tab 没有表达式时不发请求。
   * 没有会话 id 时同样不发请求：该 tab 文本落空（返回空结果），不标记已加载、不报错。
   * 等待期间切了会话，回来的结果与错误都不写进新会话状态。
   */
  async function refresh(): Promise<void> {
    if (loading.value) return;
    const target = tab.value;
    if (target === "eval" && !evalExpression.value.trim()) {
      texts.value = { ...texts.value, eval: "" };
      errorText.value = "";
      return;
    }
    const conversationId = resolveConversationId();
    if (!conversationId) {
      texts.value = { ...texts.value, [target]: "" };
      clearRawOutput(target);
      errorText.value = "";
      return;
    }
    loading.value = true;
    errorText.value = "";
    try {
      const text = target === "snapshot"
        ? await fetchSnapshot()
        : target === "console"
          ? await fetchConsole()
          : target === "network"
            ? await fetchNetwork()
            : await fetchEval();
      if (resolveConversationId() !== conversationId) return;
      texts.value = { ...texts.value, [target]: truncateToolText(text) };
      loaded.value = { ...loaded.value, [target]: true };
    } catch (error) {
      if (resolveConversationId() !== conversationId) return;
      errorText.value = browserCommandErrorText(error);
      console.warn("[内置浏览器] 工具读取失败", { tab: target, error: errorText.value });
    } finally {
      loading.value = false;
    }
  }

  /** 切 tab：先把该 tab 上一次的结果显示出来，再拉一次新的。 */
  function selectTab(next: BrowserToolTab): void {
    if (tab.value === next) return;
    tab.value = next;
    errorText.value = "";
    void refresh();
  }

  return {
    tab,
    texts,
    loaded,
    loading,
    errorText,
    evalExpression,
    lastEvalValue,
    snapshotNodes,
    consoleEntries,
    networkEntries,
    consoleLevel,
    visibleConsoleEntries,
    refresh,
    selectTab,
  };
}
