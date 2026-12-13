// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import { i18n } from "../../../i18n";

vi.mock("../../../services/tauri-api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../../services/tauri-api")>();
  return {
    ...actual,
    invokeTauri: vi.fn(async () => null),
    onTransportNotification: vi.fn(() => () => {}),
    // 标题栏按宿主能力显隐窗口按钮；happy-dom 里不是 Tauri，必须显式打开这一档才渲染得出三颗
    getTransportCapabilities: () => ({ windowControls: true, localFileSystem: true, localPathPicker: false }),
  };
});

import AppWindowHeader from "./AppWindowHeader.vue";

/**
 * 守卫：窗口按钮是 Windows 的样式，不是 daisyUI 的圆角胶囊。
 *
 * 这里钉的都是会「悄悄退回原样」的东西：46px 定宽、贴满标题栏、零圆角、零内边距、
 * 三颗零间距贴住右上角、关闭键 #e81123 底白字。任何一条掉回 `btn btn-ghost btn-sm`，
 * 表现就是右上角又变成三颗红色圆角胶囊，且不会报错。
 * 第二套模板（overlay，设置窗口用）与 chat 那一套必须同时成立——两处曾各写一份。
 */

const WINDOW_WIDTH_CLASS = "w-[46px]";
const CLOSE_HOVER_CLASS = "hover:bg-[#e81123]";

function mountHeader(props: Record<string, unknown> = {}) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const events: string[] = [];
  const app = createApp({
    render: () =>
      h(AppWindowHeader, {
        viewMode: "chat",
        currentTheme: "light",
        titleText: "设置",
        currentPersonaName: "队长",
        sideConversationListVisible: false,
        toolReviewPanelOpenVisible: false,
        chatSidePanelWidths: { leftWidth: 260, rightWidth: 260 },
        activeConversationId: "conv-1",
        conversationItems: [],
        userAlias: "红豆",
        userAvatarUrl: "",
        personaNameMap: {},
        personaAvatarUrlMap: {},
        maximized: false,
        windowReady: true,
        openSettingsTitle: "设置",
        pipelineStatusEnabled: false,
        ...props,
        onMinimizeWindow: () => events.push("minimize"),
        onToggleMaximizeWindow: () => events.push("maximize"),
        onCloseWindow: () => events.push("close"),
      }),
  });
  app.use(i18n);
  app.mount(container);
  return {
    container,
    events,
    /** 三颗窗口按钮：按标题栏顺序取（最小化 / 最大化 / 关闭） */
    windowButtons: () => Array.from(container.querySelectorAll<HTMLElement>("button[title]")).filter((button) => {
      const title = String(button.getAttribute("title") || "");
      return title.length > 0 && button.classList.contains("w-[46px]");
    }),
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
}

