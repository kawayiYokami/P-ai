import { toStageBox } from "./browser-preview-geometry";
import { textAttachmentFile } from "../../../services/attachment-transfer";
import type { BrowserAnnotation } from "../composables/use-browser-annotations";
import {
  ANNOTATION_TEXT_FONT_PAGE_PX,
  annotationNumbering,
  groupAnnotations,
} from "../composables/use-browser-annotations";
import type { BrowserFrame } from "../composables/use-browser-preview";

/**
 * 把「截图 + 标注」合成一张 WEBP（有损 85），交给对话附件通道。
 * 图是给模型看的，不是给人存档的，无损没必要，体积还大。
 *
 * 两个口径：
 * - 画布按帧的**原生像素**出图（`canvas.width = frame.width`），不是按面板当前显示尺寸。
 *   面板可能只有 320px 宽，按显示尺寸出图会糊成一团；按原生尺寸出图，发给模型的是一张原图。
 * - 既然画布 = 帧像素，页面坐标在这一层就等比例 1:1，所以这里的比例恒为 1，
 *   **仍然走 `toStageBox`**（全仓唯一的换算入口），不在这个文件里另写一遍乘法。
 */

/**
 * 标注的固定色。这是一张独立图片，不跟随主题变量，所以写死一个在深浅页面上都看得清的颜色。
 * 叠加层也引用这个值：界面上的框与插进对话的图必须是同一个颜色，否则用户会以为标错了地方。
 */
export const BROWSER_ANNOTATION_COLOR = "#f59e0b";
const ANNOTATION_FILL = "rgba(245, 158, 11, 0.16)";
const BADGE_TEXT_COLOR = "#1f2937";
const TEXT_BACKGROUND = "rgba(255, 255, 255, 0.88)";

/** 线宽按图片宽度取，1280 宽的图不至于细成一条丝，390 宽的图也不至于糊死元素。 */
function strokeWidthFor(width: number): number {
  return Math.max(2, Math.round(width / 220));
}

function loadImage(dataUrl: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error("截图解码失败"));
    image.src = dataUrl;
  });
}

