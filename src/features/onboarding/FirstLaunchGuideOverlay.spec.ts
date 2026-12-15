// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../i18n";
import FirstLaunchGuideOverlay from "./FirstLaunchGuideOverlay.vue";

function rect(left: number, top: number, width: number, height: number): DOMRect {
  return {
    left,
    top,
    right: left + width,
    bottom: top + height,
    width,
    height,
    x: left,
    y: top,
    toJSON: () => ({}),
  } as DOMRect;
}

const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
  await new Promise((resolve) => setTimeout(resolve, 0));
  await nextTick();
};

let originalGetBoundingClientRect: typeof HTMLElement.prototype.getBoundingClientRect;
let viewportWidth = 618;
let overlayHeight = 960;
let guideApp: ReturnType<typeof createApp> | null = null;
let guideHost: HTMLElement | null = null;

function addAnchor(name: string, box: DOMRect) {
  const element = document.createElement("button");
  element.type = "button";
  element.setAttribute("data-onboarding-anchor", name);
  element.getBoundingClientRect = () => box;
  document.body.appendChild(element);
}

function seedAnchors(width: number, height: number) {
  addAnchor("sidebar-toggle", rect(8, 4, 32, 32));
  addAnchor("right-panel-toggle", rect(width - 40, 4, 32, 32));
  addAnchor("composer", rect(width / 2 - 150, 40 + height - 120, 300, 80));
}

function applyViewport(width: number, height: number) {
  viewportWidth = width;
  overlayHeight = height;
  Object.defineProperty(window, "innerWidth", { configurable: true, value: width });
  Object.defineProperty(window, "innerHeight", { configurable: true, value: height });
}

async function mountGuideClean(hideWindowHeader = false) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  let closed = 0;
  const app = createApp({
    render: () => h(FirstLaunchGuideOverlay, {
      hideWindowHeader,
      onClose: () => {
        closed += 1;
      },
    }),
  });
  app.use(i18n);
  app.mount(host);
  guideApp = app;
  guideHost = host;
  await settle();
  await settle();
  return { host, getClosed: () => closed };
}

beforeEach(() => {
  applyViewport(618, 960);
  i18n.global.locale.value = "zh-CN";
  originalGetBoundingClientRect = HTMLElement.prototype.getBoundingClientRect;
  HTMLElement.prototype.getBoundingClientRect = function patched(this: HTMLElement) {
    if (this.hasAttribute("data-onboarding-guide")) {
      return rect(0, 40, viewportWidth, overlayHeight);
    }
    return originalGetBoundingClientRect.call(this);
  };

  seedAnchors(viewportWidth, overlayHeight);
});

afterEach(() => {
  if (guideApp) {
    guideApp.unmount();
    guideApp = null;
  }
  if (guideHost) {
    guideHost.remove();
    guideHost = null;
  }
  HTMLElement.prototype.getBoundingClientRect = originalGetBoundingClientRect;
  document.body.innerHTML = "";
});

describe("FirstLaunchGuideOverlay", () => {
  it("桌面宽度下一次标出可用锚点，缺失的组队与设置入口回退到可见按钮并解释位置", async () => {
    const { host, getClosed } = await mountGuideClean();
    const text = document.body.textContent || "";

    expect(text).toContain(i18n.global.t("onboarding.guide.sidebar.title"));
    expect(text).toContain(i18n.global.t("onboarding.guide.rightPanel.title"));
    expect(text).toContain(i18n.global.t("onboarding.guide.composer.title"));
    expect(text).toContain(i18n.global.t("onboarding.guide.settingsFallback.body"));
    expect(text).toContain(i18n.global.t("onboarding.guide.teamFallback.body"));

    expect(host.querySelectorAll(".ring-primary").length).toBeGreaterThanOrEqual(3);
    expect(host.querySelectorAll("line").length).toBeGreaterThanOrEqual(4);

    const closeButton = Array.from(host.querySelectorAll<HTMLButtonElement>("button")).find((button) =>
      String(button.textContent || "").includes(i18n.global.t("onboarding.guide.close")),
    );
    expect(closeButton).toBeTruthy();
    closeButton!.click();
    await nextTick();
    expect(getClosed()).toBe(1);
  });

  it("窄屏时卡片收拢到底部列表展示", async () => {
    document.body.innerHTML = "";
    applyViewport(390, 844);
    seedAnchors(390, 844);

    const { host } = await mountGuideClean();
    expect(host.querySelector(".max-h-72")).not.toBeNull();
    expect(host.querySelectorAll("line").length).toBe(0);
    expect(document.body.textContent).toContain(i18n.global.t("onboarding.guide.settingsFallback.body"));
  });
});
