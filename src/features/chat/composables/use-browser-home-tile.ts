import { computed, onMounted, onUnmounted, shallowRef } from "vue";
import { invokeTauri, onTransportNotification } from "../../../services/tauri-api";
import {
  EMPTY_BROWSER_STATE,
  reduceBrowserState,
  type BrowserStateView,
} from "../utils/browser-preview-state";

/**
 * 首页浏览器磁贴只需要三样东西：浏览器在不在跑、当前地址、页面标题。
 *
 * 状态与面板同源：`browser_get_state()` 查一次快照，之后只跟 `browser.state` 事件，
 * 解析复用面板那套 `reduceBrowserState`（按 version 排序，旧快照不会覆盖新状态）。
 * 这里不订阅画面帧、不发订阅请求——磁贴不显示画面，只看地址。
 *
 * 后端按会话取实例：查快照必须带当前会话 id，取不到就不查、磁贴不出现；
 * 事件带了别的会话 id 就丢弃。切会话时状态回空态、版本水位归零，再按新会话重查。
 * 事件还没带 conversationId 时按「一律接受」过渡，与面板同一口径。
 *
 * 磁贴出现的判据是「浏览器已经在跑且有地址」：LLM 打开过网页才会出现，
 * 没打开时首页上不该有一个点不出东西的入口。
 */
export function useBrowserHomeTile(getConversationId: () => string | null) {
  const state = shallowRef<BrowserStateView>(EMPTY_BROWSER_STATE);
  let unlisten: (() => void) | null = null;
  /** 本地状态归属的会话 id；与取值函数现读现比，变了就是切了会话。 */
  let activeConversationId = "";

  function resolveConversationId(): string {
    try {
      return String(getConversationId() ?? "").trim();
    } catch {
      return "";
    }
  }

  /** 事件里可选的会话 id：后端还没下发这个字段时读成空串，按「一律接受」过渡。 */
  function eventConversationId(raw: unknown): string {
    if (!raw || typeof raw !== "object") return "";
    const value = (raw as { conversationId?: unknown }).conversationId;
    return typeof value === "string" ? value.trim() : "";
  }

  function ensureConversationSynced(): string {
    const currentId = resolveConversationId();
    if (currentId === activeConversationId) return currentId;
    activeConversationId = currentId;
    // 版本水位随状态一起归零：上一会话的高版本快照不能带进新会话把新事件全挡掉。
    state.value = EMPTY_BROWSER_STATE;
    return currentId;
  }

  function apply(raw: unknown) {
    const conversationId = ensureConversationSynced();
    const ownerId = eventConversationId(raw);
    if (ownerId && ownerId !== conversationId) return;
    state.value = reduceBrowserState(state.value, raw);
  }

  function fetchSnapshot(conversationId: string): void {
    void invokeTauri<unknown>("browser_get_state", { conversationId })
      .then((raw) => {
        // 等待期间切了会话：这份快照属于旧会话，不喂给新磁贴。
        if (resolveConversationId() !== conversationId) return;
        apply(raw);
      })
      .catch(() => {
        // 查不到就当浏览器没开：磁贴不出现，不在这里报错，也不打断首页渲染
      });
  }

  /**
   * 宿主在会话切换时调用：状态重置后按新会话重查；没有会话就不发请求。
   * 事件入口也会自检切换，这里是显式路径，保证切换当帧磁贴就落空态。
   */
  function syncConversation(): void {
    const conversationId = ensureConversationSynced();
    if (!conversationId) return;
    fetchSnapshot(conversationId);
  }

  onMounted(() => {
    ensureConversationSynced();
    unlisten = onTransportNotification<unknown>("browser.state", apply);
    const conversationId = resolveConversationId();
    if (conversationId) fetchSnapshot(conversationId);
  });

  onUnmounted(() => {
    unlisten?.();
    unlisten = null;
  });

  const url = computed(() => (state.value.status === "running" ? state.value.url : ""));
  const title = computed(() => (state.value.status === "running" ? state.value.title : ""));
  /** 后端随状态快照下发的页面缩略图（已裁好缩到 400×400）；没有时是空串，磁贴走纯文字形态。 */
  const thumbnail = computed(() => (state.value.status === "running" ? state.value.thumbnail : ""));

  /** 磁贴是否出现：跑着而且真的有地址 */
  const visible = computed(() => state.value.status === "running" && url.value !== "");

  return { url, title, thumbnail, visible, syncConversation };
}

/** 地址栏里只显示去掉协议与末尾斜杠的短形态；完整地址留在 title 里。 */
export function formatBrowserAddress(url: string): string {
  if (!url) return "";
  return url.replace(/^https?:\/\//i, "").replace(/\/$/, "");
}
