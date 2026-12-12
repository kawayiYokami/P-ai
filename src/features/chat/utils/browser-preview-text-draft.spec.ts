import { describe, expect, it } from "vitest";
import { resolveTextDraftCommit } from "./browser-preview-text-draft";
import type { BrowserTextDraft } from "./browser-preview-text-draft";

/**
 * 只锁「这次结算认不认」这条判定。
 * 输入框被复用时的迟到 confirm 是这里要挡住的唯一场景，
 * 界面上的位置与焦点没法在 node 里测，归真机。
 */
describe("resolveTextDraftCommit", () => {
  function draft(id: string): BrowserTextDraft {
    return { draftId: id, point: { x: 10, y: 20 }, left: 10, top: 20 };
  }

  it("版本对不上时不结算，上一份的迟到 confirm 不会落到新落点上", () => {
    // 用户点了第二个位置：草稿已换成 draft-2，旧输入框这时候才发出 confirm
    const current = draft("draft-2");
    expect(resolveTextDraftCommit(current, { draftId: "draft-1", text: "第一次的字" })).toBeNull();
  });

  it("版本对得上才结算，内容取输入框里那份", () => {
    const current = draft("draft-2");
    const settled = resolveTextDraftCommit(current, { draftId: "draft-2", text: "  第二次  " });
    expect(settled?.text).toBe("第二次");
    expect(settled?.draft.point).toEqual({ x: 10, y: 20 });
  });

  it("草稿已没了或内容为空都不结算", () => {
    expect(resolveTextDraftCommit(null, { draftId: "draft-1", text: "x" })).toBeNull();
    expect(resolveTextDraftCommit(draft("draft-1"), { draftId: "draft-1", text: "   " })).toBeNull();
  });
});
