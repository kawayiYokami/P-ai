/**
 * html-widget 围栏「文件形态」的内容缓存，口径与本地图片缩略图缓存一致：
 * 每条缓存记录文件签名（modifiedMs + len）与「引用过这个文件的 messageId 集合」：
 * - 同一消息重复渲染同一路径（虚拟列表卸载重挂载）：直接用缓存，不读盘；
 * - 新消息首次引用已缓存的路径：先 statFile 校验签名，没变就只记下 messageId，变了才重读；
 * - 读取或校验失败：保留旧内容，并撤销本次临时记上的 messageId，让该消息还能重试；
 * - 同一路径的并发请求只发一次，等待方共享结果。
 */
export type AgentEmbedFilePayload = {
  content: string;
  modifiedMs: number;
  len: number;
};

export type AgentEmbedFileStat = {
  exists: boolean;
  modifiedMs: number;
  len: number;
};

export type AgentEmbedCacheOptions = {
  readFile: (path: string) => Promise<AgentEmbedFilePayload>;
  statFile?: (path: string) => Promise<AgentEmbedFileStat | null | undefined>;
  limit?: number;
  onError?: (error: unknown, path: string) => void;
};

export type AgentEmbedEntry = {
  code: string;
  modifiedMs: number;
  len: number;
  messageIds: Set<string>;
};

export type AgentEmbedOutcome = {
  code: string;
  failed: boolean;
  error?: string;
};

const DEFAULT_AGENT_EMBED_CACHE_LIMIT = 60;

function normalizeMs(value: unknown): number {
  const num = Number(value);
  return Number.isFinite(num) && num > 0 ? Math.round(num) : 0;
}

function normalizeLen(value: unknown): number {
  const num = Number(value);
  return Number.isFinite(num) && num >= 0 ? Math.round(num) : 0;
}

export function createAgentEmbedCache(options: AgentEmbedCacheOptions) {
  const limit = Math.max(1, Math.floor(options.limit ?? DEFAULT_AGENT_EMBED_CACHE_LIMIT));
  const entries = new Map<string, AgentEmbedEntry>();
  const pending = new Map<string, Promise<AgentEmbedOutcome>>();

  function touchEntry(src: string, entry: AgentEmbedEntry) {
    entries.delete(src);
    entries.set(src, entry);
    while (entries.size > limit) {
      const oldestSrc = entries.keys().next().value;
      if (oldestSrc === undefined) break;
      entries.delete(oldestSrc);
    }
  }

  function addMessageId(src: string, messageId: string) {
    if (!messageId) return;
    const entry = entries.get(src);
    if (!entry || entry.messageIds.has(messageId)) return;
    entry.messageIds.add(messageId);
  }

  function removeMessageId(src: string, messageId: string, cached?: AgentEmbedEntry) {
    if (!messageId) return;
    entries.get(src)?.messageIds.delete(messageId);
    cached?.messageIds.delete(messageId);
  }

  async function verifyAndRead(
    src: string,
    path: string,
    cached: AgentEmbedEntry | undefined,
    triggerMessageId: string,
    addedTriggerMessageId: boolean,
  ): Promise<AgentEmbedOutcome> {
    try {
      if (cached && options.statFile) {
        const stat = await options.statFile(path).catch(() => null);
        if (stat && stat.exists !== false
          && normalizeMs(stat.modifiedMs) === cached.modifiedMs
          && normalizeLen(stat.len) === cached.len) {
          const existing = entries.get(src);
          if (existing) {
            existing.modifiedMs = normalizeMs(stat.modifiedMs);
            addMessageId(src, triggerMessageId);
            touchEntry(src, existing);
            return { code: existing.code, failed: false };
          }
          // 校验期间条目被并发淘汰：回落发起前持有的旧内容并重建。
          const restored: AgentEmbedEntry = {
            code: cached.code,
            modifiedMs: normalizeMs(stat.modifiedMs),
            len: normalizeLen(stat.len),
            messageIds: new Set(cached.messageIds),
          };
          if (triggerMessageId) restored.messageIds.add(triggerMessageId);
          touchEntry(src, restored);
          return { code: restored.code, failed: false };
        }
      }
      const file = await options.readFile(path);
      const code = String(file?.content ?? "");
      if (!code.trim()) {
        if (addedTriggerMessageId) removeMessageId(src, triggerMessageId, cached);
        return { code: entries.get(src)?.code || cached?.code || "", failed: true, error: "文件为空或不存在" };
      }
      const messageIds = new Set<string>();
      entries.get(src)?.messageIds.forEach((id) => messageIds.add(id));
      cached?.messageIds.forEach((id) => messageIds.add(id));
      if (triggerMessageId) messageIds.add(triggerMessageId);
      const entry: AgentEmbedEntry = {
        code,
        modifiedMs: normalizeMs(file?.modifiedMs),
        len: normalizeLen(file?.len),
        messageIds,
      };
      touchEntry(src, entry);
      return { code, failed: false };
    } catch (error) {
      options.onError?.(error, path);
      if (addedTriggerMessageId) removeMessageId(src, triggerMessageId, cached);
      const message = error instanceof Error ? error.message : String(error);
      return { code: entries.get(src)?.code || cached?.code || "", failed: true, error: message };
    }
  }

  /** 同步拿缓存里已有的内容（用于先显示旧内容，避免重排闪烁）；没有缓存返回空串。 */
  function peek(src: string): string {
    return entries.get(src)?.code || "";
  }

  /** 取某条消息里某个 html 文件地址的内容；同一消息命中缓存时同步返回。 */
  function resolve(src: string, path: string, messageId = ""): Promise<AgentEmbedOutcome> {
    const mid = String(messageId || "").trim();
    const existing = pending.get(src);
    if (existing) {
      return existing.then((outcome) => {
        if (!outcome.failed) addMessageId(src, mid);
        return outcome;
      });
    }
    const cached = entries.get(src);
    if (cached && (!mid || cached.messageIds.has(mid))) {
      touchEntry(src, cached);
      return Promise.resolve({ code: cached.code, failed: false });
    }
    let addedTriggerMessageId = false;
    if (cached && mid) {
      // 发起前先记下 messageId：并发或重渲染的同消息不再各自触发校验；失败时撤销。
      cached.messageIds.add(mid);
      addedTriggerMessageId = true;
    }
    let task: Promise<AgentEmbedOutcome>;
    task = verifyAndRead(src, path, cached, mid, addedTriggerMessageId).finally(() => {
      if (pending.get(src) === task) pending.delete(src);
    });
    pending.set(src, task);
    return task;
  }

  function clear() {
    entries.clear();
    pending.clear();
  }

  return { resolve, peek, clear };
}

export type AgentEmbedCache = ReturnType<typeof createAgentEmbedCache>;
