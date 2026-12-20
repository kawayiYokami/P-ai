import { describe, expect, it } from "vitest";
import GIT_PANEL_SOURCE_RAW from "./components/GitPanel.vue?raw";
import GIT_SECTION_BAR_SOURCE_RAW from "./components/GitSectionBar.vue?raw";
import FILE_READER_APP_SOURCE_RAW from "../../apps/file-reader/FileReaderApp.vue?raw";
import SFC_SOURCE_RAW from "./components/FileReaderPanel.vue?raw";

const SFC_SOURCE: string = SFC_SOURCE_RAW;
const GIT_PANEL_SOURCE: string = GIT_PANEL_SOURCE_RAW;
const GIT_SECTION_BAR_SOURCE: string = GIT_SECTION_BAR_SOURCE_RAW;
const FILE_READER_APP_SOURCE: string = FILE_READER_APP_SOURCE_RAW;

describe("FileReaderPanel 右侧目录侧栏", () => {
  it("不用悬停展开或收起，只由按钮切换", () => {
    expect(SFC_SOURCE).not.toContain("handleDirectoryTreeAsidePointerEnter");
    expect(SFC_SOURCE).not.toContain("handleDirectoryTreeAsidePointerLeave");
    expect(SFC_SOURCE).not.toContain("handleDirectoryTreeKeepZonePointerEnter");
    expect(SFC_SOURCE).not.toContain("handleDirectoryTreeKeepZonePointerLeave");
    expect(SFC_SOURCE).not.toContain("startDirectoryTreeHoverLeaveWatch");
    expect(SFC_SOURCE).not.toContain("FILE_READER_DIRECTORY_TREE_RAIL_WIDTH");
    expect(SFC_SOURCE).not.toContain("t('fileReader.collapseDirectory')");
  });

  it("默认收起且不占宽度，展开默认宽度等于最小宽度", () => {
    expect(SFC_SOURCE).toContain("const directoryTreeCollapsed = ref(true);");
    expect(SFC_SOURCE).toContain('v-if="directoryTreeRoot"');
    expect(SFC_SOURCE).toContain('v-show="!directoryTreeRailCollapsed"');
    expect(SFC_SOURCE).toContain(
      "const FILE_READER_DIRECTORY_TREE_DEFAULT_WIDTH = FILE_READER_DIRECTORY_TREE_MIN_WIDTH;",
    );
  });

  it("会话与文档窗口都记住目录侧栏的展开状态", () => {
    expect(SFC_SOURCE).toContain("directoryTreeOpen: isDirectoryTreeOpen.value");
    expect(SFC_SOURCE).toContain("directoryTreeCollapsed.value = state.directoryTreeOpen !== true;");
    expect(SFC_SOURCE).toContain(
      "[tabs, activePath, directoryRootPath, asideMode, directoryTreeCollapsed]",
    );
    expect(FILE_READER_APP_SOURCE).toContain("directoryTreeOpen: panel.isDirectoryTreeOpen");
    expect(FILE_READER_APP_SOURCE).toContain(
      "panel.setDirectoryTreeOpen(state.directoryTreeOpen === true);",
    );
    expect(FILE_READER_APP_SOURCE).toContain("persistFileReaderSession();");
    expect(FILE_READER_APP_SOURCE).toContain("const sessionRestored = ref(false);");
    expect(SFC_SOURCE).toContain(
      'const isFilesPanelOpen = computed(() => !!directoryRootPath.value && asideMode.value === "files" && !directoryTreeRailCollapsed.value);',
    );
  });

  it("窄屏覆盖模式下可关闭目录侧栏，且 320px 主动宽度不会被重复迁移", () => {
    expect(SFC_SOURCE.split("if (directoryTreeFullscreen.value) {").length - 1).toBe(2);
    expect(SFC_SOURCE).toContain("directoryTreeWidthVersion: 2");
    expect(SFC_SOURCE).toContain("state.directoryTreeWidthVersion !== 2");
  });

  it("展开时侧栏与正文之间有常驻分割线，文本正文使用 base-200 背景", () => {
    expect(SFC_SOURCE).toContain(
      "directoryOnly || directoryTreeFullscreen ? 'w-full' : 'border-l border-base-300'",
    );
    expect(SFC_SOURCE).toContain(
      'class="flex min-h-0 flex-1 flex-col overflow-hidden bg-base-200"',
    );
    expect(SFC_SOURCE).toContain("background: var(--color-base-200);");
    expect(SFC_SOURCE).not.toContain("color-mix(in srgb, var(--color-base-200) 60%, var(--color-base-100))");
  });

  it("目录侧栏与 Git 面板使用实色 base-200，不叠加半透明底色", () => {
    expect(SFC_SOURCE).toContain(
      'class="file-reader-aside-panel flex shrink-0 flex-col bg-base-200"',
    );
    expect(SFC_SOURCE).not.toContain("bg-base-200/35");
    expect(GIT_PANEL_SOURCE).toContain(
      'class="flex h-full min-h-0 w-full flex-col bg-base-200 text-base-content"',
    );
    expect(GIT_PANEL_SOURCE).not.toContain("bg-base-200/35");
    expect(GIT_PANEL_SOURCE).not.toContain("bg-base-200/50");
    expect(GIT_SECTION_BAR_SOURCE).not.toContain("bg-base-200/35");
    expect(GIT_SECTION_BAR_SOURCE).toContain("bg-base-200");
  });
});
