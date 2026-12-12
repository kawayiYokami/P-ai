/**
 * 捕获模式悬停元素预览的请求节奏与标签摆放：纯函数/纯状态机，不碰 DOM、不发请求。
 *
 * 节奏四条全部收在这里，组件只负责「把指针点喂进来、把决定发出去的请求发出去」：
 * - 节流 120ms：两次发请求至少间隔 120ms，窗口内的移动只记最新位置；
 * - 在途互斥：上一条请求没回来绝不发新的，回来后才决定补发记下的那个位置；
 * - 位置去重：点先取整到帧坐标，与已发/待发位置相同就不重复发；
 * - 离开即作废：`reset()` 后在途结果按序号对不上直接丢，待发位置一并清掉。
 *
 * 时间一律由调用方传入（组件传 `performance.now()`），这里不读时钟、不设定时器：
 * 指针停住后不会有任何请求——补发只发生在「上一条回来」或「调用方按返回的
 * 延迟触发一次 flush」时，各一次，不轮询。
 */
import type { PagePoint, PageRect, StageBox } from "./browser-preview-geometry";

/** 两条悬停请求之间的最小间隔（毫秒）。指针在这个粒度上跟手，请求量比 80ms 少三分之一。 */
export const HOVER_THROTTLE_MS = 120;

/** 预览标签高度（像素），与舞台 CSS 的 11px 字 + 16px 行高 + 上下各 1px 内边距一致。 */
export const HOVER_LABEL_HEIGHT = 18;

/** `browser_hover_element` 的回包；取不到元素时后端可能给空 rect 或直接失败，前端都清空预览。 */
export interface BrowserHoverElementResult {
  rect: PageRect;
  label: string;
}

export interface HoverRequest {
  /** 单调递增的请求序号；结果落地前用它对号，过期响应认不出自己的序号即丢。 */
  seq: number;
  /** 已取整的帧坐标点。 */
  point: PagePoint;
}

export interface HoverCompletion {
  /** 这次回来的结果是否还能落地：期间被更新的请求取代或被 reset 作废时为 false。 */
  accepted: boolean;
  /** 回来后立刻要补发的那条（指针已挪位且节流窗口已过），没有则 null。 */
  next: HoverRequest | null;
}

/** 帧坐标点取整：去重的最小单位，也是真正发给后端的坐标。 */
export function roundHoverPoint(point: PagePoint): PagePoint {
  return {
    x: Math.round(Number(point?.x) || 0),
    y: Math.round(Number(point?.y) || 0),
  };
}

function samePoint(a: PagePoint | null, b: PagePoint | null): boolean {
  return a !== null && b !== null && a.x === b.x && a.y === b.y;
}

export class BrowserHoverGate {
  private seqCounter = 0;
  private inFlightSeq: number | null = null;
  private lastSentAt = Number.NEGATIVE_INFINITY;
  private lastSentPoint: PagePoint | null = null;
  private pendingPoint: PagePoint | null = null;

  private dispatch(point: PagePoint, now: number): HoverRequest {
    this.seqCounter += 1;
    this.inFlightSeq = this.seqCounter;
    this.lastSentPoint = point;
    this.lastSentAt = now;
    this.pendingPoint = null;
    return { seq: this.seqCounter, point };
  }

  /**
   * 指针移动喂进来一个（未取整的）帧坐标点。
   * 返回要立刻发出的请求；返回 null 表示已记下待发或与上一位置重复。
   * `enabled` 为 false（非捕获模式）时什么都不记、不发，并清掉已记的待发位置。
   */
  move(point: PagePoint, now: number, enabled = true): HoverRequest | null {
    if (!enabled) {
      this.pendingPoint = null;
      return null;
    }
    const rounded = roundHoverPoint(point);
    if (samePoint(rounded, this.lastSentPoint) || samePoint(rounded, this.pendingPoint)) {
      return null;
    }
    if (this.inFlightSeq !== null || now - this.lastSentAt < HOVER_THROTTLE_MS) {
      this.pendingPoint = rounded;
      return null;
    }
    return this.dispatch(rounded, now);
  }

