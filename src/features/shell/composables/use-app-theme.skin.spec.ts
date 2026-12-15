// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";

const root = document.documentElement;

async function loadModules() {
  vi.resetModules();
  const paiTheme = await import("../../../themes/use-pai-theme");
  paiTheme.bootstrapPaiThemes();
  const appTheme = await import("./use-app-theme");
  return { appTheme, paiTheme };
}

afterEach(() => {
  localStorage.clear();
  delete root.dataset.paiTheme;
  delete root.dataset.paiThemeMode;
  root.removeAttribute("data-theme");
});

describe("外观主题的皮肤侧槽", () => {
  it("浅色选学者只影响浅色侧，切到深色仍用原生深色", async () => {
    localStorage.setItem("easy-call.theme-state.v1", JSON.stringify({
      version: 4,
      mode: "light",
      source: "preset",
      presetLightTheme: "light",
      presetDarkTheme: "dark",
      generatedControlsByMode: null,
    }));
    const { appTheme, paiTheme } = await loadModules();
    const theme = appTheme.useAppTheme();
    theme.restoreThemeFromStorage();
    await nextTick();

    theme.setPresetTheme("light", "scholar");
    await nextTick();
    expect(paiTheme.activeThemeId.value).toBe("scholar");
    expect(root.dataset.paiTheme).toBe("scholar");
    expect(root.dataset.paiThemeMode).toBe("light");
    expect(theme.presetDarkTheme.value).toBe("dark");

    theme.setThemeMode("dark");
    await nextTick();
    expect(paiTheme.activeThemeId.value).toBe("");
    expect(root.hasAttribute("data-pai-theme")).toBe(false);
    expect(root.dataset.theme).toBe("dark");

    theme.setThemeMode("light");
    await nextTick();
    expect(paiTheme.activeThemeId.value).toBe("scholar");
    expect(root.dataset.paiTheme).toBe("scholar");
  });
});
