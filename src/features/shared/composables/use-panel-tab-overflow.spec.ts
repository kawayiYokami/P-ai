import { describe, expect, it } from "vitest";
import { ref } from "vue";
import { usePanelTabOverflow } from "./use-panel-tab-overflow";
import type { PanelTabStripItem } from "../components/panel-tab-strip.types";

function mockTab(key: string, label = `Tab ${key}`): PanelTabStripItem {
  return { key, label };
}

describe("usePanelTabOverflow", () => {
  it("shows all tabs when width is sufficient", () => {
    const tabs = ref([mockTab("1"), mockTab("2"), mockTab("3")]);
    const activeKey = ref("1");
    const containerWidth = ref(500);

    const { visibleTabs, overflowTabs, hasOverflow } = usePanelTabOverflow({
      tabs,
      activeKey,
      containerWidth,
      minTabWidth: 100,
      overflowButtonWidth: 36,
      gap: 4,
    });

    expect(hasOverflow.value).toBe(false);
    expect(visibleTabs.value.map((t: PanelTabStripItem) => t.key)).toEqual(["1", "2", "3"]);
    expect(overflowTabs.value).toEqual([]);
  });

  it("splits tabs into visible and overflow when width is constrained", () => {
    const tabs = ref([mockTab("1"), mockTab("2"), mockTab("3"), mockTab("4")]);
    const activeKey = ref("1");
    // 250px 可用: 250 - 36 - 4 = 210px -> 210 / (100 + 4) = 2 个
    const containerWidth = ref(250);

    const { visibleTabs, overflowTabs, hasOverflow } = usePanelTabOverflow({
      tabs,
      activeKey,
      containerWidth,
      minTabWidth: 100,
      overflowButtonWidth: 36,
      gap: 4,
    });

    expect(hasOverflow.value).toBe(true);
    expect(visibleTabs.value.map((t: PanelTabStripItem) => t.key)).toEqual(["1", "2"]);
    expect(overflowTabs.value.map((t: PanelTabStripItem) => t.key)).toEqual(["3", "4"]);
  });

  it("keeps active tab visible even if it is positioned later in the list", () => {
    const tabs = ref([mockTab("1"), mockTab("2"), mockTab("3"), mockTab("4")]);
    const activeKey = ref("4"); // 激活第 4 项
    const containerWidth = ref(250); // 能容纳 2 个

    const { visibleTabs, overflowTabs, hasOverflow } = usePanelTabOverflow({
      tabs,
      activeKey,
      containerWidth,
      minTabWidth: 100,
      overflowButtonWidth: 36,
      gap: 4,
    });

    expect(hasOverflow.value).toBe(true);
    // 可见区保证保留 activeTab "4"
    expect(visibleTabs.value.map((t: PanelTabStripItem) => t.key)).toEqual(["1", "4"]);
    // 未在可见区的剩余项进 overflow
    expect(overflowTabs.value.map((t: PanelTabStripItem) => t.key)).toEqual(["2", "3"]);
  });

  it("handles narrow container by guaranteeing at least 1 tab visible", () => {    const tabs = ref([mockTab("1"), mockTab("2"), mockTab("3")]);
    const activeKey = ref("2");
    const containerWidth = ref(80); // 极窄视口

    const { visibleTabs, overflowTabs, hasOverflow } = usePanelTabOverflow({
      tabs,
      activeKey,
      containerWidth,
      minTabWidth: 100,
      overflowButtonWidth: 36,
      gap: 4,
    });

    expect(hasOverflow.value).toBe(true);
    expect(visibleTabs.value.length).toBe(1);
    expect(visibleTabs.value[0].key).toBe("2");
    expect(overflowTabs.value.map((t: PanelTabStripItem) => t.key)).toEqual(["1", "3"]);
  });

  /**
   * 队员标签（含外部智能体）最容易触发溢出：不可关闭、带卡片标题与最近两条消息。
   * 这条盯的是「溢出的那批条目带着菜单渲染要用的字段」——字段漏了，更多菜单里就是空卡。
   * 数字复刻用户现场：13 个队员会话，可见 5 个、溢出 8 个。
   */
  it("队员会话溢出时，溢出项都带着菜单卡片要用的字段", () => {
    const memberTab = (index: number): PanelTabStripItem => ({
      key: `member-${index}`,
      label: ["Antigravity", "小黑塔后端型", "Qoder CLI"][index % 3],
      cardTitle: ["Antigravity", "小黑塔后端型", "Qoder CLI"][index % 3],
      icon: "user-round",
      closeable: false,
      previewMessages: [
        { messageId: `u-${index}`, role: "user", textPreview: "帮我看看这个布局为什么会溢出" },
        { messageId: `a-${index}`, role: "assistant", textPreview: "先量一下容器的 clientWidth" },
      ],
    });
    const tabs = ref(Array.from({ length: 13 }).map((_, index) => memberTab(index)));
    const activeKey = ref("member-0");
    // 650px：650 - 32 - 2 = 616，616 / 122 = 5 个可见，其余 8 个进溢出
    const containerWidth = ref(650);

    const { visibleTabs, overflowTabs, hasOverflow } = usePanelTabOverflow({
      tabs,
      activeKey,
      containerWidth,
      minTabWidth: 120,
      overflowButtonWidth: 32,
      gap: 2,
    });

    expect(hasOverflow.value).toBe(true);
    expect(visibleTabs.value).toHaveLength(5);
    expect(overflowTabs.value.map((t: PanelTabStripItem) => t.key)).toEqual([
      "member-5", "member-6", "member-7", "member-8",
      "member-9", "member-10", "member-11", "member-12",
    ]);
    // 卡片没有 label 兜底之外的字段就渲染成空壳，这里逐条卡死
    for (const tab of overflowTabs.value) {
      expect(tab.cardTitle).toBeTruthy();
      expect(tab.previewMessages).toHaveLength(2);
    }
  });
});
