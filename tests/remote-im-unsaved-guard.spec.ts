import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * 联系人草稿必须登记到未保存守卫上。
 *
 * 这条守的是「页面上明明显示着未保存的圆点，切走却一声不响」那种退化：
 * 判定函数在、保存按钮在，但没人往守卫里注册，切配置页时
 * `confirmLeaveIfDirty()` 查不到任何脏状态，草稿直接消失。
 */
const tabPath = resolve(
  process.cwd(),
  "src",
  "features",
  "config",
  "views",
  "config-tabs",
  "RemoteImTab.vue",
);

function readTabSource(): string {
  return readFileSync(tabPath, "utf8");
}

describe("RemoteImTab 未保存守卫", () => {
  it("registers the contact draft dirty checker", () => {
    const source = readTabSource();
    expect(source).toContain("registerDirtyChecker(");
    expect(source).toMatch(
      /registerDirtyChecker\([^)]*\{[\s\S]*?isDirty:\s*\(\)\s*=>\s*contactDraftDirty\.value/,
    );
  });

  it("asks before dropping the draft when leaving the page, list, channel or contact", () => {
    const source = readTabSource();
    // 三个离开点各自过一次守卫：切渠道、返回渠道列表、收起或换联系人
    const calls = source.match(/confirmLeaveIfDirty\(\)/g) || [];
    expect(calls.length).toBeGreaterThanOrEqual(3);
    expect(source).toContain("requestToggleContactSettings");
  });
});
