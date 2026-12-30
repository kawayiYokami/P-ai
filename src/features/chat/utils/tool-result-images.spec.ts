import { describe, expect, it } from "vitest";
import { extractToolResultImages } from "./tool-result-images";

describe("tool-result-images 工具结果内联图片提取", () => {
  it("JSON 里的 imageBase64 取成图，正文不再留 base64", () => {
    const raw = JSON.stringify({ ok: true, imageMime: "image/png", imageBase64: "QUJD" });
    const result = extractToolResultImages(raw);
    expect(result.images).toEqual([{ mime: "image/png", dataUrl: "data:image/png;base64,QUJD" }]);
    expect(result.text).not.toContain("QUJD");
    expect(result.text).toContain('"ok": true');
  });

  it("JSON 里的 {type:'image',data,mimeType} 也能认出来", () => {
    const raw = JSON.stringify({ type: "image", data: "QUJD", mimeType: "image/jpeg" });
    const result = extractToolResultImages(raw);
    expect(result.images).toEqual([{ mime: "image/jpeg", dataUrl: "data:image/jpeg;base64,QUJD" }]);
  });

  it("正文里直接出现的 data URL 被抽走，其他文字保留", () => {
    const result = extractToolResultImages("截图如下 data:image/png;base64,QUJD 结束");
    expect(result.images).toEqual([{ mime: "image/png", dataUrl: "data:image/png;base64,QUJD" }]);
    expect(result.text).toBe("截图如下  结束");
  });

  it("没有图片时原样返回文本", () => {
    const result = extractToolResultImages("done\nline2");
    expect(result.images).toEqual([]);
    expect(result.text).toBe("done\nline2");
  });
});
