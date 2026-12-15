import { afterEach, describe, expect, it, vi } from "vitest";

const isDesktopTauriHostMock = vi.fn(() => false);

vi.mock("../../../services/tauri-api", () => ({
  isDesktopTauriHost: () => isDesktopTauriHostMock(),
}));

import { isMobileDevice } from "./mobile-device";

type NavigatorStub = {
  userAgent: string;
  userAgentData?: { mobile?: boolean };
};

function stubNavigator(value: NavigatorStub | undefined) {
  vi.stubGlobal("navigator", value);
}

describe("isMobileDevice", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    isDesktopTauriHostMock.mockReturnValue(false);
  });

  it("iPhone UA 判为手机", () => {
    stubNavigator({
      userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1",
    });
    expect(isMobileDevice()).toBe(true);
  });

  it("Android 手机 UA 判为手机", () => {
    stubNavigator({
      userAgent: "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36",
    });
    expect(isMobileDevice()).toBe(true);
  });

  it("Android 平板与 iPad 不判为手机", () => {
    stubNavigator({
      userAgent: "Mozilla/5.0 (Linux; Android 14; SM-X710) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
    });
    expect(isMobileDevice()).toBe(false);

    stubNavigator({
      userAgent: "Mozilla/5.0 (iPad; CPU OS 12_2 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/12.1 Mobile/15E148 Safari/604.1",
    });
    expect(isMobileDevice()).toBe(false);
  });

  it("桌面 UA 即使被模拟成手机也不靠宽窄或触控反推，按 UA 声明生效", () => {
    stubNavigator({
      userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
    });
    expect(isMobileDevice()).toBe(false);

    stubNavigator({
      userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
      userAgentData: { mobile: true },
    });
    expect(isMobileDevice()).toBe(true);
  });

  it("桌面 Tauri 宿主始终退出手机模式", () => {
    isDesktopTauriHostMock.mockReturnValue(true);
    stubNavigator({ userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) Mobile/15E148" });
    expect(isMobileDevice()).toBe(false);
  });

  it("无 navigator 时返回 false", () => {
    stubNavigator(undefined);
    expect(isMobileDevice()).toBe(false);
  });
});
