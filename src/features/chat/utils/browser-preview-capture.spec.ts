import { describe, expect, it, vi } from "vitest";
import type { BrowserAnnotation } from "../composables/use-browser-annotations";
import { groupAnnotations } from "../composables/use-browser-annotations";
import {
  ANNOTATION_IMAGE_QUALITY,
  annotationSidecarName,
  browserPreviewImageName,
  buildAnnotationAttachments,
  buildAnnotationSidecar,
  clampRectToFrame,
  drawAnnotationsOnContext,
  elementCropFileName,
} from "./browser-preview-capture";

/**
 * 合成图与 sidecar 的分支选择与注入格式。
 *
 * 真画图要 Canvas 与图片解码，这里注入假 ctx 只验「哪个形状调了哪个方法、序号对不对」——
 * 像素位置由 `toStageBox` 保证，那条已有单测。
 */

function rectAnnotation(overrides: Partial<BrowserAnnotation> = {}): BrowserAnnotation {
  return {
    id: "a-rect",
    shape: "rect",
    rect: { x: 10, y: 20, width: 100, height: 60 },
    label: "",
    outerHtml: "",
    uid: "",
    ...overrides,
  };
}

function ellipseAnnotation(overrides: Partial<BrowserAnnotation> = {}): BrowserAnnotation {
  return {
    id: "a-ellipse",
    shape: "ellipse",
    rect: { x: 40, y: 60, width: 120, height: 80 },
    label: "",
    outerHtml: "",
    uid: "",
    ...overrides,
  };
}

function textAnnotation(overrides: Partial<BrowserAnnotation> = {}): BrowserAnnotation {
  return {
    id: "a-text",
    shape: "text",
    rect: { x: 30, y: 200, width: 0, height: 0 },
    text: "这里没反应",
    fontSize: 16,
    label: "",
    outerHtml: "",
    uid: "",
    ...overrides,
  };
}

function createFakeContext() {
  const ctx = {
    canvas: { width: 390, height: 844 },
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 0,
    font: "",
    textAlign: "start",
    textBaseline: "alphabetic",
    fillRect: vi.fn(),
    strokeRect: vi.fn(),
    beginPath: vi.fn(),
    closePath: vi.fn(),
    arc: vi.fn(),
    ellipse: vi.fn(),
    fill: vi.fn(),
    stroke: vi.fn(),
    fillText: vi.fn(),
    measureText: vi.fn((value: string) => ({ width: String(value).length * 8 })),
  };
  return ctx;
}

const FRAME = { width: 1280, height: 800 };

describe("drawAnnotationsOnContext", () => {
  it("三分支各调对方法：矩形画框、椭圆只描边、文字走 fillText", () => {
    const ctx = createFakeContext();
    drawAnnotationsOnContext(
      ctx as unknown as CanvasRenderingContext2D,
      [rectAnnotation(), ellipseAnnotation(), textAnnotation()],
    );

    // 矩形：一个 strokeRect；椭圆不走矩形那条路
    expect(ctx.strokeRect).toHaveBeenCalledTimes(1);
    // 椭圆：一个 ellipse + 一次 stroke
    expect(ctx.ellipse).toHaveBeenCalledTimes(1);
    expect(ctx.stroke).toHaveBeenCalledTimes(1);
    // fill 只有序号角标（矩形、椭圆、独立文字各一个），椭圆本体没被填充
    expect(ctx.fill).toHaveBeenCalledTimes(3);
    const drawn = ctx.fillText.mock.calls.map((call) => call[0]);
    expect(drawn).toContain("这里没反应");
  });

  it("文字标注也画序号角标：fillText 里有该序号", () => {
    const ctx = createFakeContext();
    drawAnnotationsOnContext(ctx as unknown as CanvasRenderingContext2D, [textAnnotation()]);
    const drawn = ctx.fillText.mock.calls.map((call) => call[0]);
    // 独立文字就是第 1 条，图上必须有「1」才能和清单对上
    expect(drawn).toContain("1");
    expect(drawn).toContain("这里没反应");
  });

  it("被并进形状的文字不再画自己的角标", () => {
    const ctx = createFakeContext();
    // 文字落在矩形内 → 只有矩形有条目，序号 1
    drawAnnotationsOnContext(
      ctx as unknown as CanvasRenderingContext2D,
      [rectAnnotation(), textAnnotation({ id: "a-note", rect: { x: 50, y: 40, width: 0, height: 0 } })],
    );
    const drawn = ctx.fillText.mock.calls.map((call) => call[0]);
    expect(drawn).toContain("1");
    expect(drawn).not.toContain("2");
  });
});