function drawBadge(
  ctx: CanvasRenderingContext2D,
  box: { left: number; top: number; width: number; height: number },
  order: number,
  radius: number,
): void {
  // 角标圆心落在框的左上角上，框贴边时往画布里挪回来一点，别被裁掉半个数字。
  const centerX = Math.min(Math.max(box.left, radius), ctx.canvas.width - radius);
  const centerY = Math.min(Math.max(box.top, radius), ctx.canvas.height - radius);
  ctx.beginPath();
  ctx.arc(centerX, centerY, radius, 0, Math.PI * 2);
  ctx.closePath();
  ctx.fillStyle = BROWSER_ANNOTATION_COLOR;
  ctx.fill();
  ctx.fillStyle = BADGE_TEXT_COLOR;
  ctx.font = `600 ${Math.round(radius * 1.15)}px system-ui, "Segoe UI", sans-serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(String(order), centerX, centerY + 0.5);
}

/**
 * 画一块文字标注。字号就是页面坐标字号（画布与帧 1:1，所以直接拿来用）。
 *
 * `\n` 手动切行：`fillText` 不会自动换行，靠 `measureText` 猜宽度再回填是另一件事，
 * 会把用户敲的换行弄丢。宽行不折，交给用户自己回车。
 */
function drawTextAnnotation(
  ctx: CanvasRenderingContext2D,
  item: BrowserAnnotation,
  origin: { left: number; top: number },
): void {
  const content = String(item.text ?? "");
  if (!content) return;
  const fontSize = Number(item.fontSize) || ANNOTATION_TEXT_FONT_PAGE_PX;
  const lineHeight = Math.round(fontSize * 1.35);
  const padding = Math.max(2, Math.round(fontSize * 0.25));
  const lines = content.split("\n");
  ctx.font = `600 ${fontSize}px system-ui, "Segoe UI", sans-serif`;
  ctx.textAlign = "left";
  ctx.textBaseline = "top";
  const widest = lines.reduce((max, line) => Math.max(max, ctx.measureText(line).width), 0);
  if (widest > 0) {
    ctx.fillStyle = TEXT_BACKGROUND;
    ctx.fillRect(
      origin.left - padding,
      origin.top - padding,
      widest + padding * 2,
      lines.length * lineHeight + padding * 2,
    );
  }
  ctx.fillStyle = BADGE_TEXT_COLOR;
  lines.forEach((line, index) => {
    ctx.fillText(line, origin.left, origin.top + index * lineHeight);
  });
}

/**
 * 按 shape 把标注画到画布上。抽成独立函数是为了能注入假 ctx 单测分支选择——
 * `composeAnnotatedImage` 要先解码图片，没有 DOM 的环境跑不了。
 *
 * 序号取自 [`annotationNumbering`]：和 sidecar 里的条目号是同一套，
 * 文字被并进某个形状时它就没有自己的序号，也就不画角标。
 */
export function drawAnnotationsOnContext(
  ctx: CanvasRenderingContext2D,
  annotations: BrowserAnnotation[],
): void {
  // 比例恒为 1：画布就是帧的原生像素，页面坐标到画布坐标是同一套数字。
  const scale = 1;
  const lineWidth = strokeWidthFor(ctx.canvas.width);
  const badgeRadius = Math.max(11, Math.round(ctx.canvas.width / 60));
  const inset = lineWidth / 2;
  const numbering = annotationNumbering(annotations);
  annotations.forEach((item) => {
    const box = toStageBox(item.rect, scale);
    const order = numbering[item.id] ?? 0;
    if (item.shape === "text") {
      drawTextAnnotation(ctx, item, { left: box.left, top: box.top });
      // 序号是图文之间唯一的映射键：没有数字，模型在清单里找不到它对应图上哪里。
      // 文字包围盒宽高都是 0，圆心会被钳到首字上，所以整个角标上移一个半径，
      // 让它贴着文字块顶边——与预览里 `translate(-50%, -100%)` 是同一种摆法。
      if (order > 0) {
        drawBadge(ctx, { left: box.left, top: box.top - badgeRadius, width: 0, height: 0 }, order, badgeRadius);
      }
      return;
    }
    if (box.width <= 0 || box.height <= 0) return;
    if (item.shape === "ellipse") {
      // 只描边不填充：填充会盖住被圈住的内容，而那正是用户想让人看的地方。
      ctx.strokeStyle = BROWSER_ANNOTATION_COLOR;
      ctx.lineWidth = lineWidth;
      ctx.beginPath();
      ctx.ellipse(
        box.left + box.width / 2,
        box.top + box.height / 2,
        Math.max(0, box.width / 2 - inset),
        Math.max(0, box.height / 2 - inset),
        0,
        0,
        Math.PI * 2,
      );
      ctx.stroke();
      if (order > 0) drawBadge(ctx, box, order, badgeRadius);
      return;
    }
    ctx.fillStyle = ANNOTATION_FILL;
    ctx.fillRect(box.left, box.top, box.width, box.height);
    ctx.strokeStyle = BROWSER_ANNOTATION_COLOR;
    ctx.lineWidth = lineWidth;
    // 半线宽内缩，避免线被框边缘裁掉一半。
    ctx.strokeRect(
      box.left + inset,
      box.top + inset,
      Math.max(0, box.width - lineWidth),
      Math.max(0, box.height - lineWidth),
    );
    if (order > 0) drawBadge(ctx, box, order, badgeRadius);
  });
}

/**
 * 合成一张带标注的图（WEBP 85）。没有标注时也照常出图（就是原图），
 * 由调用方决定允不允许「空标注插入」——这里不替它做产品判断。
 */
/** 合成图的有损质量：给模型看图，85 足够，别再往上抬。 */
export const ANNOTATION_IMAGE_QUALITY = 0.85;

export async function composeAnnotatedImage(
  frame: BrowserFrame,
  annotations: BrowserAnnotation[],
  fileName: string,
): Promise<File> {
  const image = await loadImage(frame.dataUrl);
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(frame.width);
  canvas.height = Math.round(frame.height);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("无法创建画布上下文");
  ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
  drawAnnotationsOnContext(ctx, annotations);

  const blob = await new Promise<Blob | null>((resolve) => {
    canvas.toBlob((value) => resolve(value), "image/webp", ANNOTATION_IMAGE_QUALITY);
  });
  if (!blob) throw new Error("导出图片失败");
  const name = String(fileName || "").trim() || "browser-preview.webp";
  return new File([blob], name, { type: "image/webp" });
}

/**
 * 插入对话要发的两张附件：一张画了标注的图，一份标注清单。
 *
 * 两张都从**同一份快照**生成。合成图要 `await toBlob`，这段窗口里底栏的撤销/清空
 * 仍然可点；如果清单在那之后再读一次实时数组，就会出现「图按旧编号、清单按新编号」，
 * 数字对不上。快照在进入这个函数时就拍好。
 */
export async function buildAnnotationAttachments(
  frame: BrowserFrame,
  annotations: BrowserAnnotation[],
  page: { url?: string; title?: string },
  now: Date = new Date(),
  deps: {
    composeImage?: typeof composeAnnotatedImage;
    buildSidecar?: typeof buildAnnotationSidecar;
  } = {},
): Promise<File[]> {
  const snapshot = [...annotations];
  const composeImage = deps.composeImage ?? composeAnnotatedImage;
  const buildSidecar = deps.buildSidecar ?? buildAnnotationSidecar;
  const image = await composeImage(frame, snapshot, browserPreviewImageName(now));
  const sidecar = buildSidecar(
    snapshot,
    page,
    { width: frame.width, height: frame.height },
    now,
  );
  return [image, sidecar];
}

/**
 * 把元素框与帧范围求交集：元素贴边或部分出界时只裁可见部分，整块在可视区外返回 null。
 *
 * 标注 rect 与帧同一坐标系（合成图已按 1:1 画框），所以这里仍走全仓唯一的
 * `toStageBox(rect, 1)` 换算再钳位，不另写一套坐标算法。返回 null 的调用方不许入一张空图。
 */
export function clampRectToFrame(
  rect: { x: number; y: number; width: number; height: number },
  frameSize: { width: number; height: number },
): { x: number; y: number; width: number; height: number } | null {
  const frameWidth = Number(frameSize?.width) || 0;
  const frameHeight = Number(frameSize?.height) || 0;
  if (frameWidth <= 0 || frameHeight <= 0) return null;
  const box = toStageBox(rect, 1);
  const left = Math.max(0, box.left);
  const top = Math.max(0, box.top);
  const right = Math.min(frameWidth, box.left + box.width);
  const bottom = Math.min(frameHeight, box.top + box.height);
  const width = right - left;
  const height = bottom - top;
  if (!(width > 0) || !(height > 0)) return null;
  return { x: left, y: top, width, height };
}

/** 裁片文件名带元素标签，方便用户在附件区认出是哪一块。 */
export function elementCropFileName(item: { label?: string; id?: string }, now: Date = new Date()): string {
  const slug = String(item.label || "")
    .replace(/[^a-zA-Z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40) || "element";
  const suffix = String(item.id || "").match(/(\d+)$/)?.[1] || "";
  const pad = (value: number) => String(value).padStart(2, "0");
  const stamp = `${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
  return `browser-element-${slug}${suffix ? `-${suffix}` : ""}-${stamp}.webp`;
}

/**
 * 从当前帧裁出一个元素那一块，生成一张独立附件图。
 *
 * 先把帧按原生尺寸铺满整画布（与合成图同一口径），再从那张画布里裁元素区域——
 * 图片自然尺寸可能与帧尺寸不一致，直接以原图坐标裁会把区域算偏。
 * 元素整块在可视区外（交集为空）返回 null，由调用方跳过、不入空图。
 */
export async function cropElementImage(
  frame: BrowserFrame,
  rect: { x: number; y: number; width: number; height: number },
  fileName: string,
): Promise<File | null> {
  const clipped = clampRectToFrame(rect, { width: frame.width, height: frame.height });
  if (!clipped) return null;
  const image = await loadImage(frame.dataUrl);
  const frameWidth = Math.max(1, Math.round(Number(frame.width) || 0));
  const frameHeight = Math.max(1, Math.round(Number(frame.height) || 0));
  const frameCanvas = document.createElement("canvas");
  frameCanvas.width = frameWidth;
  frameCanvas.height = frameHeight;
  const frameCtx = frameCanvas.getContext("2d");
  if (!frameCtx) throw new Error("无法创建画布上下文");
  frameCtx.drawImage(image, 0, 0, frameWidth, frameHeight);

  const width = Math.max(1, Math.round(clipped.width));
  const height = Math.max(1, Math.round(clipped.height));
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("无法创建画布上下文");
  ctx.drawImage(
    frameCanvas,
    Math.round(clipped.x),
    Math.round(clipped.y),
    width,
    height,
    0,
    0,
    width,
    height,
  );
  const blob = await new Promise<Blob | null>((resolve) => {
    canvas.toBlob((value) => resolve(value), "image/webp", ANNOTATION_IMAGE_QUALITY);
  });
  if (!blob) throw new Error("导出图片失败");
  const name = String(fileName || "").trim() || "browser-element.webp";
  return new File([blob], name, { type: "image/webp" });
}

/** `browser-preview-20261212-1530.webp` 这种名字，同一分钟内多次插入也不会撞成同一个。 */
export function browserPreviewImageName(now: Date = new Date()): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  const stamp = [
    now.getFullYear(),
    pad(now.getMonth() + 1),
    pad(now.getDate()),
    "-",
    pad(now.getHours()),
    pad(now.getMinutes()),
    pad(now.getSeconds()),
  ].join("");
  return `browser-preview-${stamp}.webp`;
}

