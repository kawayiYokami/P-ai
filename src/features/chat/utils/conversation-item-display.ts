import type { ChatConversationOverviewItem, ConversationPreviewMessage } from "../../../types/app";

// ==================== 会话项展示判定（纯函数，供 ChatConversationItem 与 Sidebar 共用） ====================

/**
 * 会话项档位：
 *   full   完整项——头像 + 标题 + 摘要两行，本地列表默认形态
 *   sim    简单两行——无头像，标题 + 摘要
 *   mini   简单一行——无头像，只有标题
 *   remote 远程视图——负责人头像 + 标题，单行，不带摘要
 *   single 新单行——缩进/头像 → 标题 → 折叠按钮 → 四态信号灯
 */
export type ConversationItemLevel = "full" | "sim" | "mini" | "remote" | "single";

/**
 * 天起点：凌晨 4 点。当前时刻未到 4 点时，天起点回退到前一天 4 点。
 * 与「最近会话」计数使用同一套「凌晨 4 点区分天」的口径。
 */
export function activityDayStartMs(now: number = Date.now()): number {
  const dayStart = new Date(now);
  dayStart.setHours(4, 0, 0, 0);
  if (dayStart.getTime() > now) {
    dayStart.setDate(dayStart.getDate() - 1);
  }
  return dayStart.getTime();
}

/** 未读，或今天（凌晨 4 点起）有过活动 → sim（摘要常显）；否则 → mini（摘要折叠、hover 展开） */
export function simpleConversationItemLevel(
  item: ChatConversationOverviewItem,
  now: number = Date.now(),
): "sim" | "mini" {
  return hasUnreadOrRecentActivity(item, now) ? "sim" : "mini";
}

export function hasUnreadOrRecentActivity(
  item: ChatConversationOverviewItem,
  now: number = Date.now(),
): boolean {
  if (Number(item.unreadCount || 0) > 0) return true;
  const raw = String(item.lastMessageAt || item.updatedAt || "").trim();
  if (!raw) return false;
  const time = Date.parse(raw);
  if (!Number.isFinite(time)) return false;
  return time >= activityDayStartMs(now);
}

/** 未读角标：当前激活会话同样显示；0 不显示；超过 99 显示 99+ */
export function conversationUnreadBadge(
  item: ChatConversationOverviewItem,
  _activeConversationId: string,
): string {
  const unreadCount = Math.max(0, Number(item.unreadCount || 0));
  if (unreadCount <= 0) return "";
  return unreadCount > 99 ? "99+" : String(unreadCount);
}

/**
 * 待答问题数角标：与未读是两个字段，不合并、也不互相压制。
 * 它讲的是「这个会话里还有几个问题等你回答」，属于提醒而非警报，
 * 所以取中性色，绝不借用 error 或任何状态色。
 *
 * 与未读的两处有意差异：
 *   - 0 或字段缺失一律不渲染，不给每行加一个恒为 0 的空壳；
 *   - 当前会话照样显示：你正看着它，不代表问题已经回答过。
 */
export function conversationPendingQuestionBadge(item: ChatConversationOverviewItem): string {
  const raw = Number(item.questionCount ?? 0);
  if (!Number.isFinite(raw) || raw <= 0) return "";
  const count = Math.floor(raw);
  return count > 99 ? "99+" : String(count);
}

/** 运行时是否忙碌（流式/整理上下文/归档/压缩） */
export function conversationRuntimeBusy(runtimeState?: ChatConversationOverviewItem["runtimeState"]): boolean {
  return runtimeState === "assistant_streaming"
    || runtimeState === "organizing_context"
    || runtimeState === "archiving"
    || runtimeState === "compacting";
}

export type ConversationSignalLamp = "approval" | "busy" | "error" | "review" | "unread" | "none";

/**
 * 会话是否处于「非正常状态」：待审批 / 报错 / 待答问题提醒 / 未读。
 * 与信号灯不同，这里不按优先级压掉其他状态——只要有任一项成立，行就必须保持双行。
 */
export function conversationRowHasAbnormalState(
  item: ChatConversationOverviewItem,
  _activeConversationId: string,
  pipelineStatus?: string,
  pendingApproval?: boolean,
): boolean {
  if (pendingApproval) return true;
  if (pipelineStatus === "error") return true;
  if (Number(item.questionCount || 0) > 0) return true;
  return Math.max(0, Number(item.unreadCount || 0)) > 0;
}

/**
 * 会话是否处于需要无视时间窗口留在「最近」的异常态：
 * 在「非正常」基础上再纳入执行中、后台未查看完成结果与后台失败。
 * 与 `conversationRowHasAbnormalState` 分开：后者只管行高与信号灯，执行中不算它的异常。
 */
export function conversationNeedsRecentAttention(
  item: ChatConversationOverviewItem,
  _activeConversationId: string,
  pipelineStatus?: string,
  pendingApproval?: boolean,
): boolean {
  if (conversationRowHasAbnormalState(item, _activeConversationId, pipelineStatus, pendingApproval)) return true;
  if (pipelineStatus === "busy" || pipelineStatus === "success") return true;
  if (conversationRuntimeBusy(item.runtimeState)) return true;
  if ((item.runningChildCount ?? 0) > 0 || (item.runningDelegateCount ?? 0) > 0) return true;
  return item.backgroundStatus === "completed" || item.backgroundStatus === "failed";
}

export interface ConversationSummaryLineDecision {
  editing: boolean;
  branchDepth: number;
  avatarVisible: boolean;
  /** 综合分组：默认给聚集首行补摘要 */
  showSummaryRow: boolean;
  /** 综合 / 智能体分组：流式中的会话始终保留摘要行 */
  streamingSummaryRow: boolean;
  /** 会话正在运行（流式 / 整理 / 归档 / 压缩） */
  running: boolean;
  /** 非正常状态（待审批 / 报错 / 提醒 / 未读） */
  abnormal: boolean;
}

/**
 * 单行列表项是否展开成双行结构：
 *   - 非正常状态在任意分组下始终双行；
 *   - 运行中的会话在综合 / 智能体分组下始终双行；
 *   - 其余仍按原规则：综合分组的聚集首行（无分支、显示头像）双行。
 */
export function shouldShowConversationSummaryLine(decision: ConversationSummaryLineDecision): boolean {
  if (decision.editing) return false;
  if (decision.abnormal) return true;
  if (decision.running && decision.streamingSummaryRow) return true;
  return decision.showSummaryRow && decision.branchDepth === 0 && decision.avatarVisible;
}

/**
 * 单行行尾信号灯五态（优先级：待审批 > 错误 > 待审查 > 未读 > 执行中）。
 * 待审批来自工具审批队列（等人放行，最该先看到）；待审查使用概览项现成的 questionCount > 0；
 * 未读与执行中分开，当前激活会话也不掩盖未读。
 */
export function resolveConversationSignalLamp(
  item: ChatConversationOverviewItem,
  _activeConversationId: string,
  pipelineStatus?: string,
  pendingApproval?: boolean,
): ConversationSignalLamp {
  if (pendingApproval) {
    return "approval";
  }
  if (pipelineStatus === "error") {
    return "error";
  }
  if (Number(item.questionCount || 0) > 0) {
    return "review";
  }
  const unread = Math.max(0, Number(item.unreadCount || 0));
  if (unread > 0) {
    return "unread";
  }
  if (pipelineStatus === "busy" || conversationRuntimeBusy(item.runtimeState)) {
    return "busy";
  }
  return "none";
}
