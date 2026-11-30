/**
 * 消息头「更新条」队列：状态条与过程条共用一个出口，FIFO 顺序播放，不丢中间态。
 *
 * 抽成不依赖 Vue 的纯模块，是为了能用假定时器直接驱动播放顺序；
 * 组件里只负责把「阶段文案变化 / 计数变化 / 流式结束」接进来。
 */

export type StatusLabelEntry =
  | { kind: "status"; text: string }
  | { kind: "process" };

/** 位移动画时长。与「一条文案停留多久」是两回事，不随字数放大。 */
export const STATUS_LABEL_ANIM_MS = 240;
/** 一轮结束时的落定时间：清空队列后多快定到过程条 */
export const STATUS_LABEL_FINISH_MS = 300;

// 阅读节奏：中文每秒 12 字、英文每秒 5 个词，整体提速 30%（与 story 的 CompletedTurnGroup 同参数）
const PREVIEW_SPEED_RATE = 1.3;
const CJK_CHARS_PER_SECOND = 12 * PREVIEW_SPEED_RATE;
const ENGLISH_WORDS_PER_SECOND = 5 * PREVIEW_SPEED_RATE;
/** 单条最短停留，跟着同一个倍率缩放 */
const MIN_LABEL_MS = 300 / PREVIEW_SPEED_RATE;

const CJK_PATTERN = /[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff\uac00-\ud7af]/g;

/** 一条文案播多久：汉字数 / 12 + 英文词数 / 5，单位毫秒，已含 1.3 倍速 */
export function statusLabelHoldMs(text: string): number {
  const value = String(text || "");
  const cjkCount = (value.match(CJK_PATTERN) || []).length;
  const englishWordCount = value.split(/\s+/).filter((token => /[a-z]/i.test(token))).length;
  const seconds = cjkCount / CJK_CHARS_PER_SECOND + englishWordCount / ENGLISH_WORDS_PER_SECOND;
  return Math.max(MIN_LABEL_MS, seconds * 1000);
}

/** 停留倍率：只有一行文案，按阅读节奏算出来的间隔偏快，整体拉长三倍（与 story 同值） */
export const LABEL_HOLD_MULTIPLIER = 3;

/** 一条文案实际停留多久：阅读时长 × 3，且不低于一次位移的时长 */
export function statusLabelQueueHoldMs(text: string): number {
  return Math.max(STATUS_LABEL_ANIM_MS, statusLabelHoldMs(text) * LABEL_HOLD_MULTIPLIER);
}

export interface StatusLabelQueueOptions {
  /** 当前该显示的条目；null 表示这一行暂时空着 */
  onChange: (entry: StatusLabelEntry | null) => void;
  /** 定时器注入点，单测用假定时器驱动 */
  schedule?: (callback: () => void, ms: number) => unknown;
  cancel?: (handle: unknown) => void;
}

export interface StatusLabelQueue {
  /** 状态条有新文案：追加队尾。同一文案紧挨着重复时不重复排。 */
  pushStatus: (text: string) => void;
  /** 一轮结束：清空队列，300ms 后定格过程条（immediate 用于历史消息，立刻定格） */
  settle: (immediate?: boolean) => void;
  /** 清空一切，第二行回到空 */
  reset: () => void;
  /** 组件卸载：清定时器，不再回调 */
  dispose: () => void;
  /** 只读快照，供单测断言 */
  snapshot: () => { displayed: StatusLabelEntry | null; queued: StatusLabelEntry[] };
}

const PROCESS_ENTRY: StatusLabelEntry = { kind: "process" };

export function createStatusLabelQueue(options: StatusLabelQueueOptions): StatusLabelQueue {
  const schedule = options.schedule ?? ((callback: () => void, ms: number) => globalThis.setTimeout(callback, ms));
  const cancel = options.cancel ?? ((handle: unknown) => globalThis.clearTimeout(handle as number));

  const queued: StatusLabelEntry[] = [];
  let displayed: StatusLabelEntry | null = null;
  let playTimer: unknown = null;
  let settleTimer: unknown = null;
  let disposed = false;

  function emit(entry: StatusLabelEntry | null): void {
    displayed = entry;
    if (!disposed) options.onChange(entry);
  }

  function stopPlayTimer(): void {
    if (playTimer === null) return;
    cancel(playTimer);
    playTimer = null;
  }

  function stopSettleTimer(): void {
    if (settleTimer === null) return;
    cancel(settleTimer);
    settleTimer = null;
  }

  /** 出队一条播放；队列空了就看有没有欠着的过程条 */
  function playNext(): void {
    stopPlayTimer();
    const next = queued.shift();
    if (next) {
      emit(next);
      // 过程条是落定态：没有下一条就一直停在这里，不再计时
      if (next.kind === "process") return;
      playTimer = schedule(() => {
        playTimer = null;
        playNext();
      }, statusLabelQueueHoldMs(next.text));
      return;
    }
    // 队列空：保持当前这一条不动，不主动清空
  }

  function pushStatus(text: string): void {
    const value = String(text || "").trim();
    if (!value) return;
    if (disposed) return;
    stopSettleTimer();
    // 同一句已经显示着、后面也没排队：不重复入队（挂载时会先补一次当前阶段）
    if (queued.length === 0 && displayed?.kind === "status" && displayed.text === value) return;
    queued.push({ kind: "status", text: value });
    // 没有在播就立刻起播；在播就排队等它播完
    if (playTimer === null) playNext();
  }

  function settle(immediate = false): void {
    if (disposed) return;
    queued.length = 0;
    stopPlayTimer();
    stopSettleTimer();
    if (immediate) {
      emit(PROCESS_ENTRY);
      return;
    }
    settleTimer = schedule(() => {
      settleTimer = null;
      emit(PROCESS_ENTRY);
    }, STATUS_LABEL_FINISH_MS);
  }

  function reset(): void {
    queued.length = 0;
    stopPlayTimer();
    stopSettleTimer();
    emit(null);
  }

  function dispose(): void {
    queued.length = 0;
    stopPlayTimer();
    stopSettleTimer();
    disposed = true;
  }

  return {
    pushStatus,
    settle,
    reset,
    dispose,
    snapshot: () => ({ displayed, queued: [...queued] }),
  };
}
