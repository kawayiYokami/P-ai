import type { Directive } from "vue";

/**
 * 触摸点按激活：软键盘弹起时，浏览器点击底部工具栏按钮会先把焦点移走 / 收起键盘，
 * 布局随之变化，第一次点按的 click 可能被吞掉。这里在 touchend 时直接判定是否为一次有效点按，
 * 有效则阻止本次触摸的默认行为（不触发浏览器补发的 mousedown/click，也不抢输入框焦点）并
 * 主动触发按钮自身的 click。鼠标与键盘事件完全不介入，保持原样。
 *
 * 用法：把 `v-touch-tap` 挂在容器上，容器内所有 `button`（或显式带 `data-touch-tap` 的元素）
 * 都会走这套处理；也可以直接挂在按钮自身上（自身即命中）。
 * 兼容 Teleport 面板：把指令挂在面板根节点即可，各层独立绑定、互不重复触发。
 */
export const TOUCH_TAP_TARGET_SELECTOR = "button, [data-touch-tap]";
/** 手指移动超过该像素视为拖动（滚动/滑动），取消本次点按 */
export const TOUCH_TAP_MAX_MOVE_PX = 10;
/** 按住超过该时长视为长按，取消本次点按 */
export const TOUCH_TAP_MAX_DURATION_MS = 600;
/** 手动触发 click 后，抑制浏览器可能补发的同一次点击的窗口 */
export const TOUCH_TAP_CLICK_SUPPRESS_MS = 800;

export type TouchPointLike = {
  identifier?: number;
  clientX: number;
  clientY: number;
};

export type TouchTapGesture = {
  identifier: number;
  startX: number;
  startY: number;
  startedAt: number;
  target: HTMLElement;
  moved: boolean;
};

export function beginTouchTapGesture(
  touch: TouchPointLike,
  target: HTMLElement,
  now = Date.now(),
): TouchTapGesture {
  return {
    identifier: Number(touch.identifier ?? 0),
    startX: Number(touch.clientX) || 0,
    startY: Number(touch.clientY) || 0,
    startedAt: now,
    target,
    moved: false,
  };
}

function distanceFromStart(gesture: TouchTapGesture, touch: TouchPointLike): number {
  const dx = (Number(touch.clientX) || 0) - gesture.startX;
  const dy = (Number(touch.clientY) || 0) - gesture.startY;
  return Math.hypot(dx, dy);
}

/** 记录移动过程：超过容差就标记取消，不阻止浏览器自身滚动。 */
export function updateTouchTapGesture(
  gesture: TouchTapGesture,
  touch: TouchPointLike | null | undefined,
  maxMovePx = TOUCH_TAP_MAX_MOVE_PX,
): boolean {
  if (!touch) {
    gesture.moved = true;
    return false;
  }
  if (distanceFromStart(gesture, touch) > maxMovePx) {
    gesture.moved = true;
  }
  return !gesture.moved;
}

/** 结束判定：未移动、未超时、落点仍在容差内才算一次有效点按。 */
export function isTouchTapGesture(
  gesture: TouchTapGesture,
  endTouch: TouchPointLike | null | undefined,
  now = Date.now(),
  options: { maxMovePx?: number; maxDurationMs?: number } = {},
): boolean {
  if (gesture.moved || !endTouch) return false;
  const maxMovePx = options.maxMovePx ?? TOUCH_TAP_MAX_MOVE_PX;
  const maxDurationMs = options.maxDurationMs ?? TOUCH_TAP_MAX_DURATION_MS;
  if (now - gesture.startedAt > maxDurationMs) return false;
  return distanceFromStart(gesture, endTouch) <= maxMovePx;
}

function closestTouchTarget(target: EventTarget | null): HTMLElement | null {
  if (!(target instanceof Element)) return null;
  const matched = target.closest(TOUCH_TAP_TARGET_SELECTOR);
  return matched instanceof HTMLElement ? matched : null;
}

function isDisabledTarget(target: HTMLElement): boolean {
  if (target instanceof HTMLButtonElement && target.disabled) return true;
  return target.getAttribute("aria-disabled") === "true";
}

