// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";

const root = document.documentElement;

/** 每个用例都从零加载模块：主题状态是模块级单例，且启动时会迁移旧键。 */
async function loadThemeModule() {
  vi.resetModules();
  const module = await import("./use-pai-theme");
  module.bootstrapPaiThemes();
  return module;
}

function applyNativeTheme(detail: "dark" | "light") {
  window.dispatchEvent(new CustomEvent("pai:theme-applied", { detail }));
}

afterEach(() => {
  localStorage.clear();
  delete root.dataset.paiTheme;
  delete root.dataset.paiThemeMode;
  root.removeAttribute("data-pai-theme-quiet");
  document.querySelectorAll("style[data-pai-theme-style]").forEach((style) => style.remove());
});

describe("主题框架", () => {
  it("默认不使用主题：不写任何根节点标记，原生明暗变化也不会启用皮肤", async () => {
    await loadThemeModule();
    applyNativeTheme("dark");
    await nextTick();
    expect(root.hasAttribute("data-pai-theme")).toBe(false);
    expect(root.hasAttribute("data-pai-theme-mode")).toBe(false);
  });

  it("选中主题后写作用域与明暗两态，取消后全部清除", async () => {
    const { setActiveTheme } = await loadThemeModule();
    setActiveTheme("scholar");
    await nextTick();
    expect(root.dataset.paiTheme).toBe("scholar");
    expect(root.dataset.paiThemeMode).toBe("light");
    expect(localStorage.getItem("pai.theme.active")).toBe("scholar");

    applyNativeTheme("dark");
    await nextTick();
    expect(root.dataset.paiThemeMode).toBe("dark");

    setActiveTheme("");
    await nextTick();
    expect(root.hasAttribute("data-pai-theme")).toBe(false);
    expect(root.hasAttribute("data-pai-theme-mode")).toBe(false);
  });

  it("别的窗口切走皮肤时，storage 事件同步清掉本窗口的皮肤作用域", async () => {
    const { setActiveTheme, activeThemeId } = await loadThemeModule();
    setActiveTheme("scholar");
    await nextTick();
    expect(root.dataset.paiTheme).toBe("scholar");

    // 另一个窗口把皮肤主题取消（写空串），本窗口收到 storage 事件
    localStorage.setItem("pai.theme.active", "");
    window.dispatchEvent(new StorageEvent("storage", { key: "pai.theme.active", newValue: "" }));
    await nextTick();

    expect(activeThemeId.value).toBe("");
    expect(root.hasAttribute("data-pai-theme")).toBe(false);
    expect(root.hasAttribute("data-pai-theme-mode")).toBe(false);
  });

  it("v1 的黑塔主题状态迁成学者主题，旧键随即清掉", async () => {
    localStorage.setItem("pai.herta.mode", "night");
    const { activeThemeId } = await loadThemeModule();
    await nextTick();
    expect(activeThemeId.value).toBe("scholar");
    expect(root.dataset.paiTheme).toBe("scholar");
    expect(localStorage.getItem("pai.herta.mode")).toBeNull();
  });

  it("自定义主题与内置按 id 合并：同 id 覆盖文案但保留内置行为", async () => {
    const { availableThemes, customThemes } = await loadThemeModule();
    customThemes.value = [
      { id: "scholar", name: "我的学者", builtin: false },
      { id: "aurora", name: "极光", description: "用户自备", builtin: false },
    ];
    await nextTick();
    const scholar = availableThemes.value.find((theme) => theme.id === "scholar");
    const aurora = availableThemes.value.find((theme) => theme.id === "aurora");
    expect(scholar?.name).toBe("我的学者");
    expect(typeof scholar?.activate).toBe("function");
    expect(aurora?.builtin).toBe(false);
    expect(aurora?.activate).toBeUndefined();
  });
});