function expectWindowsControl(button: HTMLElement, label: string) {
  const classes = Array.from(button.classList);
  expect(classes, `${label}必须是 46px 定宽`).toContain(WINDOW_WIDTH_CLASS);
  expect(classes, `${label}必须满高贴住标题栏`).toContain("h-full");
  expect(classes, `${label}必须保底 40px 标题栏高度`).toContain("min-h-10");
  expect(classes, `${label}不能留圆角`).toContain("rounded-none");
  expect(classes, `${label}不能有左右内边距`).toContain("px-0");
  expect(classes, `${label}宽度不能被 flex 压扁`).toContain("shrink-0");
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("标题栏窗口按钮（chat 视图）", () => {
  it("三颗都是 46×40、零圆角、零内边距", () => {
    const header = mountHeader();
    const buttons = header.windowButtons();
    expect(buttons).toHaveLength(3);
    ["最小化", "最大化", "关闭"].forEach((label, index) => expectWindowsControl(buttons[index], label));
    header.unmount();
  });

  it("三颗零间距同处一个容器，整体贴住右上角（容器不留右内边距）", () => {
    const header = mountHeader();
    const buttons = header.windowButtons();
    const group = buttons[0].parentElement;
    if (!group) throw new Error("窗口按钮没有共同的容器");
    expect(buttons.every((button) => button.parentElement === group)).toBe(true);
    expect(group.children.length, "容器里只该有三颗窗口按钮").toBe(3);
    // 零间距：容器上不许再出现任何 gap-* 类
    expect(Array.from(group.classList).some((name) => name === "gap-0" || name.startsWith("gap-")), "三颗之间不允许 gap").toBe(false);

    // 承载右内边距的是右侧行容器（pl-2 pr-0）；窗口组在它下面隔了两层
    // （fixedActions → ml-auto），所以只认祖先链上带 pr-0 的那一层，
    // 断言它同时留着 pl-2，否则关闭键离窗口边会差 8px。
    let paddingCarrier: HTMLElement | null = group;
    while (paddingCarrier && !paddingCarrier.classList.contains("pr-0")) {
      paddingCarrier = paddingCarrier.parentElement;
    }
    if (!paddingCarrier) throw new Error("窗口按钮祖先链上没有承载 pr-0 的容器");
    const carrierClasses = Array.from(paddingCarrier.classList);
    expect(carrierClasses, "关闭键要贴住窗口右边缘").toContain("pr-0");
    expect(carrierClasses, "左侧留白保留").toContain("pl-2");
    header.unmount();
  });

  it("最小化与最大化 hover 浅灰底，关闭键 #e81123 底白字", () => {
    const header = mountHeader();
    const [minimize, maximize, close] = header.windowButtons();
    expect(minimize.classList.contains("hover:bg-base-300")).toBe(true);
    expect(maximize.classList.contains("hover:bg-base-300")).toBe(true);
    expect(close.classList.contains(CLOSE_HOVER_CLASS)).toBe(true);
    expect(close.classList.contains("hover:text-white")).toBe(true);
    header.unmount();
  });

  it("图标不跟着按钮放大", () => {
    const header = mountHeader();
    for (const button of header.windowButtons()) {
      const icon = button.querySelector("svg");
      if (!icon) throw new Error("窗口按钮缺图标");
      // AppIcon 的尺寸走 size prop（默认 16）输出到 svg 的 width/height 属性，
      // class 不透传到 svg，所以查属性而不是 classList。
      expect(icon.getAttribute("width"), "图标宽度维持 size 默认 16").toBe("16");
      expect(icon.getAttribute("height"), "图标高度维持 size 默认 16").toBe("16");
      const classes = Array.from(icon.classList);
      expect(classes.includes("h-3.5") || classes.includes("w-3.5"), "图标不得再写 14px 尺寸类").toBe(false);
    }
    header.unmount();
  });

  it("点三颗各自抛自己的事件，mousedown 不外泄（否则变成拖窗口）", async () => {
    const header = mountHeader();
    const buttons = header.windowButtons();

    let leaked = 0;
    const leakCounter = () => {
      leaked += 1;
    };
    header.container.addEventListener("mousedown", leakCounter);

    buttons[0].dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    buttons[0].click();
    buttons[1].click();
    buttons[2].click();
    await nextTick();

    expect(header.events).toEqual(["minimize", "maximize", "close"]);
    expect(leaked, "窗口按钮的 mousedown 必须 stop，不能冒到拖拽区").toBe(0);

    header.container.removeEventListener("mousedown", leakCounter);
    header.unmount();
  });

  it("工具按钮收成 32×32 主档，可点区域不再靠内边距撑", () => {
    const header = mountHeader({ toolReviewPanelOpenVisible: true });
    const iconButtons = Array.from(header.container.querySelectorAll<HTMLElement>("button[title]")).filter((button) =>
      !button.classList.contains(WINDOW_WIDTH_CLASS) && button.classList.contains("btn-ghost"),
    );
    expect(iconButtons.length).toBeGreaterThan(0);
    for (const button of iconButtons) {
      const classes = Array.from(button.classList);
      expect(classes, "工具按钮 32px 宽").toContain("w-8");
      expect(classes, "工具按钮 32px 高").toContain("h-8");
      expect(classes, "内边距清零").toContain("px-0");
    }
    header.unmount();
  });
});

describe("标题栏窗口按钮（overlay 视图）", () => {
  it("设置窗口那一套同样是 46×40 零圆角、零间距、贴右边缘", () => {
    const header = mountHeader({ viewMode: "config", overlay: true });
    const buttons = header.windowButtons();
    expect(buttons).toHaveLength(3);
    ["最小化", "最大化", "关闭"].forEach((label, index) => expectWindowsControl(buttons[index], label));

    const group = buttons[0].parentElement;
    if (!group) throw new Error("窗口按钮没有共同的容器");
    expect(buttons.every((button) => button.parentElement === group)).toBe(true);
    expect(group.children.length).toBe(3);

    const rightGroup = group.parentElement;
    if (!rightGroup) throw new Error("窗口按钮组没有父容器");
    expect(Array.from(rightGroup.classList)).toContain("pr-0");

    // overlay 的根节点是右侧对齐的 flex：根也要 pr-0，否则 8px 又回来了
    const root = rightGroup.parentElement;
    if (!root) throw new Error("标题栏根节点不存在");
    expect(Array.from(root.classList), "overlay 根节点的右内边距必须清零").toContain("pr-0");

    header.unmount();
  });
});
