import type { PagePoint } from "./browser-preview-geometry";

/**
 * 一个还没提交的文字标注草稿。
 *
 * 带 `draftId` 是因为输入框会被复用：用户点了第二个位置时，旧的输入框先失焦触发
 * `confirm`，同时 `pointerdown` 已经把草稿换成了新落点。没有版本号时那句 body
 * 会落到**新**落点上，原来那份位置就丢了。
 */
export type BrowserTextDraft = {
  draftId: string;
  /** 页面坐标落点，落库时用它当文字锚点。 */
  point: PagePoint;
  /** stage 像素位置，只给输入框定位用。 */
  left: number;
  top: number;
};

/**
 * 输入框结算：只有「发起时那份草稿」才认。
 *
 * 返回 `null` 表示这次结算不成立——草稿已经被换掉（版本对不上）或者内容是空的。
 * 空串也不落库：一条看不见的标注在图上和清单里都没有意义。
 */
export function resolveTextDraftCommit(
  draft: BrowserTextDraft | null,
  payload: { draftId: string; text: string },
): { draft: BrowserTextDraft; text: string } | null {
  if (!draft) return null;
  if (!payload || payload.draftId !== draft.draftId) return null;
  const text = String(payload.text || "").trim();
  if (!text) return null;
  return { draft, text };
}
