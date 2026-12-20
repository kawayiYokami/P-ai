/**
 * 与后端 `conversation_meta_can_own_team_roster` 同语义：
 * 前台普通会话（chat）或绑定私聊的远程联系人会话可拥有队伍名册。
 *
 * 不能拿 `parentConversationId` 排除：侧会话与委托会话已由 `conversationKind`
 * 区分，分支会话同样是普通 chat 会话，只是记了来源会话 id。
 */
export function conversationCanOwnTeamRoster(item: any): boolean {
  if (!item) return false;
  if (item.isDraft) return false;
  if (String(item.kind || "") === "remote_im_contact") {
    return String(item.remoteContactType || "").trim().toLowerCase() === "private";
  }
  return String(item.conversationKind || "chat").trim() === "chat";
}
