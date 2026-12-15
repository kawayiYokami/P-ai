// @vitest-environment happy-dom
import { describe, expect, it } from "vitest";
import { createApp, h, nextTick } from "vue";
import { createI18n } from "vue-i18n";
import zh from "../../../locales/zh-CN.json";
import AutoThemeGrid from "./AutoThemeGrid.vue";
import type { AutoThemeSkinCard } from "../../../themes/types";
import {
  DEFAULT_GENERATED_THEME_CONTROLS,
  generateGeneratedThemeTokens,
} from "../../shell/theme/theme-generator";

const tokens = generateGeneratedThemeTokens(DEFAULT_GENERATED_THEME_CONTROLS);

interface Handlers {
  onSelectLight?: (id: string) => void;
  onSelectDark?: (id: string) => void;
  onRescanThemes?: () => void;
  onOpenThemeDir?: () => void;
}

function mountGrid(
  handlers: Handlers,
  options: { autoLightTheme?: string; autoDarkTheme?: string } = {},
  themes?: AutoThemeSkinCard[],
) {
  const host = document.createElement("div");
  const app = createApp({
    render: () =>
      h(AutoThemeGrid, {
        lightThemes: ["light"],
        darkThemes: ["dark"],
        autoLightTheme: options.autoLightTheme ?? "light",
        autoDarkTheme: options.autoDarkTheme ?? "dark",
        lightCustomTokens: tokens,
        darkCustomTokens: tokens,
        themes: themes ?? [
          {
            id: "scholar",
            name: "学者",
            description: "紫金皮肤",
            builtin: true,
            swatches: {
              primary: "#ceafff",
              secondary: "#efce94",
              accent: "#90e2ed",
              neutral: "#463660",
              success: "#73dbb0",
              warning: "#ffcb7a",
              error: "#ff9cae",
              info: "#9dccff",
            },
          },
        ],
        onSelectLight: handlers.onSelectLight,
        onSelectDark: handlers.onSelectDark,
        onRescanThemes: handlers.onRescanThemes,
        onOpenThemeDir: handlers.onOpenThemeDir,
      }),
  });
  app.use(createI18n({ legacy: false, locale: "zh-CN", messages: { "zh-CN": zh } }));
  app.mount(host);
  return { host, app };
}

function buttonsWithText(host: HTMLElement, text: string): HTMLButtonElement[] {
  return Array.from(host.querySelectorAll<HTMLButtonElement>("button")).filter((button) =>
    button.textContent?.includes(text),
  );
}

describe("预设区的皮肤主题卡", () => {
  it("皮肤卡排在浅色与深色两行的末尾，点它写入本侧槽位", async () => {
    const lightPicked: string[] = [];
    const darkPicked: string[] = [];
    const { host, app } = mountGrid({
      onSelectLight: (id) => lightPicked.push(id),
      onSelectDark: (id) => darkPicked.push(id),
    });
    try {
      const scholarButtons = buttonsWithText(host, "学者");
      expect(scholarButtons).toHaveLength(2);

      const sections = Array.from(host.querySelectorAll("section"));
      expect(sections).toHaveLength(2);
      for (const section of sections) {
        const buttons = Array.from(section.querySelectorAll("button"));
        expect(buttons[buttons.length - 1]?.textContent).toContain("学者");
      }

      scholarButtons[0].click();
      scholarButtons[1].click();
      await nextTick();
      expect(lightPicked).toEqual(["scholar"]);
      expect(darkPicked).toEqual(["scholar"]);
    } finally {
      app.unmount();
    }
  });

  it("浅色选学者时只勾浅色行，深色行保持原生预设独立", async () => {
    const active = mountGrid({}, { autoLightTheme: "scholar", autoDarkTheme: "dark" });
    try {
      const scholars = buttonsWithText(active.host, "学者");
      expect(scholars[0].querySelector(".bg-base-content")).not.toBeNull();
      expect(scholars[1].querySelector(".bg-base-content")).toBeNull();
      const darkCard = buttonsWithText(active.host, "深色")[0];
      expect(darkCard.querySelector(".bg-base-content")).not.toBeNull();

      const lightPicks: string[] = [];
      const next = mountGrid(
        { onSelectLight: (id) => lightPicks.push(id) },
        { autoLightTheme: "scholar", autoDarkTheme: "dark" },
      );
      try {
        const lightCard = buttonsWithText(next.host, "浅色")[0];
        lightCard.click();
        await nextTick();
        expect(lightPicks).toEqual(["light"]);
        expect(lightCard.querySelector(".bg-base-content")).toBeNull();
      } finally {
        next.app.unmount();
      }
    } finally {
      active.app.unmount();
    }
  });

  it("有自带色板的皮肤卡展示八大主题色，不写描述文字", async () => {
    const { host, app } = mountGrid({});
    try {
      const card = buttonsWithText(host, "学者")[0];
      expect(card.textContent).not.toContain("紫金皮肤");
      expect(card.querySelectorAll(".badge")).toHaveLength(8);
    } finally {
      app.unmount();
    }
  });

  it("没有色板的自定义主题卡退回显示描述文字", async () => {
    const { host, app } = mountGrid({}, {}, [
      { id: "dawn", name: "晨雾", description: "暖灰与雾金的示例主题。", builtin: false },
    ]);
    try {
      const card = buttonsWithText(host, "晨雾")[0];
      expect(card.textContent).toContain("暖灰与雾金的示例主题。");
    } finally {
      app.unmount();
    }
  });

  it("底部一行有重扫；非桌面宿主不显示打开目录", async () => {
    let rescans = 0;
    const { host, app } = mountGrid({ onRescanThemes: () => { rescans += 1; } });
    try {
      const rescan = buttonsWithText(host, "重扫自定义主题")[0];
      expect(rescan).toBeDefined();
      rescan.click();
      await nextTick();
      expect(rescans).toBe(1);
      // happydom 里不是 Tauri 宿主：本机目录按钮应当不出现
      expect(buttonsWithText(host, "打开自定义主题目录")).toHaveLength(0);
    } finally {
      app.unmount();
    }
  });
});
