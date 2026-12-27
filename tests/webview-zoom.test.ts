import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => {
  const handlers = new Map<string, (payload: unknown) => void>();
  const emitTransportEvent = vi.fn(async () => {});
  const setCurrentWebviewZoom = vi.fn(async () => {});
  const onTransportNotification = vi.fn((name: string, handler: (payload: unknown) => void) => {
    handlers.set(name, handler);
    return () => {
      handlers.delete(name);
    };
  });
  return { handlers, emitTransportEvent, setCurrentWebviewZoom, onTransportNotification };
});

vi.mock("../src/services/tauri-api", () => ({
  emitTransportEvent: mocks.emitTransportEvent,
  onTransportNotification: mocks.onTransportNotification,
  setCurrentWebviewZoom: mocks.setCurrentWebviewZoom,
}));

const ZOOM_STORAGE_KEY = "easy-call.webview-zoom.v1";
const LEGACY_STORAGE_KEY = "easy-call.ui-size.v1";

function installDomStub(initialStorage: Record<string, string> = {}) {
  const elements = new Map<
    string,
    {
      id: string;
      textContent: string;
      style: Record<string, string>;
      setAttribute: (name: string, value: string) => void;
      getAttribute: (name: string) => string | null;
    }
  >();
  const store = new Map<string, string>(Object.entries(initialStorage));
  const localStorage = {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, value);
    },
  };
  const createElement = () => {
    const attributes = new Map<string, string>();
    return {
      id: "",
      textContent: "",
      style: {} as Record<string, string>,
      setAttribute: (name: string, value: string) => attributes.set(name, value),
      getAttribute: (name: string) => attributes.get(name) ?? null,
    };
  };
  const document = {
    getElementById: (id: string) => elements.get(id) ?? null,
    createElement,
    body: {
      appendChild: <T extends { id?: string }>(el: T) => {
        if (el.id) elements.set(el.id, el as never);
        return el;
      },
    },
    documentElement: {
      style: { setProperty: vi.fn() },
    },
  };
  const window = {
    localStorage,
    setTimeout: vi.fn(() => 1),
    clearTimeout: vi.fn(),
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  };
  vi.stubGlobal("window", window);
  vi.stubGlobal("document", document);
  vi.stubGlobal("localStorage", localStorage);
  return { elements, store, window };
}

describe("webview zoom", () => {
  beforeEach(() => {
    vi.resetModules();
    vi.clearAllMocks();
    mocks.handlers.clear();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("归一化到六档百分比并兼容旧预设值", async () => {
    const mod = await import("../src/features/shell/composables/use-webview-zoom");
    expect(mod.WEBVIEW_ZOOM_PERCENT_OPTIONS).toEqual([100, 110, 115, 120, 125, 150]);
    expect(mod.normalizeWebviewZoomPercent("small")).toBe(100);
    expect(mod.normalizeWebviewZoomPercent("compact")).toBe(100);
    expect(mod.normalizeWebviewZoomPercent("default")).toBe(100);
    expect(mod.normalizeWebviewZoomPercent("large")).toBe(120);
    expect(mod.normalizeWebviewZoomPercent("extraLarge")).toBe(150);
    expect(mod.normalizeWebviewZoomPercent(74)).toBe(100);
    expect(mod.normalizeWebviewZoomPercent(86)).toBe(100);
    expect(mod.normalizeWebviewZoomPercent(112)).toBe(110);
    expect(mod.normalizeWebviewZoomPercent(112.6)).toBe(115);
    expect(mod.normalizeWebviewZoomPercent(151)).toBe(150);
    expect(mod.normalizeWebviewZoomPercent(null)).toBe(100);
    expect(mod.normalizeWebviewZoomPercent(" ")).toBe(100);
    expect(mod.normalizeWebviewZoomPercent("invalid")).toBe(100);
    expect(mod.webviewZoomOptionIndex(100)).toBe(0);
    expect(mod.webviewZoomOptionIndex("large")).toBe(3);
    expect(mod.webviewZoomOptionIndex(125)).toBe(4);
  });

  it("从旧存储迁移、按档位步进并显示百分比提示", async () => {
    const dom = installDomStub({ [LEGACY_STORAGE_KEY]: "large" });
    const mod = await import("../src/features/shell/composables/use-webview-zoom");
    const { webviewZoomPercent } = mod.useWebviewZoom();

    expect(webviewZoomPercent.value).toBe(120);
    expect(dom.store.get(ZOOM_STORAGE_KEY)).toBe("120");

    expect(mod.stepWebviewZoomPercent(1)).toBe(125);
    expect(mod.stepWebviewZoomPercent(1)).toBe(150);
    expect(mod.stepWebviewZoomPercent(1)).toBe(150);
    expect(mod.stepWebviewZoomPercent(-1)).toBe(125);
    expect(dom.elements.get("easy-call-webview-zoom-hint")?.textContent).toBe("125%");
    expect(dom.elements.get("easy-call-webview-zoom-hint")?.getAttribute("role")).toBe("status");

    await vi.waitFor(() => {
      expect(mocks.setCurrentWebviewZoom).toHaveBeenLastCalledWith(1.25);
    });
    expect(mocks.emitTransportEvent).toHaveBeenCalledWith("webviewZoom.changed", { percent: 125 });
    expect(mocks.emitTransportEvent).toHaveBeenCalledWith("webviewZoom.changed", { percent: 150 });
  });

  it("接收其它窗口广播后同步比例并应用缩放", async () => {
    const dom = installDomStub();
    const mod = await import("../src/features/shell/composables/use-webview-zoom");
    const { webviewZoomPercent } = mod.useWebviewZoom();

    expect(webviewZoomPercent.value).toBe(100);
    const handler = mocks.handlers.get("webviewZoom.changed");
    expect(handler).toBeTruthy();
    handler?.({ percent: 110 });

    expect(webviewZoomPercent.value).toBe(110);
    expect(dom.store.get(ZOOM_STORAGE_KEY)).toBe("110");
    await vi.waitFor(() => {
      expect(mocks.setCurrentWebviewZoom).toHaveBeenLastCalledWith(1.1);
    });
  });
});
