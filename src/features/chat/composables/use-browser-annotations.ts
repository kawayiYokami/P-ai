import { computed, ref } from "vue";
import type { PageRect } from "../utils/browser-preview-geometry";
import type { BrowserElementDetails } from "../utils/browser-element-info";
import type { BrowserPickedElement } from "./use-browser-preview";

/**
 * 面板上的标注：元素框、矩形、椭圆、文字四种，都只是「页面上的这个位置」。
 *
 * 四条口径（方案里定过的，未经讨论不许改）：
 * - 只存页面逻辑坐标，不存屏幕像素。面板宽度随便变，标注跟图一起等比走。
 * - 不持久化。标注指向「这一帧上的这个位置」，页面一变坐标就是错的，
 *   存盘等于存一堆过期坐标。要长期留下的是合成到对话里的那张图。
 * - 按会话分桶，切会话换桶、换档清空。同一会话切回来还在，进程退出即丢。
 * - 标注的序号就是数组顺序 +1，界面角标、插入的图、清单三处共用同一套。
 */

export type BrowserAnnotationShape = "element" | "rect" | "ellipse" | "text";

/** 画出来的那种（不含「点元素」）：只有这几种能从拖拽或落点产生。 */
export type BrowserDrawnShape = Exclude<BrowserAnnotationShape, "element">;

/**
 * 拖出来的形状小于这个尺寸就当没画。
 * 单位是页面像素：phone 档帧宽 402、desktop 档 1512，用屏幕像素会让两档手感差三倍。
 */
export const MIN_SHAPE_PAGE_PX = 4;

/** 文字标注的字号，页面像素。与合成 PNG 的画布坐标 1:1，合成时不再换算。 */
export const ANNOTATION_TEXT_FONT_PAGE_PX = 16;

export type BrowserAnnotation = {
  id: string;
  shape: BrowserAnnotationShape;
  /** 所有形状的统一包围盒；文字用它左上角当落点，宽高为 0。 */
  rect: PageRect;
  /** 仅 shape === "text"。 */
  text?: string;
  /** 仅 shape === "text"，页面像素字号。 */
  fontSize?: number;
  /** 元素摘要（`<button class="btn">` 这种），只做提示与悬停标题用。 */
  label: string;
  /** 被选中元素的开标签原文，可能带后端给的空串。 */
  outerHtml: string;
  /**
   * a11y 快照里的 uid；后端没给时是空串。
   * 有它，模型后续能在 browser_operate 脚本里用 `click "@uid"` 点回同一个元素，不用猜选择器。
   */
  uid: string;
  /**
   * 仅 shape === "element"，后端 `pick_element` 附带的元素详情（标签/路径/关键样式/兄弟元素）。
   * 后端未交付时缺省 undefined，自动附加的 md 靠 label/rect/outerHtml 兜底；旧标注不受影响。
   */
  details?: BrowserElementDetails | null;
};

/** 空桶共用一份冻结数组，避免每次 computed 求值都造新数组导致下游重渲染。 */
const EMPTY_ANNOTATIONS: BrowserAnnotation[] = Object.freeze([]) as unknown as BrowserAnnotation[];

let annotationSeed = 0;

function nextAnnotationId(): string {
  annotationSeed += 1;
  return `browser-annotation-${annotationSeed}`;
}

/**
 * 把元素原文压成一行能看懂的摘要：只取开标签，空白折叠，超长截断。
 * 不做语义解析——这里只是个悬停提示，猜错标签名比截断更误导。
 */
export function describePickedElement(outerHtml: string): string {
  const compact = String(outerHtml || "").replace(/\s+/g, " ").trim();
  if (!compact) return "";
  const tagEnd = compact.indexOf(">");
  const head = tagEnd >= 0 ? compact.slice(0, tagEnd + 1) : compact;
  return head.length > 64 ? `${head.slice(0, 63)}…` : head;
}

/** 文字标注的摘要：压成一行，超长截断。 */
function describeTextAnnotation(text: string): string {
  const compact = String(text || "").replace(/\s+/g, " ").trim();
  return compact.length > 64 ? `${compact.slice(0, 63)}…` : compact;
}

/**
 * 清单与图上共用的一份编号视图：一条标注 = 一个条目 = 一个序号。
 *
 * `note` 是挂在这一条上的文字说明：用户先画圈、再在圈里打字时，
 * 那串字是在解释这个圈，不是另一件独立的事。分开成两条要模型自己去猜两者的关系，
 * 而且序号会多出一格，图和文本就对不上了。
 */
export type AnnotationGroup = { item: BrowserAnnotation; note?: string };

/** 点是否落在矩形内（含边界）。自由形状与文字都用包围盒判，不再区分椭圆。 */
function rectContainsPoint(rect: PageRect, point: { x: number; y: number }): boolean {
  const left = Number(rect?.x) || 0;
  const top = Number(rect?.y) || 0;
  const width = Number(rect?.width) || 0;
  const height = Number(rect?.height) || 0;
  return point.x >= left && point.x <= left + width && point.y >= top && point.y <= top + height;
}