function timestampText(now: Date): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return [
    now.getFullYear(),
    pad(now.getMonth() + 1),
    pad(now.getDate()),
  ].join("-") + " " + [pad(now.getHours()), pad(now.getMinutes()), pad(now.getSeconds())].join(":");
}

/** 伴随合成图的标注清单文件名。 */
export function annotationSidecarName(now: Date = new Date()): string {
  return browserPreviewImageName(now).replace(/\.webp$/, "-annotations.md");
}

/** 文字标注进清单时压成一行：清单是逐行读的，多行会把后续条目挤乱。 */
function flatText(text: string): string {
  return String(text || "").replace(/\r\n/g, "\n").replace(/\n/g, "\\n");
}

/** 清单里的形状名用中文，`shape=rect` 这种内部值不给人看。 */
const SHAPE_NAME: Record<BrowserAnnotation["shape"], string> = {
  element: "元素",
  rect: "矩形",
  ellipse: "椭圆",
  text: "文字",
};

/** 自由形状那一句：命中元素就报「中心命中」，没命中就直说，不说得像出了故障。 */
function describeShapeTarget(item: BrowserAnnotation): string {
  const uid = String(item.uid ?? "").trim();
  const label = String(item.label || "").trim();
  if (!uid) return "，未匹配到单个元素";
  const target = label || "元素";
  return `，中心命中 ${target}  uid=\`${uid}\``;
}

