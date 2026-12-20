import { describe, expect, it } from "vitest";
import GIT_PANEL_SOURCE_RAW from "./components/GitPanel.vue?raw";
import GIT_SECTION_BAR_SOURCE_RAW from "./components/GitSectionBar.vue?raw";

const GIT_PANEL_SOURCE: string = GIT_PANEL_SOURCE_RAW;
const GIT_SECTION_BAR_SOURCE: string = GIT_SECTION_BAR_SOURCE_RAW;

describe("GitPanel 提交操作", () => {
  it("修正上次提交收在提交下拉菜单里，不再和提交按钮并排占位", () => {
    expect(GIT_PANEL_SOURCE).toContain('v-if="commitMenuOpen"');
    expect(GIT_PANEL_SOURCE).toContain('@click.stop="toggleCommitMenu"');
    expect(GIT_PANEL_SOURCE).toContain('@click.stop="runAmendCommit"');
    expect(GIT_PANEL_SOURCE).toContain(
      'class="btn btn-primary btn-xs join-item w-9 border-l border-primary-content/20"',
    );
    expect(GIT_PANEL_SOURCE).not.toContain('w-[20%] border-base-300 bg-base-100');
  });

  it("提交页的刷新、同步、拉取、推送收进单个下拉菜单", () => {
    expect(GIT_PANEL_SOURCE).toContain('v-if="gitActionMenuOpen"');
    expect(GIT_PANEL_SOURCE).toContain('v-for="item in gitActionMenuItems"');
    expect(GIT_PANEL_SOURCE).toContain('@click.stop="toggleGitActionMenu"');
    expect(GIT_PANEL_SOURCE).toContain('@click.stop="runGitActionMenuItem(item.key)"');
    expect(GIT_PANEL_SOURCE).not.toContain('@click="refreshHistory"');
    expect(GIT_PANEL_SOURCE).not.toContain('@click="runSync"');
    expect(GIT_PANEL_SOURCE).not.toContain('@click="runPull"');
    expect(GIT_PANEL_SOURCE).not.toContain('@click="runPush"');
  });

  it("Git 标题栏操作区不换行，空间不足时裁剪分支名", () => {
    expect(GIT_SECTION_BAR_SOURCE).not.toContain("flex-wrap");
    expect(GIT_SECTION_BAR_SOURCE).toContain(
      'class="flex min-w-0 flex-nowrap items-center gap-1" @click.stop',
    );
    expect(GIT_PANEL_SOURCE).toContain("min-w-0 flex-1 items-center gap-1 overflow-hidden");
    expect(GIT_PANEL_SOURCE).toContain("min-w-0 max-w-28 truncate");
  });
});
