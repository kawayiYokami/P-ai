import { describe, expect, it } from "vitest";
import { isWholeLocalPathValue, splitLocalPathSegments } from "./tool-result-linkify";

describe("tool-result-linkify 本地路径切片", () => {
  it("whole 模式：整段值就是 Windows 绝对路径时整段成链接，反斜杠归一到正斜杠", () => {
    const segments = splitLocalPathSegments("C:\\Users\\hong\\note.md", { whole: true });
    expect(segments).toEqual([
      { type: "path", text: "C:\\Users\\hong\\note.md", path: "C:/Users/hong/note.md" },
    ]);
    expect(isWholeLocalPathValue("C:\\Users\\hong\\note.md")).toBe(true);
  });

  it("whole 模式：夹了别的内容就不是整条路径", () => {
    expect(isWholeLocalPathValue("see C:\\Users\\hong\\note.md")).toBe(false);
    expect(isWholeLocalPathValue("relative/path.txt")).toBe(false);
    expect(isWholeLocalPathValue("https://example.com/a")).toBe(false);
  });

  it("扫描模式：正文里的路径被切出来，句尾标点留给文本", () => {
    const segments = splitLocalPathSegments("已写入 C:/tmp/out.png，共 3 张。");
    expect(segments).toContainEqual({ type: "path", text: "C:/tmp/out.png", path: "C:/tmp/out.png" });
    expect(segments.map((segment) => segment.text).join("")).toBe("已写入 C:/tmp/out.png，共 3 张。");
  });

  it("JSON 转义双反斜杠同样归一", () => {
    expect(isWholeLocalPathValue("C:\\\\tmp\\\\a.txt")).toBe(true);
    const segments = splitLocalPathSegments("C:\\\\tmp\\\\a.txt", { whole: true });
    expect(segments[0]).toMatchObject({ type: "path", path: "C:/tmp/a.txt" });
  });

  it("{Assistant Space} 路径也算可打开", () => {
    const segments = splitLocalPathSegments("{Assistant Space}/skills/a.md", { whole: true });
    expect(segments[0]?.type).toBe("path");
  });
});