/**
 * 标注清单：合成图之外的第二个附件，只装文本。
 *
 * 为什么不在图上画 uid、也不改用户的输入框草稿：
 * - 图上画字要模型去「读图」，OCR 认错一个字符就会点错元素；
 * - 往输入框里塞文本会覆盖用户正在打的字。
 * 所以走同一条附件通道再发一个 `.md`，模型能直接读到 uid、位置与文字内容。
 *
 * 头部给三样它必须知道的东西：画面尺寸（否则 `x=1180` 读不出「在右边」）、
 * 编号与图上数字一一对应、以及「标注不等于改这里」这条口径——
 * 用户在某个位置写字可能只是想让模型看看，我们不许替他编意图。
 *
 * 内容是给模型看的，不做多语言。
 */
export function buildAnnotationSidecar(
  annotations: BrowserAnnotation[],
  page: { url?: string; title?: string },
  frameSize: { width: number; height: number },
  now: Date = new Date(),
): File {
  const groups = groupAnnotations(annotations);
  const lines: string[] = ["# 内置浏览器标注", ""];
  const url = String(page?.url ?? "").trim();
  const title = String(page?.title ?? "").trim();
  if (url) lines.push(`- 页面：${url}`);
  if (title) lines.push(`- 标题：${title}`);
  const frameWidth = Math.round(Number(frameSize?.width) || 0);
  const frameHeight = Math.round(Number(frameSize?.height) || 0);
  if (frameWidth > 0 && frameHeight > 0) {
    lines.push(`- 画面：${frameWidth}×${frameHeight}（页面逻辑坐标，左上角为原点）`);
  }
  lines.push(`- 时间：${timestampText(now)}`);
  lines.push("");
  lines.push(`同一条消息里的图（WEBP）画了 ${groups.length} 处标注，图上的数字与下面条目一一对应。`);
  lines.push("标注表达的是「这个位置上用户有话要说」，要做什么请看标注内容与图片本身。");
  lines.push("需要在 `browser_operate` 脚本里点回某个元素时用条目里的 uid：`click \"@uid\"`。");
  lines.push("");
  groups.forEach((group, index) => {
    const item = group.item;
    const rect = item.rect;
    const order = index + 1;
    if (item.shape === "text") {
      lines.push(`${order}. [文字] ${flatText(item.text || "")}`);
      lines.push(`   落点：x=${Math.round(rect.x)} y=${Math.round(rect.y)}`);
    } else if (item.shape === "element") {
      const uid = String(item.uid ?? "").trim();
      const label = String(item.label || item.outerHtml || "").trim();
      // 点选出来的元素一定存在，只是后端没把身份返回来。
      // 这里若写「未匹配到单个元素」，模型会以为用户框了一块空白区，按错误的方向去看图。
      const identity = uid ? `uid=\`${uid}\`` : "（未取到元素身份）";
      lines.push(`${order}. [元素] ${label ? `${label}  ${identity}` : identity}`.trimEnd());
      lines.push(`   位置：x=${Math.round(rect.x)} y=${Math.round(rect.y)} ${Math.round(rect.width)}×${Math.round(rect.height)}`);
    } else {
      const action = item.shape === "ellipse" ? "圈选区域" : "框选区域";
      lines.push(`${order}. [${SHAPE_NAME[item.shape]}] ${action}${describeShapeTarget(item)}`);
      lines.push(`   位置：x=${Math.round(rect.x)} y=${Math.round(rect.y)} ${Math.round(rect.width)}×${Math.round(rect.height)}`);
    }
    const note = String(group.note || "").trim();
    if (note) lines.push(`   用户标注：${flatText(note)}`);
  });
  return textAttachmentFile(annotationSidecarName(now), `${lines.join("\n")}\n`, "text/markdown");
}
