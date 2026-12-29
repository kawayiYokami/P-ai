import { describe, expect, it } from "vitest";
import { buildSkillFileTreeRows } from "./skill-file-tree";
import type { SkillFileItem } from "../../../types/app";

function file(relativePath: string, sizeBytes = 10): SkillFileItem {
  const name = relativePath.split(/[\\/]/).pop() || relativePath;
  return { name, relativePath, sizeBytes };
}

describe("buildSkillFileTreeRows", () => {
  it("默认目录收起：根目录下的文件照出，目录只留自己一行，同层目录在前", () => {
    const rows = buildSkillFileTreeRows([
      file("src/uid.js"),
      file("data/bosses.json"),
      file("scripts/mhydps.js"),
      file("README.md"),
      file("src/api.js"),
    ]);

    expect(rows.map((row) => `${row.kind}:${row.depth}:${row.name}`)).toEqual([
      "dir:0:data",
      "dir:0:scripts",
      "dir:0:src",
      "file:0:README.md",
    ]);
    expect(rows.filter((row) => row.kind === "dir").every((row) => row.kind === "dir" && row.collapsed)).toBe(true);
  });

  it("展开的目录露出子行，同层目录在前、文件在后，都按名字排序", () => {
    const rows = buildSkillFileTreeRows(
      [
        file("src/uid.js"),
        file("data/bosses.json"),
        file("scripts/mhydps.js"),
        file("README.md"),
        file("src/api.js"),
      ],
      new Set(["data", "scripts", "src"]),
    );

    expect(rows.map((row) => `${row.kind}:${row.depth}:${row.name}`)).toEqual([
      "dir:0:data",
      "file:1:bosses.json",
      "dir:0:scripts",
      "file:1:mhydps.js",
      "dir:0:src",
      "file:1:api.js",
      "file:1:uid.js",
      "file:0:README.md",
    ]);
    expect(rows[0]).toMatchObject({ kind: "dir", collapsed: false, fileCount: 1 });
  });

  it("只展开列进集合的目录，其余仍收起，计数照旧带出来", () => {
    const files = [file("data/bosses.json"), file("data/characters.json"), file("src/api.js")];

    const rows = buildSkillFileTreeRows(files, new Set(["data"]));

    expect(rows.map((row) => row.name)).toEqual(["data", "bosses.json", "characters.json", "src"]);
    expect(rows[0]).toMatchObject({ kind: "dir", collapsed: false, fileCount: 2 });
    expect(rows[3]).toMatchObject({ kind: "dir", collapsed: true, fileCount: 1 });
  });

  it("嵌套目录：文件计数含子层，深度逐层递增，逐层展开才露出最深的文件", () => {
    const files = [file("src/nested/deep/run.js"), file("src/api.js")];

    const shallow = buildSkillFileTreeRows(files, new Set(["src"]));
    expect(shallow.map((row) => `${row.kind}:${row.depth}:${row.name}`)).toEqual([
      "dir:0:src",
      "dir:1:nested",
      "file:1:api.js",
    ]);

    const deep = buildSkillFileTreeRows(files, new Set(["src", "src/nested", "src/nested/deep"]));
    expect(deep.map((row) => `${row.kind}:${row.depth}:${row.name}`)).toEqual([
      "dir:0:src",
      "dir:1:nested",
      "dir:2:deep",
      "file:3:run.js",
      "file:1:api.js",
    ]);
    expect(deep[0]).toMatchObject({ key: "src", fileCount: 2 });
    expect(deep[1]).toMatchObject({ key: "src/nested", fileCount: 1 });
    expect(deep[2]).toMatchObject({ key: "src/nested/deep", fileCount: 1 });
  });

  it("反斜杠路径按同一份目录树归一，重复目录不会分成两棵", () => {
    const rows = buildSkillFileTreeRows([file("data\\a.json"), file("data/b.json")], new Set(["data"]));

    expect(rows.filter((row) => row.kind === "dir")).toHaveLength(1);
    expect(rows.map((row) => row.name)).toEqual(["data", "a.json", "b.json"]);
  });

  it("没有附加文件时返回空列表", () => {
    expect(buildSkillFileTreeRows([])).toEqual([]);
    expect(buildSkillFileTreeRows(undefined)).toEqual([]);
  });
});