  /**
   * 一条请求回来了（成功或失败都调用）。
   * 序号对不上（已被取代或已被 reset 作废）就整条丢弃；
   * 对得上但期间指针又挪了位且节流已过，立刻补发最新位置，这次结果不再落地。
   */
  complete(seq: number, now: number): HoverCompletion {
    if (seq !== this.inFlightSeq) {
      return { accepted: false, next: null };
    }
    this.inFlightSeq = null;
    const pending = this.pendingPoint;
    if (!pending || samePoint(pending, this.lastSentPoint)) {
      this.pendingPoint = null;
      return { accepted: true, next: null };
    }
    if (now - this.lastSentAt < HOVER_THROTTLE_MS) {
      // 节流窗口还没过：这次结果先落地，待发位置留给 flush 补发。
      return { accepted: true, next: null };
    }
    return { accepted: false, next: this.dispatch(pending, now) };
  }

  /** 到期补发一次：调用方按 `delayUntilFlush` 定的时刻触发。不会自己反复调用轮询。 */
  flush(now: number): HoverRequest | null {
    if (this.inFlightSeq !== null || !this.pendingPoint) return null;
    if (samePoint(this.pendingPoint, this.lastSentPoint)) {
      this.pendingPoint = null;
      return null;
    }
    if (now - this.lastSentAt < HOVER_THROTTLE_MS) return null;
    return this.dispatch(this.pendingPoint, now);
  }

  /** 待发位置还要等多久（毫秒）才能发；没有待发或正等回包时返回 null。 */
  delayUntilFlush(now: number): number | null {
    if (this.inFlightSeq !== null || !this.pendingPoint) return null;
    if (samePoint(this.pendingPoint, this.lastSentPoint)) return null;
    const remaining = HOVER_THROTTLE_MS - (now - this.lastSentAt);
    return remaining > 0 ? remaining : 0;
  }

  /** 指针离开画布/模式切换：待发清掉，在途结果凭序号作废，去重记忆一并清（重新进入要立刻能查）。 */
  reset(): void {
    this.seqCounter += 1;
    this.inFlightSeq = null;
    this.pendingPoint = null;
    this.lastSentPoint = null;
    this.lastSentAt = Number.NEGATIVE_INFINITY;
  }
}

// ---------------------------------------------------------------------------
// 标签摆放
// ---------------------------------------------------------------------------

export interface HoverLabelSize {
  width: number;
  height: number;
}

export type HoverLabelPlacement = "above" | "inside";

export interface HoverLabelPosition {
  left: number;
  top: number;
  placement: HoverLabelPlacement;
}

/**
 * 标签宽度估算（像素）：11px 字号下半角字符约 6.5px、全角约 11px，另加左右内边距。
 *
 * 只用于决定翻转点；最终位置还会钳进画布内，估算偏几像素不会让标签溢出。
 */
export function estimateHoverLabelWidth(label: string): number {
  let width = 12;
  for (const char of label) {
    width += (char.codePointAt(0) ?? 0) > 0xff ? 11 : 6.5;
  }
  return width;
}

/**
 * 标签位置（叠加层坐标）：默认贴在框顶上方左对齐（above）；
 * 贴不上（框顶挨着画布上沿）或靠右放不下时翻进框内（inside），靠右翻转时与框右沿对齐。
 * 无论哪种姿势，最终都钳进画布范围，标签不比画布宽时绝不溢出。
 */
export function resolveHoverLabelPosition(
  box: StageBox,
  label: HoverLabelSize,
  container: { width: number; height: number },
): HoverLabelPosition {
  const labelWidth = Math.max(0, Number(label?.width) || 0);
  const labelHeight = Math.max(0, Number(label?.height) || 0);
  const containerWidth = Math.max(0, Number(container?.width) || 0);
  const containerHeight = Math.max(0, Number(container?.height) || 0);
  const maxLeft = Math.max(0, containerWidth - labelWidth);
  const maxTop = Math.max(0, containerHeight - labelHeight);
  const clampLeft = (value: number): number => Math.min(Math.max(value, 0), maxLeft);

  const boxLeft = Number(box?.left) || 0;
  const boxTop = Number(box?.top) || 0;
  const boxRight = boxLeft + Math.max(0, Number(box?.width) || 0);

  if (boxTop - labelHeight >= 0 && boxLeft + labelWidth <= containerWidth) {
    return { left: clampLeft(boxLeft), top: boxTop - labelHeight, placement: "above" };
  }

  const insideLeft = boxLeft + labelWidth <= containerWidth ? boxLeft : boxRight - labelWidth;
  return {
    left: clampLeft(insideLeft),
    top: Math.min(Math.max(boxTop, 0), maxTop),
    placement: "inside",
  };
}
