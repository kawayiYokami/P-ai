// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick } from "vue";
import { createI18n } from "vue-i18n";
import HertaControls from "./HertaControls.vue";
import zh from "../locales/zh-CN.json";
import { mode, still } from "./index";

const root = document.documentElement;
function applyTheme(detail: "dark" | "light") {
  window.dispatchEvent(new CustomEvent("pai:theme-applied", { detail }));
}

afterEach(async () => {
  mode.value = "off";
  still.value = false;
  await nextTick();
  localStorage.clear();
});

describe("可选黑塔主题", () => {
  it("初始保持原版，原生明暗变化不会启用皮肤", async () => {
    applyTheme("dark");
    await nextTick();
    expect(mode.value).toBe("off");
    expect(root.hasAttribute("data-herta")).toBe(false);
    expect(root.hasAttribute("data-herta-quiet")).toBe(false);
  });

  it("启用后跟随明暗和减动设置，切回原版清除样式标记", async () => {
    mode.value = "night";
    still.value = true;
    await nextTick();
    expect(root.dataset.herta).toBe("night");
    expect(root.hasAttribute("data-herta-quiet")).toBe(true);
    applyTheme("light");
    await nextTick();
    expect(root.dataset.herta).toBe("day");
    expect(localStorage.getItem("pai.herta.mode")).toBe("day");
    mode.value = "off";
    await nextTick();
    expect(root.hasAttribute("data-herta")).toBe(false);
    expect(root.hasAttribute("data-herta-quiet")).toBe(false);
  });

  it("同步其他窗口的外观，清空存储后恢复原版", async () => {
    localStorage.setItem("pai.herta.mode", "night");
    window.dispatchEvent(new StorageEvent("storage", { key: "pai.herta.mode" }));
    await nextTick();
    expect(root.dataset.herta).toBe("night");
    localStorage.clear();
    window.dispatchEvent(new StorageEvent("storage"));
    await nextTick();
    expect(mode.value).toBe("off");
  });
});

it("点击主题选项后同步显示模式，关闭时保留上次原生设置", async () => {
  const changes: string[] = [];
  const host = document.createElement("div");
  const app = createApp({
    render: () => h(HertaControls, { onSetThemeMode: (value: string) => changes.push(value) }),
  });
  app.use(createI18n({ legacy: false, locale: "zh-CN", messages: { "zh-CN": zh } }));
  app.mount(host);
  try {
    const options = host.querySelectorAll<HTMLButtonElement>(".herta-choice button");
    expect(Array.from(options, (button) => button.textContent)).toEqual(["星夜", "晨曦", "原版"]);
    for (const [i, expected] of ["night", "day", undefined].entries()) {
      options[i].click();
      await nextTick();
      expect(root.dataset.herta).toBe(expected);
      expect(options[i].getAttribute("aria-pressed")).toBe("true");
    }
    expect(changes).toEqual(["dark", "light"]);
  } finally {
    app.unmount();
  }
});
