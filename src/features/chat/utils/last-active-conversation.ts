const LAST_ACTIVE_CONVERSATION_STORAGE_KEY = "easy_call.chat.last_active_conversation_id.v1";
const LAST_ACTIVE_APP_ROOT_STORAGE_KEY = "easy_call.chat.last_active_app_root.v1";

export function readLastActiveConversationId(): string {
  if (typeof window === "undefined") return "";
  return String(window.localStorage.getItem(LAST_ACTIVE_CONVERSATION_STORAGE_KEY) || "").trim();
}

export function writeLastActiveConversationId(conversationId: string) {
  if (typeof window === "undefined") return;
  const cid = String(conversationId || "").trim();
  if (!cid) return;
  window.localStorage.setItem(LAST_ACTIVE_CONVERSATION_STORAGE_KEY, cid);
}

export function clearLastActiveConversationId(): void {
  if (typeof window === "undefined") return;
  window.localStorage.removeItem(LAST_ACTIVE_CONVERSATION_STORAGE_KEY);
}

export function readLastActiveAppRoot(): string {
  if (typeof window === "undefined") return "";
  return String(window.localStorage.getItem(LAST_ACTIVE_APP_ROOT_STORAGE_KEY) || "").trim();
}

export function writeLastActiveAppRoot(appRoot: string): void {
  if (typeof window === "undefined") return;
  const normalized = String(appRoot || "").trim();
  if (!normalized) return;
  window.localStorage.setItem(LAST_ACTIVE_APP_ROOT_STORAGE_KEY, normalized);
}

export function isValidConversationIdInCandidates(
  conversationId: string,
  candidates: any[],
): boolean {
  const cid = String(conversationId || "").trim();
  if (!cid || !Array.isArray(candidates)) return false;
  return candidates.some((item) => String(item?.conversationId || "").trim() === cid);
}

/**
 * 前台可恢复的会话＝本地未归档列表 + 远程联系人会话列表。
 * 远程联系人会话不进本地未归档概览（后端 conversation_meta_visible_in_foreground_lists
 * 明确排除 remote_im_contact），只按本地列表校验会把「上次打开的是远程会话」判成失效，
 * 进而清掉记录、刷新后回落到本地会话。
 */
export function isConversationIdInForegroundCandidates(
  conversationId: string,
  localConversations: any[] | null | undefined,
  remoteImContactConversations: any[] | null | undefined,
): boolean {
  return isValidConversationIdInCandidates(conversationId, [
    ...(Array.isArray(localConversations) ? localConversations : []),
    ...(Array.isArray(remoteImContactConversations) ? remoteImContactConversations : []),
  ]);
}
