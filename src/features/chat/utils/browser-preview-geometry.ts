/**
 * 内置浏览器面板的坐标换算：页面逻辑坐标 ↔ 面板像素。
 *
 * 全仓只允许存在这一份换算。光标、元素高亮框、人工标注、点击回算四处都调这里的函数，
 * 任何一处自己写 `rect.width / 390` 都会在某一档、某一宽度下画偏，而且每处单看都像对的。
 *
 * 前提：面板里的 `<img>` 用 `max-width/max-height: 100%` + `width/height: auto`，
 * 所以图片元素的盒子**就是实际绘制区域**，不存在「盒子比画面大、图居中留白」的情况。
 * 一旦改成 `width: 100%` 或给容器定死宽高比，这个前提就没了，比例会不再唯一。
 */

/** 页面逻辑坐标里的点，单位与截图 viewport 一致。 */
export type PagePoint = { x: number; y: number };

/** 页面逻辑坐标里的矩形，单位同上。 */
export type PageRect = { x: number; y: number; width: number; height: number };

/** 帧的像素尺寸，来自后端推来的 `ScreenshotFrame.width/height`。 */
export type FrameSize = { width: number; height: number };

/** 图片元素盒子，取 `getBoundingClientRect()` 的宽高。 */
export type ImageBox = { width: number; height: number };

/** 叠在图片上的绝对定位盒子。 */
export type StageBox = { left: number; top: number; width: number; height: number };

/**
 * 页面坐标 → 面板像素的唯一比例：图片盒宽 / 帧宽。
 *
 * 任何一侧不是正数时返回 0，调用方据此判断「还画不了」（首帧未到、图片未加载完成）。
 * 返回 0 而不是抛错，是因为这些情况在正常流程里每天都会发生，不是异常。
 */
export function previewScale(imageBox: ImageBox, frame: FrameSize): number {
  const frameWidth = Number(frame?.width) || 0;
  const boxWidth = Number(imageBox?.width) || 0;
  if (frameWidth <= 0 || boxWidth <= 0) return 0;
  return boxWidth / frameWidth;
}

/** 页面坐标里的点 → 叠加层里的绝对定位坐标。 */
export function toStagePoint(point: PagePoint, scale: number): PagePoint {
  const s = Number(scale) || 0;
  return {
    x: (Number(point?.x) || 0) * s,
    y: (Number(point?.y) || 0) * s,
  };
}

/** 页面坐标里的矩形 → 叠加层里的绝对定位盒子。 */
export function toStageBox(rect: PageRect, scale: number): StageBox {
  const s = Number(scale) || 0;
  const left = (Number(rect?.x) || 0) * s;
  const top = (Number(rect?.y) || 0) * s;
  return {
    left,
    top,
    width: Math.max(0, (Number(rect?.width) || 0) * s),
    height: Math.max(0, (Number(rect?.height) || 0) * s),
  };
}

/**
 * 面板上的点（相对图片盒子左上角）→ 页面坐标，用于把用户点击交给 `browser_pick_element`。
 *
 * 与 [`toStagePoint`] 互为逆运算：`toPagePoint(toStagePoint(p, s), s) === p`。
 * `scale` 为 0 时返回原点——此时画面上什么都没有，不该发出取点请求。
 */
export function toPagePoint(panelPoint: PagePoint, scale: number): PagePoint {
  const s = Number(scale) || 0;
  if (s <= 0) return { x: 0, y: 0 };
  return {
    x: (Number(panelPoint?.x) || 0) / s,
    y: (Number(panelPoint?.y) || 0) / s,
  };
}

/**
 * 把页面坐标钳进帧范围。
 *
 * 拖拽期间指针可以跑到图片外面（监听挂在 window 上），不钳位就会画出越过右/下边缘的框：
 * 合成 PNG 会静默裁掉，清单却写着超出画面尺寸的坐标，读清单的人会以为画面比实际大。
 */
export function clampPagePoint(point: PagePoint, frame: FrameSize): PagePoint {
  const width = Number(frame?.width) || 0;
  const height = Number(frame?.height) || 0;
  const x = Number(point?.x) || 0;
  const y = Number(point?.y) || 0;
  return {
    x: Math.min(Math.max(x, 0), Math.max(0, width)),
    y: Math.min(Math.max(y, 0), Math.max(0, height)),
  };
}

/**
 * 一次按下—抬起的意图：是「点一下」还是「拖出了一个框」。
 *
 * 只有两种结果，是因为这两种必须互斥：拖出框的同时顺手点一下页面，
 * 用户会看到刚圈中的东西被点走了。阈值用页面像素，与 `MIN_SHAPE_PAGE_PX` 同一套口径。
 */
export type DragAction = { kind: "click" } | { kind: "drag"; rect: PageRect };

/**
 * 起点与当前点 → 这次手势是点击还是拖拽。
 *
 * 任一边没到阈值就判为点击：那样画出来的是根线，不是框，存下来只会让用户以为画错了。
 * 反向拖（从右下往左上）按 min/abs 归一化，出来的框宽高恒为正，下游不必再判方向。
 */
export function resolveDragAction(start: PagePoint, current: PagePoint, thresholdPx: number): DragAction {
  const x1 = Number(start?.x) || 0;
  const y1 = Number(start?.y) || 0;
  const x2 = Number(current?.x) || 0;
  const y2 = Number(current?.y) || 0;
  const width = Math.abs(x2 - x1);
  const height = Math.abs(y2 - y1);
  const threshold = Number(thresholdPx) || 0;
  if (width < threshold || height < threshold) return { kind: "click" };
  return {
    kind: "drag",
    rect: {
      x: Math.min(x1, x2),
      y: Math.min(y1, y2),
      width,
      height,
    },
  };
}
