import { readonly, shallowRef } from "vue";
import type { TimerActiveEntry } from "../utils/timer-entry";

/**
 * 活跃定时器缓存：`monitor.changed`（timer 域）的 `activeTimers` 与首帧 `timer_list_active`
 * 都写这一份，侧栏直接读，不再自己发请求。
 *
 * 只保留启用项：停用条目在写入时就丢掉，侧栏与磁贴看到的口径只有一套。
 */
const activeTimers = shallowRef<TimerActiveEntry[]>([]);

/** 只读引用：写入口只有下面的 applyTimerActivePush */
export const timerActiveEntries = readonly(activeTimers);

function normalizeTimerActiveEntry(raw: unknown): TimerActiveEntry | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return null;
  }
  const item = raw as Record<string, unknown>;
  const id = String(item.id ?? "").trim();
  if (!id) {
    return null;
  }
  // 缺字段就补默认值，不因为一个字段缺失整条丢掉
  return {
    id,
    message: String(item.message ?? ""),
    messagePreview: String(item.messagePreview ?? ""),
    conversationId: item.conversationId == null ? null : String(item.conversationId),
    dispatchMode: item.dispatchMode === "delegate" ? "delegate" : "direct",
    enabled: item.enabled !== false,
    runAt: String(item.runAt ?? ""),
    cron: item.cron == null ? null : String(item.cron),
    endAt: item.endAt == null ? null : String(item.endAt),
    lastTriggeredAt: item.lastTriggeredAt == null ? null : String(item.lastTriggeredAt),
    nextRunAt: item.nextRunAt == null ? null : String(item.nextRunAt),
    createdAt: String(item.createdAt ?? ""),
  };
}

/**
 * 整体替换缓存。
 *
 * 只有真的传了数组才替换：推送里没有 `activeTimers` 字段（非 timer 域、或后端取快照失败省略了字段）
 * 一律保留旧缓存；传空数组表示当前没有启用中的定时器，清空。
 */
export function applyTimerActivePush(raw: unknown): void {
  if (!Array.isArray(raw)) {
    return;
  }
  const next: TimerActiveEntry[] = [];
  let dropped = 0;
  for (const item of raw) {
    const entry = normalizeTimerActiveEntry(item);
    if (!entry) {
      dropped += 1;
      continue;
    }
    // 停用项不进侧栏，属于预期过滤，不计入丢弃
    if (!entry.enabled) continue;
    next.push(entry);
  }
  if (dropped > 0) {
    console.warn("[定时器活跃缓存] 跳过无法识别的条目", { dropped, total: raw.length });
  }
  activeTimers.value = next;
}