describe("groupAnnotations", () => {
  it("文字落在椭圆内合并成一条，总条数不增", () => {
    const ellipse = ellipseAnnotation();
    const note = textAnnotation({ id: "a-note", rect: { x: 100, y: 100, width: 0, height: 0 }, text: "这一排链接太挤" });
    const groups = groupAnnotations([ellipse, note]);
    expect(groups).toHaveLength(1);
    expect(groups[0].item.id).toBe(ellipse.id);
    expect(groups[0].note).toBe("这一排链接太挤");
  });

  it("文字落在所有形状外独立成条", () => {
    const groups = groupAnnotations([
      rectAnnotation(),
      textAnnotation({ id: "a-note", rect: { x: 900, y: 700, width: 0, height: 0 } }),
    ]);
    expect(groups).toHaveLength(2);
    expect(groups[1].item.id).toBe("a-note");
    expect(groups[1].note).toBeUndefined();
  });
});

describe("buildAnnotationSidecar", () => {
  it("头部含画面尺寸，条目按中文类型名编号", async () => {
    const file = buildAnnotationSidecar(
      [rectAnnotation(), ellipseAnnotation({ uid: "12", label: '<div id="s-top-left">' }), textAnnotation()],
      { url: "https://example.com/a", title: "示例页" },
      FRAME,
    );
    const text = await file.text();
    expect(text).toContain("画面：1280×800");
    expect(text).toContain("1. [矩形] 框选区域");
    expect(text).toContain("2. [椭圆] 圈选区域，中心命中 <div id=\"s-top-left\">  uid=`12`");
    expect(text).toContain("3. [文字] 这里没反应");
    expect(text).toContain("落点：x=30 y=200");
    expect(text).not.toContain("shape=");
  });

  it("圈里打的字挂到该圈下，条目数不增", async () => {
    const file = buildAnnotationSidecar(
      [
        ellipseAnnotation(),
        textAnnotation({ id: "a-note", rect: { x: 100, y: 100, width: 0, height: 0 }, text: "这一排链接太挤" }),
      ],
      { url: "https://example.com/a" },
      FRAME,
    );
    const text = await file.text();
    expect(text).toContain("画了 1 处标注");
    expect(text).toContain("1. [椭圆] 圈选区域");
    expect(text).toContain("用户标注：这一排链接太挤");
  });

  it("没有 uid 的形状写「未匹配到单个元素」，不出现「未返回 uid」", async () => {
    const file = buildAnnotationSidecar([rectAnnotation()], {}, FRAME);
    const text = await file.text();
    expect(text).toContain("未匹配到单个元素");
    expect(text).not.toContain("未返回 uid");
  });

  it("点选出来的元素没拿到身份时写「未取到元素身份」，不说成没匹配到元素", async () => {
    const file = buildAnnotationSidecar(
      [rectAnnotation({ shape: "element", label: '<button class="btn">', outerHtml: '<button class="btn">提交</button>', uid: "" })],
      {},
      FRAME,
    );
    const text = await file.text();
    expect(text).toContain("未取到元素身份");
    // 元素是点出来的，一定存在；写成「未匹配到单个元素」会让模型以为那是一块空白区
    expect(text).not.toContain("未匹配到单个元素");
  });
});