/**
 * 把标注整理成「条目 + 说明」。
 *
 * 文字落点在某个非文字标注的包围盒内，就挂成它的说明，不再单独成条；
 * 落在所有形状外才独立成条（用户就是在那个位置写字，没说圈了什么）。
 * 同一形状内有多条文字时按先后顺序拼接，不丢任何一条。
 */
export function groupAnnotations(annotations: BrowserAnnotation[]): AnnotationGroup[] {
  const groups: AnnotationGroup[] = [];
  const texts: BrowserAnnotation[] = [];
  for (const item of annotations) {
    if (item.shape === "text") {
      texts.push(item);
      continue;
    }
    groups.push({ item });
  }
  for (const item of texts) {
    const host = groups.find((group) => rectContainsPoint(group.item.rect, item.rect));
    if (!host) {
      groups.push({ item });
      continue;
    }
    const content = String(item.text || "").trim();
    if (!content) continue;
    host.note = host.note ? `${host.note}\n${content}` : content;
  }
  return groups;
}

/**
 * 标注 id → 序号（从 1 起）。只有出现在清单里的条目才有序号；
 * 挂成别人说明的文字没有自己的序号，图上也就不画它的角标。
 */
export function annotationNumbering(annotations: BrowserAnnotation[]): Record<string, number> {
  const numbering: Record<string, number> = {};
  groupAnnotations(annotations).forEach((group, index) => {
    numbering[group.item.id] = index + 1;
  });
  return numbering;
}

/**
 * 「同一个元素」判重：再次点击同一个元素 = 反选，不再新增第二条。
 *
 * 口径顺序：两边都有 uid 时只认 uid（元素挪了位仍是同一个）；
 * 任一边没有 uid 时退回「rect 与 shape 完全相等」——uid 都有还不一样的两个元素
 * 就算框重叠也不合并，宁可多留一条，也不把两个元素当成一个反选掉。
 */
export type PickedElementIdentity = {
  uid?: string | null;
  rect: PageRect;
  shape?: BrowserAnnotationShape;
};

function rectExactlyEqual(a: PageRect, b: PageRect): boolean {
  return (
    Number(a?.x) === Number(b?.x)
    && Number(a?.y) === Number(b?.y)
    && Number(a?.width) === Number(b?.width)
    && Number(a?.height) === Number(b?.height)
  );
}

export function isSamePickedElement(existing: BrowserAnnotation, candidate: PickedElementIdentity): boolean {
  if (existing.shape !== "element") return false;
  if (candidate.shape && candidate.shape !== "element") return false;
  const existingUid = String(existing.uid ?? "").trim();
  const candidateUid = String(candidate.uid ?? "").trim();
  if (existingUid && candidateUid) return existingUid === candidateUid;
  return rectExactlyEqual(existing.rect, candidate.rect);
}

/** 在已选标注里找同一个人元素；找不到返回 null，调用方按「新增」处理。 */
export function findSamePickedAnnotation(
  annotations: BrowserAnnotation[],
  candidate: PickedElementIdentity,
): BrowserAnnotation | null {
  return annotations.find((item) => isSamePickedElement(item, candidate)) ?? null;
}

/**
 * 附件键同步的差集：上一轮还在附件区、这一轮不在了的键，对应的标注要一并移除。
 *
 * 只认「曾经出现过」的键——首次挂载、或入队失败从未进过附件区的键都不在 prev 里，
 * 不会被误删。返回的是当前桶里还存在的标注 id（切会话后旧桶的标注不在这里，不误伤）。
 */
export function annotationIdsRemovedByMissingSourceKeys(
  annotations: BrowserAnnotation[],
  previousKeys: readonly string[] | null | undefined,
  nextKeys: readonly string[] | null | undefined,
): string[] {
  if (!previousKeys) return [];
  const nextSet = new Set((nextKeys ?? []).map((key) => String(key || "").trim()).filter(Boolean));
  const previousSet = new Set(previousKeys.map((key) => String(key || "").trim()).filter(Boolean));
  return annotations
    .filter((item) => previousSet.has(item.id) && !nextSet.has(item.id))
    .map((item) => item.id);
}

