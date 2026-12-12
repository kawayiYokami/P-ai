import { describe, expect, it } from "vitest";
import {
  clampPagePoint,
  previewScale,
  resolveDragAction,
  toPagePoint,
  toStageBox,
  toStagePoint,
} from "./browser-preview-geometry";

/**
 * 只锁换算本身。面板上的边框位置、缩放、切档一律真机点着看——
 * 这类问题当初全是人眼发现的，测试一条没报。
 */
describe("browser-preview-geometry", () => {
  it("比例只取图片盒宽 / 帧宽，与面板宽度成线性", () => {
    const frame = { width: 390, height: 844 };
    const narrow = previewScale({ width: 195, height: 422 }, frame);
    const wide = previewScale({ width: 780, height: 1688 }, frame);
    expect(narrow).toBeCloseTo(0.5, 6);
    expect(wide).toBeCloseTo(2, 6);
    // 两种宽度下同一页面坐标的落点成同一比例
    expect(toStagePoint({ x: 100, y: 200 }, wide).x / toStagePoint({ x: 100, y: 200 }, narrow).x)
      .toBeCloseTo(4, 6);
  });

  it("没有帧或图片还没量出来时返回 0，不抛错", () => {
    expect(previewScale({ width: 0, height: 0 }, { width: 390, height: 844 })).toBe(0);
    expect(previewScale({ width: 300, height: 600 }, { width: 0, height: 0 })).toBe(0);
    expect(toPagePoint({ x: 12, y: 34 }, 0)).toEqual({ x: 0, y: 0 });
  });

  it("点与矩形都按同一比例缩放", () => {
    const scale = 0.5;
    expect(toStagePoint({ x: 100, y: 200 }, scale)).toEqual({ x: 50, y: 100 });
    expect(toStageBox({ x: 10, y: 20, width: 100, height: 40 }, scale))
      .toEqual({ left: 5, top: 10, width: 50, height: 20 });
  });

  it("点击回算与正向换算互为逆运算", () => {
    const scale = 0.732;
    const page = { x: 128.4, y: 655.2 };
    const back = toPagePoint(toStagePoint(page, scale), scale);
    expect(back.x).toBeCloseTo(page.x, 6);
    expect(back.y).toBeCloseTo(page.y, 6);
  });

  it("阈值内的位移判为点击，不判拖拽", () => {
    expect(resolveDragAction({ x: 100, y: 100 }, { x: 102, y: 103 }, 4)).toEqual({ kind: "click" });
    // 刚好到阈值就开始算拖拽：4 像素的手抖在 phone 档已经是一段可见距离
    expect(resolveDragAction({ x: 100, y: 100 }, { x: 104, y: 104 }, 4).kind).toBe("drag");
    // 只在一个方向超过阈值也算拖拽（细长框），但另一边不足 4 仍是点击
    expect(resolveDragAction({ x: 100, y: 100 }, { x: 130, y: 101 }, 4)).toEqual({ kind: "click" });
  });

  it("反向拖拽归一化成宽高为正的矩形", () => {
    const action = resolveDragAction({ x: 300, y: 400 }, { x: 120, y: 260 }, 4);
    expect(action.kind).toBe("drag");
    if (action.kind !== "drag") return;
    expect(action.rect.width).toBe(180);
    expect(action.rect.height).toBe(140);
    // 左上角取两点的 min，不是起点
    expect(action.rect.x).toBe(120);
    expect(action.rect.y).toBe(260);
  });

  it("拖出画布的点被钳进帧范围", () => {
    const frame = { width: 390, height: 844 };
    // 拖到右下方外面：不能留下超过 390/844 的坐标
    expect(clampPagePoint({ x: 480, y: 900 }, frame)).toEqual({ x: 390, y: 844 });
    // 拖到左上方外面
    expect(clampPagePoint({ x: -30, y: -12.5 }, frame)).toEqual({ x: 0, y: 0 });
    // 框内不受影响
    expect(clampPagePoint({ x: 120.5, y: 300.25 }, frame)).toEqual({ x: 120.5, y: 300.25 });
  });
});
