/**
 * 本地聊天图片缩略图的路径缓存。
 *
 * 每条缓存记录最后修改时间与「出现过这张图的 messageId 集合」：
 * - 同一消息重复渲染同一路径：直接用缓存，不请求；
 * - 新消息首次引用已缓存的路径：把 messageId 记进集合，并带 modifiedMs 向后端校验一次；
 * - 后端回 unchanged：保留旧 dataUrl，只更新 modifiedMs；
 * - 文件已变化：用新 dataUrl 替换；
 * - 请求失败：保留旧图；
 * - 同一路径的并发请求只发一次，等待方共享结果。
 */
export type TransportThumbnailEntry = {
  dataUrl: string;
  modifiedMs: number;
  messageIds: Set<string>;
};

export type TransportThumbnailFetchParams = {
  path: string;
  modifiedMs?: number;
};

export type TransportThumbnailFetchResult = {
  dataUrl?: string | null;
  modifiedMs?: number | null;
  unchanged?: boolean | null;
};

export type TransportThumbnailFetcher = (
  params: TransportThumbnailFetchParams,
) => Promise<TransportThumbnailFetchResult | null | undefined>;

export type TransportThumbnailCacheOptions = {
  fetchThumbnail: TransportThumbnailFetcher;
  limit?: number;
  onError?: (error: unknown, path: string) => void;
};

const DEFAULT_TRANSPORT_THUMBNAIL_CACHE_LIMIT = 40;

function normalizeModifiedMs(value: unknown): number {
  const num = Number(value);
  return Number.isFinite(num) && num > 0 ? Math.round(num) : 0;
}

export function createTransportThumbnailCache(options: TransportThumbnailCacheOptions) {
  const limit = Math.max(1, Math.floor(options.limit ?? DEFAULT_TRANSPORT_THUMBNAIL_CACHE_LIMIT));
  const entries = new Map<string, TransportThumbnailEntry>();
  const pending = new Map<string, Promise<ThumbnailFetchOutcome>>();

  type ThumbnailFetchOutcome = { dataUrl: string; failed: boolean };

  function touchEntry(path: string, entry: TransportThumbnailEntry) {
    entries.delete(path);
    entries.set(path, entry);
    while (entries.size > limit) {
      const oldestPath = entries.keys().next().value;
      if (oldestPath === undefined) break;
      entries.delete(oldestPath);
    }
  }

  function addMessageId(path: string, messageId: string) {
    if (!messageId) return;
    const entry = entries.get(path);
    if (!entry || entry.messageIds.has(messageId)) return;
    entry.messageIds.add(messageId);
  }

  function removeMessageId(path: string, messageId: string, cached?: TransportThumbnailEntry) {
    if (!messageId) return;
    entries.get(path)?.messageIds.delete(messageId);
    cached?.messageIds.delete(messageId);
  }

  async function fetchAndUpdate(
    path: string,
    cached: TransportThumbnailEntry | undefined,
    triggerMessageId: string,
    addedTriggerMessageId: boolean,
  ): Promise<ThumbnailFetchOutcome> {
    try {
      const params: TransportThumbnailFetchParams = { path };
      if (cached) params.modifiedMs = cached.modifiedMs;
      const result = await options.fetchThumbnail(params);
      const currentMtime = normalizeModifiedMs(result?.modifiedMs);
      if (result?.unchanged) {
        const existing = entries.get(path);
        if (existing) {
          if (currentMtime > 0) existing.modifiedMs = currentMtime;
          touchEntry(path, existing);
          return { dataUrl: existing.dataUrl, failed: false };
        }
        // 校验期间条目可能被并发 LRU 淘汰：回落发起校验前持有的旧图并重建条目。
        if (cached) {
          const restored: TransportThumbnailEntry = {
            dataUrl: cached.dataUrl,
            modifiedMs: currentMtime > 0 ? currentMtime : cached.modifiedMs,
            messageIds: new Set(cached.messageIds),
          };
          touchEntry(path, restored);
          return { dataUrl: restored.dataUrl, failed: false };
        }
        return { dataUrl: "", failed: false };
      }
      const dataUrl = String(result?.dataUrl || "").trim();
      if (!dataUrl) {
        if (addedTriggerMessageId) removeMessageId(path, triggerMessageId, cached);
        return { dataUrl: entries.get(path)?.dataUrl || cached?.dataUrl || "", failed: true };
      }
      const messageIds = new Set<string>();
      const existing = entries.get(path);
      existing?.messageIds.forEach((id) => messageIds.add(id));
      cached?.messageIds.forEach((id) => messageIds.add(id));
      if (triggerMessageId) messageIds.add(triggerMessageId);
      const entry: TransportThumbnailEntry = {
        dataUrl,
        modifiedMs: currentMtime > 0 ? currentMtime : (cached?.modifiedMs ?? 0),
        messageIds,
      };
      touchEntry(path, entry);
      return { dataUrl, failed: false };
    } catch (error) {
      options.onError?.(error, path);
      // 本次为校验新消息而临时记上的 messageId 必须撤销，回落到旧图后该消息仍可重试。
      if (addedTriggerMessageId) removeMessageId(path, triggerMessageId, cached);
      return { dataUrl: entries.get(path)?.dataUrl || cached?.dataUrl || "", failed: true };
    }
  }

  /** 同步拿缓存里已有的图（用于先显示旧图，避免重排闪烁）；没有缓存返回空串。 */
  function peek(path: string): string {
    return entries.get(path)?.dataUrl || "";
  }

  /**
   * 取某条消息里某个本地图片路径的缩略图 dataUrl。
   * 命中且消息已记录时同步返回；需要刷新时带上缓存的 modifiedMs 请求一次。
   */
  function resolve(path: string, messageId = ""): Promise<string> {
    const mid = String(messageId || "").trim();
    const existing = pending.get(path);
    if (existing) {
      return existing.then((outcome) => {
        if (!outcome.failed) addMessageId(path, mid);
        return outcome.dataUrl;
      });
    }
    const cached = entries.get(path);
    if (cached && (!mid || cached.messageIds.has(mid))) {
      touchEntry(path, cached);
      return Promise.resolve(cached.dataUrl);
    }
    let addedTriggerMessageId = false;
    if (cached && mid) {
      // 发起前先记下消息 id：并发或重渲染的同消息不再各自触发校验；失败时由 fetchAndUpdate 撤销。
      cached.messageIds.add(mid);
      addedTriggerMessageId = true;
    }
    let task: Promise<ThumbnailFetchOutcome>;
    task = fetchAndUpdate(path, cached, mid, addedTriggerMessageId).finally(() => {
      if (pending.get(path) === task) pending.delete(path);
    });
    pending.set(path, task);
    return task.then((outcome) => outcome.dataUrl);
  }

  function clear() {
    entries.clear();
    pending.clear();
  }

  return { resolve, peek, clear };
}

export type TransportThumbnailCache = ReturnType<typeof createTransportThumbnailCache>;
