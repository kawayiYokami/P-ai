import { describe, expect, it } from "vitest";
import {
  annotationIdsRemovedByMissingSourceKeys,
  findSamePickedAnnotation,
  isSamePickedElement,
  useBrowserAnnotations,
  MIN_SHAPE_PAGE_PX,
} from "./use-browser-annotations";

/**
 * 只锁「什么样的手势该产出标注」这条判定，不锁界面。
 * 阈值用页面像素，所以这里写的数字在不同档位下含义一致。
 */
function storeWithConversation(id: string) {
  const store = useBrowserAnnotations();
  store.setConversation(id);
  return store;
}

function pickedFixture(nodeId: number, uid: string) {
  return {
    nodeId,
    uid,
    outerHtml: "<button>块</button>",
    truncated: false,
    rect: { x: nodeId * 100, y: 20, width: 80, height: 30 },
  };
}

describe("use-browser-annotations", () => {
  it("拖出来的形状小于 4 页面像素不入库", () => {
    const store = useBrowserAnnotations();
    store.setConversation("shape-threshold");
    // 反例：一边不够就是一条线，不是框
    expect(store.addShape("rect", { x: 10, y: 10, width: MIN_SHAPE_PAGE_PX - 0.5, height: 60 })).toBeNull();
    expect(store.addShape("ellipse", { x: 10, y: 10, width: 60, height: MIN_SHAPE_PAGE_PX - 0.5 })).toBeNull();
    expect(store.annotationCount.value).toBe(0);
    // 正例：刚好到阈值就收下
    expect(store.addShape("rect", { x: 10, y: 10, width: MIN_SHAPE_PAGE_PX, height: MIN_SHAPE_PAGE_PX })).not.toBeNull();
    expect(store.annotationCount.value).toBe(1);
  });

  it("画出来的那条标 shape 与包围盒，没有元素摘要", () => {
    const store = useBrowserAnnotations();
    store.setConversation("shape-model");
    const item = store.addShape("ellipse", { x: 12, y: 34, width: 40, height: 60 });
    expect(item).not.toBeNull();
    expect(item?.shape).toBe("ellipse");
    expect(item?.rect).toEqual({ x: 12, y: 34, width: 40, height: 60 });
    expect(item?.uid).toBe("");
  });

  it("再次点到同一个元素判重命中：同 uid 只认 uid，后端没给 uid 时退回 rect+shape 全等", () => {
    const store = storeWithConversation("pick-dedupe");
    const first = store.addPickedElement({
      nodeId: 1,
      uid: "e-42",
      outerHtml: "<button>保存</button>",
      truncated: false,
      rect: { x: 10, y: 20, width: 80, height: 30 },
    });
    expect(first).not.toBeNull();

    // 同 uid、框挪了位：仍是同一个元素（反选命中）
    expect(findSamePickedAnnotation(store.annotations.value, {
      uid: "e-42",
      rect: { x: 12, y: 24, width: 80, height: 30 },
    })?.id).toBe(first!.id);

    // uid 不同：框重叠也不是同一个，不误合并
    expect(findSamePickedAnnotation(store.annotations.value, {
      uid: "e-99",
      rect: { x: 10, y: 20, width: 80, height: 30 },
    })).toBeNull();

    // 后端没给 uid 时：rect 与 shape 全等才算同一个
    const noUid = store.addPickedElement({
      nodeId: 2,
      uid: "",
      outerHtml: "<a>链接</a>",
      truncated: false,
      rect: { x: 100, y: 20, width: 50, height: 20 },
    });
    expect(noUid).not.toBeNull();
    expect(isSamePickedElement(noUid!, {
      uid: "",
      rect: { x: 100, y: 20, width: 50, height: 20 },
    })).toBe(true);
    expect(isSamePickedElement(noUid!, {
      uid: "",
      rect: { x: 101, y: 20, width: 50, height: 20 },
    })).toBe(false);

    // 手画的矩形框不参与元素判重：同 rect 也不命中
    const drawn = store.addShape("rect", { x: 10, y: 20, width: 80, height: 30 });
    expect(isSamePickedElement(drawn!, {
      uid: "e-42",
      rect: { x: 10, y: 20, width: 80, height: 30 },
    })).toBe(false);
  });

  it("点选元素把后端 details 存进标注：给了就存，没给保持 undefined，补身份路径也能带上", () => {
    const store = storeWithConversation("pick-details");
    const details = {
      tag: "input",
      id: "t1",
      classes: ["a"],
      path: "div.card > input#t1",
      styles: [["width", "184px"]] as [string, string][],
      siblings: ["input#t2"],
    };
    const withDetails = store.addPickedElement({ ...pickedFixture(1, "e-1"), details });
    expect(withDetails?.details).toEqual(details);

    const without = store.addPickedElement(pickedFixture(2, "e-2"));
    expect(without?.details).toBeUndefined();

    const drawn = store.addShape("rect", { x: 200, y: 20, width: 80, height: 30 });
    store.updateAnnotationTarget(drawn!.id, { uid: "e-3", details });
    expect(store.annotations.value.find((item) => item.id === drawn!.id)?.details).toEqual(details);
  });

  it("附件键消失 → 对应标注要移除：只认上一轮出现过的键，没出现过的绝不误删", () => {
    const store = storeWithConversation("pick-sync-keys");
    const a = store.addPickedElement(pickedFixture(1, "e-1"));
    const b = store.addPickedElement(pickedFixture(2, "e-2"));
    expect(a && b).toBeTruthy();

    // a 被删了：只返回 a
    expect(annotationIdsRemovedByMissingSourceKeys(store.annotations.value, [a!.id, b!.id], [b!.id]))
      .toEqual([a!.id]);
    // 首轮没有 prev：整体当「还不知道」，什么都不删（入队失败从未进附件区的键走这条）
    expect(annotationIdsRemovedByMissingSourceKeys(store.annotations.value, null, [])).toEqual([]);
    // 全部附件清空：prev 里的全删
    expect(annotationIdsRemovedByMissingSourceKeys(store.annotations.value, [a!.id, b!.id], []))
      .toEqual([a!.id, b!.id]);
  });

  it("文字标注只存落点与字号，空串不入库", () => {
    const store = useBrowserAnnotations();
    store.setConversation("shape-text");
    expect(store.addShape("text", { x: 0, y: 0, width: 0, height: 0 }, "   ")).toBeNull();
    const item = store.addShape("text", { x: 100, y: 200, width: 0, height: 0 }, "这里点了没反应");
    expect(item).not.toBeNull();
    expect(item?.shape).toBe("text");
    expect(item?.text).toBe("这里点了没反应");
    expect(item?.rect).toEqual({ x: 100, y: 200, width: 0, height: 0 });
    expect(item?.fontSize).toBeGreaterThan(0);
  });
});
