import { describe, expect, it } from "vitest";
import { searchConfigTabs } from "./config-search";

// 搜索引擎设置并入了供应商页的 header tab，不再有独立分页：命中要落在 api。
describe("设置页搜索索引", () => {
  it("中文搜「搜索」要能落到供应商页", () => {
    const tabs = searchConfigTabs("搜索", "zh-CN").map((item) => item.tab);
    expect(tabs).toContain("api");
  });

  it("英文搜 Search 要能落到供应商页", () => {
    const tabs = searchConfigTabs("Search", "en-US").map((item) => item.tab);
    expect(tabs).toContain("api");
  });

  it("按分页标题「搜索」也能落到供应商页", () => {
    const tabs = searchConfigTabs("搜索", "zh-CN").map((item) => item.tab);
    expect(tabs).toContain("api");
  });

  it("不再有独立的 searchEngines 分页", () => {
    const tabs = searchConfigTabs("搜索", "zh-CN").map((item) => item.tab);
    expect(tabs).not.toContain("searchEngines");
  });

  it("定时任务设置页已移除，不再出现在搜索索引中", () => {
    const tabs = searchConfigTabs("定时任务", "zh-CN").map((item) => item.tab);
    expect(tabs).not.toContain("timer");
  });

  it("独立用量统计页已移除，不再出现在搜索索引中", () => {
    const tabs = searchConfigTabs("用量统计", "zh-CN").map((item) => item.tab);
    expect(tabs).not.toContain("usage");
    expect(tabs).not.toContain("welcome");
  });

  it("导入导出、会话数据与储存管理各有独立搜索入口", () => {
    expect(searchConfigTabs("导入导出", "zh-CN").map((item) => item.tab)).toContain("importExport");
    expect(searchConfigTabs("会话数据", "zh-CN").map((item) => item.tab)).toContain("conversationData");
    expect(searchConfigTabs("储存管理", "zh-CN").map((item) => item.tab)).toContain("storage");
  });

  it("搜归档能落到会话数据页", () => {
    expect(searchConfigTabs("归档", "zh-CN").map((item) => item.tab)).toContain("conversationData");
  });
});