function findTouchById(
  list: ArrayLike<TouchPointLike> | null | undefined,
  identifier: number,
): TouchPointLike | null {
  if (!list) return null;
  for (let index = 0; index < list.length; index += 1) {
    const touch = list[index];
    if (Number(touch?.identifier ?? 0) === identifier) return touch;
  }
  return null;
}

/** 同一次触摸事件只会被最内层命中的容器认领，避免嵌套（Teleport 面板/外层 composer）重复激活。 */
const claimedTouchEvents = new WeakSet<Event>();
const layerCleanups = new WeakMap<HTMLElement, () => void>();

type TouchTapLayer = {
  cleanup: () => void;
};

function attachTouchTapLayer(root: HTMLElement): TouchTapLayer {
  const suppressClickUntil = new WeakMap<HTMLElement, number>();
  let gesture: TouchTapGesture | null = null;
  let syntheticClickDepth = 0;

  const onTouchStart = (event: Event) => {
    gesture = null;
    if (claimedTouchEvents.has(event)) return;
    const touchEvent = event as TouchEvent;
    const touches = touchEvent.touches;
    if (!touches || touches.length !== 1) return;
    const target = closestTouchTarget(event.target);
    if (!target || !root.contains(target) || isDisabledTarget(target)) return;
    claimedTouchEvents.add(event);
    gesture = beginTouchTapGesture(touches[0], target, Date.now());
  };

  const onTouchMove = (event: Event) => {
    if (!gesture) return;
    const touch = findTouchById((event as TouchEvent).touches, gesture.identifier);
    if (!touch) {
      gesture = null;
      return;
    }
    updateTouchTapGesture(gesture, touch);
  };

  const onTouchCancel = () => {
    gesture = null;
  };

  const onTouchEnd = (event: Event) => {
    const current = gesture;
    gesture = null;
    if (!current || claimedTouchEvents.has(event)) return;
    const touchEvent = event as TouchEvent;
    const endTouch = findTouchById(touchEvent.changedTouches, current.identifier)
      ?? touchEvent.changedTouches?.[0]
      ?? null;
    if (!isTouchTapGesture(current, endTouch, Date.now())) return;
    claimedTouchEvents.add(event);
    // 阻止浏览器补发 mousedown/click：输入框保持焦点、软键盘不收起，也不会二次触发。
    touchEvent.preventDefault();
    const target = current.target;
    if (!target.isConnected || isDisabledTarget(target)) return;
    suppressClickUntil.set(target, Date.now() + TOUCH_TAP_CLICK_SUPPRESS_MS);
    syntheticClickDepth += 1;
    try {
      target.click();
    } finally {
      syntheticClickDepth -= 1;
    }
  };

  const onClickCapture = (event: MouseEvent) => {
    if (syntheticClickDepth > 0) return;
    const target = closestTouchTarget(event.target);
    if (!target) return;
    const until = suppressClickUntil.get(target);
    if (until === undefined) return;
    suppressClickUntil.delete(target);
    if (Date.now() <= until) {
      event.preventDefault();
      event.stopPropagation();
    }
  };

  root.addEventListener("touchstart", onTouchStart, { passive: true });
  root.addEventListener("touchmove", onTouchMove, { passive: true });
  root.addEventListener("touchcancel", onTouchCancel, { passive: true });
  root.addEventListener("touchend", onTouchEnd, { passive: false });
  root.addEventListener("click", onClickCapture, true);

  return {
    cleanup: () => {
      root.removeEventListener("touchstart", onTouchStart);
      root.removeEventListener("touchmove", onTouchMove);
      root.removeEventListener("touchcancel", onTouchCancel);
      root.removeEventListener("touchend", onTouchEnd);
      root.removeEventListener("click", onClickCapture, true);
    },
  };
}

export const vTouchTap: Directive<HTMLElement> = {
  mounted(el) {
    layerCleanups.get(el)?.();
    layerCleanups.set(el, attachTouchTapLayer(el).cleanup);
  },
  beforeUnmount(el) {
    layerCleanups.get(el)?.();
    layerCleanups.delete(el);
  },
};