describe("buildAnnotationAttachments", () => {
  it("合成期间撤销不影响清单：两张附件都出自进入时那一份快照", async () => {
    const live: BrowserAnnotation[] = [
      rectAnnotation(),
      textAnnotation({ id: "a-note", rect: { x: 300, y: 700, width: 0, height: 0 }, text: "这里点了没反应" }),
    ];
    let snapshotLengthDuringCompose = 0;
    const file = await buildAnnotationAttachments(
      { dataUrl: "data:,", width: 1280, height: 800, seq: 1, sessionId: "session-a", epoch: 1, device: "phone", cursor: null, url: "", mode: "screencast" },
      live,
      { url: "https://example.com/a" },
      new Date("2026-12-13T19:37:12"),
      {
        // 模拟「光栅化期间用户点了撤销」：await 之后切掉实时数组的第一条
        composeImage: async (_frame, annotations) => {
          snapshotLengthDuringCompose = annotations.length;
          live.splice(0, 1);
          return new File(["webp"], "a.webp", { type: "image/webp" });
        },
      },
    );
    const sidecarText = await file[1].text();
    // 出图时看到的是 2 条，撤销之后清单仍然是这 2 条，编号不会突然变成 1
    expect(snapshotLengthDuringCompose).toBe(2);
    expect(sidecarText).toContain("画了 2 处标注");
    expect(sidecarText).toContain("2. [文字] 这里点了没反应");
  });
});

describe("clampRectToFrame（选中自动附加的裁剪范围）", () => {
  const frameSize = { width: 390, height: 844 };

  it("框在画面内：原样返回；贴边或部分出界：只留可见部分", () => {
    expect(clampRectToFrame({ x: 10, y: 20, width: 100, height: 60 }, frameSize))
      .toEqual({ x: 10, y: 20, width: 100, height: 60 });
    // 左边伸出画面：从 0 起算，宽变小，不出现负坐标
    expect(clampRectToFrame({ x: -30, y: 20, width: 100, height: 60 }, frameSize))
      .toEqual({ x: 0, y: 20, width: 70, height: 60 });
    // 右下角伸出：钳到帧边缘
    expect(clampRectToFrame({ x: 350, y: 820, width: 100, height: 60 }, frameSize))
      .toEqual({ x: 350, y: 820, width: 40, height: 24 });
  });

  it("整块在可视区外或帧尺寸无效：返回 null——调用方据此跳过，不入一张空图", () => {
    expect(clampRectToFrame({ x: 0, y: 900, width: 100, height: 60 }, frameSize)).toBeNull();
    expect(clampRectToFrame({ x: 500, y: 20, width: 100, height: 60 }, frameSize)).toBeNull();
    expect(clampRectToFrame({ x: 10, y: 20, width: 0, height: 60 }, frameSize)).toBeNull();
    expect(clampRectToFrame({ x: 10, y: 20, width: 100, height: 60 }, { width: 0, height: 844 })).toBeNull();
  });

  it("裁片文件名带元素标签与标注序号，附件区能认出是哪一块", () => {
    const name = elementCropFileName(
      { label: '<button class="btn primary">', id: "browser-annotation-42" },
      new Date("2026-12-14T04:05:06"),
    );
    expect(name).toContain("browser-element-button-class-btn-primary-42");
    expect(name.endsWith(".webp")).toBe(true);
    expect(elementCropFileName({}, new Date("2026-12-14T04:05:06"))).toContain("browser-element-element");
  });
});

describe("合成图输出格式", () => {
  it("附件名是 webp、清单名换掉同一个后缀，质量固定 85", () => {
    const now = new Date("2026-12-13T19:37:12");
    // 名字里的后缀和 toBlob 的 mime 必须是同一种格式，否则模型侧按扩展名判断会错
    expect(browserPreviewImageName(now)).toBe("browser-preview-20261213-193712.webp");
    expect(annotationSidecarName(now)).toBe("browser-preview-20261213-193712-annotations.md");
    expect(ANNOTATION_IMAGE_QUALITY).toBe(0.85);
  });
});
