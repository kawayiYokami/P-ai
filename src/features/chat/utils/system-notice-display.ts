import type { ChatMessageBlock } from "../../../types/app";

const SYSTEM_NOTICE_KIND_I18N_KEYS: Record<string, string> = {
  timer_trigger: "chat.systemNotice.kinds.timerTrigger",
  // 旧任务系统（`task` 已被 `timer` 取代）留在历史里的触发消息，按同一语义降解展示。
  task_trigger: "chat.systemNotice.kinds.timerTrigger",
  team_notice: "chat.systemNotice.kinds.teamNotice",
  browser_instance_notice: "chat.systemNotice.kinds.browserNotice",
  discussion_notice: "chat.systemNotice.kinds.discussionNotice",
  goal_continue: "chat.systemNotice.kinds.goalContinue",
  activation_event: "chat.systemNotice.kinds.activationEvent",
  unexpected_exit_recovery: "chat.systemNotice.kinds.unexpectedExitRecovery",
  session_notification: "chat.systemNotice.kinds.sessionNotification",
  terminal_background_shell: "chat.systemNotice.kinds.terminalBackgroundShell",
  delegate_result: "chat.systemNotice.kinds.delegateResult",
};

const OUTER_DETAILS_FOLD_RE =
  /^<details(?:\s+[^>]*)?>\s*<summary>([\s\S]*?)<\/summary>\s*([\s\S]*?)<\/details>\s*$/i;

export interface ParsedSystemNoticeContent {
  /** 从 `<details><summary>...</summary>` 拆出的显式标题；无折叠标题时为空串 */
  title: string;
  /** 去掉外层 `<details>` 后的直接正文（避免在消息折叠行内出现二级折叠） */
  body: string;
}

/** 从系统消息块的 providerMeta 提取语义类别（`messageKind` / `message_meta.kind`）。 */
export function resolveSystemNoticeKind(block: ChatMessageBlock): string {
  const providerMeta = (block.providerMeta || {}) as Record<string, unknown>;
  const messageMeta = (
    providerMeta.message_meta
    || providerMeta.messageMeta
    || {}
  ) as Record<string, unknown>;
  return String(providerMeta.messageKind || messageMeta.kind || "").trim();
}

/** 将系统消息语义类别映射到面向用户的多语言标签键。 */
export function systemNoticeKindI18nKey(kind: string): string {
  const normalized = String(kind || "").trim();
  return SYSTEM_NOTICE_KIND_I18N_KEYS[normalized] || "chat.systemNotice.kinds.default";
}

/**
 * 拆解系统消息内容：
 * 若后端已包了一层 `<details><summary>标题</summary>正文</details>`，
 * 将标题提到外层系统消息微行直接展示，正文脱壳后直接渲染，避免产生二级折叠。
 */
export function parseSystemNoticeContent(block: ChatMessageBlock): ParsedSystemNoticeContent {
  const raw = String(block.text || "").trim();
  if (!raw) {
    return { title: "", body: "" };
  }
  const match = raw.match(OUTER_DETAILS_FOLD_RE);
  if (match) {
    const rawTitle = match[1] ?? "";
    const rawBody = match[2] ?? "";
    if (!/(?:^|[^\\])<details\b/i.test(rawBody)) {
      const title = rawTitle
        .replace(/<[^>]+>/g, " ")
        .replace(/\s+/g, " ")
        .trim();
      return {
        title,
        body: rawBody.trim(),
      };
    }
  }
  return { title: "", body: raw };
}