export function useBrowserAnnotations() {
  /** conversationId → 标注数组。切会话只换下标，不清别人的桶。 */
  const buckets = ref<Record<string, BrowserAnnotation[]>>({});
  const conversationId = ref("");
  /** 画面内容变过（帧变了但尺寸没变），标注可能已经对不上页面了。 */
  const possiblyStale = ref(false);

  const annotations = computed<BrowserAnnotation[]>(
    () => buckets.value[conversationId.value] ?? EMPTY_ANNOTATIONS,
  );
  const annotationCount = computed(() => annotations.value.length);
  const canInsert = computed(() => annotationCount.value > 0);

  function bucketOf(id: string): BrowserAnnotation[] {
    const key = String(id || "");
    if (!buckets.value[key]) {
      buckets.value[key] = [];
    }
    return buckets.value[key];
  }

  /** 切会话：换桶。旧会话的标注留在内存里，切回来还在。 */
  function setConversation(id: string): void {
    const key = String(id || "");
    if (key === conversationId.value) return;
    conversationId.value = key;
    possiblyStale.value = false;
  }

  /** 选中一个元素 → 存一条元素框。宽高为 0（点到不可见元素）时不存。 */
  function addPickedElement(picked: BrowserPickedElement | null): BrowserAnnotation | null {
    if (!picked || !picked.rect) return null;
    const rect = picked.rect;
    if (!(rect.width > 0) || !(rect.height > 0)) return null;
    const item: BrowserAnnotation = {
      id: nextAnnotationId(),
      shape: "element",
      rect: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
      label: describePickedElement(picked.outerHtml),
      outerHtml: String(picked.outerHtml || ""),
      uid: String(picked.uid ?? "").trim(),
    };
    // 后端给了详情才存；没给（null/undefined）保持字段缺省，旧数据与 md 兜底路径都不受影响。
    if (picked.details) item.details = picked.details;
    bucketOf(conversationId.value).push(item);
    return item;
  }

  /**
   * 拖出来/点出来的一条标注。
   *
   * - `rect` / `ellipse`：任一边小于 [`MIN_SHAPE_PAGE_PX`] 都不入库（当手抖，不当画了一条线）。
   * - `text`：只有落点，矩形宽高为 0；空串不入库。
   */
  function addShape(
    shape: BrowserDrawnShape,
    rect: PageRect,
    text = "",
  ): BrowserAnnotation | null {
    const x = Number(rect?.x) || 0;
    const y = Number(rect?.y) || 0;
    if (shape === "text") {
      const content = String(text || "").replace(/\r\n/g, "\n").trim();
      if (!content) return null;
      const item: BrowserAnnotation = {
        id: nextAnnotationId(),
        shape: "text",
        rect: { x, y, width: 0, height: 0 },
        text: content,
        fontSize: ANNOTATION_TEXT_FONT_PAGE_PX,
        label: describeTextAnnotation(content),
        outerHtml: "",
        uid: "",
      };
      bucketOf(conversationId.value).push(item);
      return item;
    }
    const width = Math.abs(Number(rect?.width) || 0);
    const height = Math.abs(Number(rect?.height) || 0);
    if (width < MIN_SHAPE_PAGE_PX || height < MIN_SHAPE_PAGE_PX) return null;
    const item: BrowserAnnotation = {
      id: nextAnnotationId(),
      shape,
      rect: { x, y, width, height },
      label: "",
      outerHtml: "",
      uid: "",
    };
    bucketOf(conversationId.value).push(item);
    return item;
  }

  /**
   * 给一条已经落库的标注补元素身份。
   *
   * 拖框松手的当下先落库、先让用户看见框，身份是之后由包围盒中心点问后端拿到的，
   * 拿不到就保持空——为了拿到 uid 而卡住用户下一笔，代价比少一条 uid 大得多。
   */
  function updateAnnotationTarget(
    id: string,
    target: { uid?: string | null; label?: string; outerHtml?: string; details?: BrowserElementDetails | null },
  ): void {
    const list = bucketOf(conversationId.value);
    const item = list.find((entry) => entry.id === id);
    if (!item) return;
    const uid = String(target.uid ?? "").trim();
    if (uid) item.uid = uid;
    if (typeof target.outerHtml === "string") item.outerHtml = target.outerHtml;
    if (typeof target.label === "string" && target.label) item.label = target.label;
    if (target.details) item.details = target.details;
  }

  function removeAnnotation(id: string): void {
    const list = bucketOf(conversationId.value);
    const index = list.findIndex((item) => item.id === id);
    if (index >= 0) list.splice(index, 1);
    if (list.length === 0) possiblyStale.value = false;
  }

  /** 手动清除，以及换档时整套清掉（页面坐标换了，旧框全部失效）。 */
  function clearAnnotations(): void {
    const key = conversationId.value;
    if (!buckets.value[key]) return;
    buckets.value[key].length = 0;
    possiblyStale.value = false;
  }

  /** 帧内容变了：不清空、不重算，只标一下「可能已失效」，让用户自己看着办。 */
  function markPossiblyStale(): void {
    if (annotationCount.value > 0) possiblyStale.value = true;
  }

  return {
    annotations,
    annotationCount,
    canInsert,
    possiblyStale,
    setConversation,
    addPickedElement,
    addShape,
    updateAnnotationTarget,
    removeAnnotation,
    clearAnnotations,
    markPossiblyStale,
  };
}
