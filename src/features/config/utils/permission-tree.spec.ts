import { describe, expect, it } from "vitest";
import { buildBuiltinToolGroups } from "./permission-tree";

describe("buildBuiltinToolGroups", () => {
  it("把 code_execution 归到独立的「代码执行」组", () => {
    const groups = buildBuiltinToolGroups(
      [
        { name: "read", description: "读取文件" },
        { name: "code_execution", description: "执行 Python 脚本" },
      ],
      () => true,
      (groupKey) =>
        ({
          files: "文件",
          codeExecution: "代码执行",
          other: "其他",
        })[groupKey] ?? groupKey,
    );

    const codeExecutionGroup = groups.find((group) => group.key === "codeExecution");
    expect(codeExecutionGroup).toBeTruthy();
    expect(codeExecutionGroup?.label).toBe("代码执行");
    expect(codeExecutionGroup?.leaves.map((leaf) => leaf.name)).toEqual(["code_execution"]);

    const otherGroup = groups.find((group) => group.key === "other");
    expect(otherGroup).toBeUndefined();
  });
});
