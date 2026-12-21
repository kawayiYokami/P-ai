import { computed, ref } from "vue";
import { invokeTauri } from "../../../services/tauri-api";
import { browserCommandErrorText } from "../utils/browser-preview-tools";

/**
 * 地址栏的导航状态机：前进、后退、刷新三条命令的结果都回同一份 `{ url, title }`。
 *
 * 地址栏本身只读；面板上的「打开会话服务」按钮走 `browser_open_url`，只打开后端登记过的地址。
 *
 * 三条口径：
 * - 地址栏显示的是**后端返回的 url**，不是用户敲进去的原文——重定向之后两者会不一样，
 *   显示原文会让人以为还停在旧地址。
 * - 历史深度后端没给，前端不自己记一份：页面内点击链接跳转不会经过这里，
 *   自记的栈立刻就会和真实历史脱钩，按钮就会「可点却没反应」。所以前进后退只在
 *   请求进行中禁用；一次后退如果地址没变，说明到底了，用一句提示说清楚。
 * - 命令名与字段集中在本文件的 `NAVIGATION_COMMANDS`，后端改名只动这里。
 */

/** 三条导航命令的共同返回。 */
export type BrowserPageInfo = { url: string; title: string };

/** 正在进行的导航动作；空串表示空闲。 */
export type BrowserNavigationAction = "back" | "forward" | "reload" | "open" | "";

const NAVIGATION_COMMANDS = Object.freeze({
  back: "browser_navigate_back",
  forward: "browser_navigate_forward",
  reload: "browser_reload",
  open: "browser_open_url",
} as const);

/**
 * @param getConversationId 当前会话 id 的取值函数，由宿主从它现成的活跃会话状态里传进来。
 * 后端按会话取浏览器实例，导航命令必须带真实会话 id；取不到时不发请求、直接复位。
 */
export function useBrowserNavigation(getConversationId: () => string | null) {
  /** 后端最后一次告诉我们的地址与标题。 */
  const url = ref("");
  const title = ref("");
  const action = ref<BrowserNavigationAction>("");
  const errorText = ref("");
  /** 到底了 / 没有变化这类「命令听懂了但没发生跳转」的说明。 */
  const hintText = ref("");

  const loading = computed(() => action.value !== "");

  function readPageInfo(payload: unknown): BrowserPageInfo {
    const source = (payload || {}) as { url?: unknown; title?: unknown };
    return {
      url: String(source.url ?? "").trim(),
      title: String(source.title ?? "").trim(),
    };
  }

  function resolveConversationId(): string {
    try {
      return String(getConversationId() ?? "").trim();
    } catch {
      return "";
    }
  }

  async function run(nextAction: Exclude<BrowserNavigationAction, "">): Promise<void> {
    if (loading.value) return;
    // 没有会话就没有实例可导航：不发请求，把地址栏复位回空态。
    const conversationId = resolveConversationId();
    if (!conversationId) {
      reset();
      return;
    }
    const previous = url.value;
    action.value = nextAction;
    errorText.value = "";
    hintText.value = "";
    try {
      const reply = await invokeTauri<BrowserPageInfo>(NAVIGATION_COMMANDS[nextAction], { conversationId });
      // 等待期间切了会话：这份结果属于旧会话，不写进新会话的地址栏。
      if (resolveConversationId() !== conversationId) return;
      const info = readPageInfo(reply);
      if (info.url) url.value = info.url;
      title.value = info.title;
      // 后端没有上一页/下一页时会返回结构化错误，走 errorText；这里同址只兜「命令成功但没跳转」。
      if (nextAction !== "reload" && info.url && info.url === previous) {
        hintText.value = nextAction;
      }
    } catch (error) {
      if (resolveConversationId() !== conversationId) return;
      errorText.value = browserCommandErrorText(error);
      console.warn("[内置浏览器] 导航失败", { action: nextAction, error: errorText.value });
    } finally {
      action.value = "";
    }
  }

  async function openUrl(target: string): Promise<void> {
    if (loading.value) return;
    const address = String(target ?? "").trim();
    const conversationId = resolveConversationId();
    if (!conversationId || !address) {
      reset();
      return;
    }
    action.value = "open";
    errorText.value = "";
    hintText.value = "";
    try {
      const reply = await invokeTauri<BrowserPageInfo>(NAVIGATION_COMMANDS.open, { conversationId, url: address });
      if (resolveConversationId() !== conversationId) return;
      const info = readPageInfo(reply);
      if (info.url) url.value = info.url;
      title.value = info.title;
    } catch (error) {
      if (resolveConversationId() !== conversationId) return;
      errorText.value = browserCommandErrorText(error);
      console.warn("[内置浏览器] 打开地址失败", { url: address, error: errorText.value });
    } finally {
      action.value = "";
    }
  }

  async function goBack(): Promise<void> {
    await run("back");
  }

  async function goForward(): Promise<void> {
    await run("forward");
  }

  async function reload(): Promise<void> {
    await run("reload");
  }

  /** 流重启后后端可能已经换了页面，把地址清掉比留一个旧地址更诚实。 */
  function reset(): void {
    url.value = "";
    title.value = "";
    action.value = "";
    errorText.value = "";
    hintText.value = "";
  }

  return {
    url,
    title,
    action,
    loading,
    errorText,
    hintText,
    goBack,
    goForward,
    reload,
    openUrl,
    reset,
  };
}
