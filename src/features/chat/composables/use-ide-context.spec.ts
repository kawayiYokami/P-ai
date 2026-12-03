// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, ref } from "vue";
import type { ShellWorkspace } from "../../../types/app";

const isDesktopHostMock = vi.fn().mockReturnValue(true);
const isVsCodeHostMock = vi.fn().mockReturnValue(false);
const invokeMock = vi.fn().mockResolvedValue({ groups: [] });
const unlistenMock = vi.fn();

vi.mock("../../../services/tauri-api", () => ({
  isDesktopTauriHost: () => isDesktopHostMock(),
  isVsCodeHost: () => isVsCodeHostMock(),
  invokeTauri: (...args: unknown[]) => invokeMock(...args),
  onTransportNotification: () => unlistenMock,
}));

import { useIdeContext } from "./use-ide-context";

const workspace = { path: "E:\\work", name: "work" } as unknown as ShellWorkspace;

function mountIdeContext() {
  const container = document.createElement("div");
  const app = createApp({
    setup() {
      useIdeContext({
        activeConversationId: ref("conversation-a"),
        workspaces: ref([workspace]),
        currentWorkspaceRootPath: ref("E:\\work"),
        currentWorkspaceName: ref("work"),
      });
      return () => h("div");
    },
  });
  app.mount(container);
  return app;
}

describe("useIdeContext 宿主边界", () => {
  afterEach(() => {
    invokeMock.mockClear();
    isDesktopHostMock.mockReturnValue(true);
    isVsCodeHostMock.mockReturnValue(false);
  });

  it("纯浏览器宿主不轮询 IDE 上下文", async () => {
    isDesktopHostMock.mockReturnValue(false);
    isVsCodeHostMock.mockReturnValue(false);
    const app = mountIdeContext();
    await nextTick();
    expect(invokeMock).not.toHaveBeenCalled();
    app.unmount();
  });

  it("VS Code 侧边栏照常查询：IDE 文件标签要靠这份快照显示", async () => {
    isDesktopHostMock.mockReturnValue(false);
    isVsCodeHostMock.mockReturnValue(true);
    const app = mountIdeContext();
    await nextTick();
    expect(invokeMock).toHaveBeenCalledWith("ideContext.query", expect.anything());
    app.unmount();
  });

  it("桌面宿主照常查询 IDE 上下文", async () => {
    isDesktopHostMock.mockReturnValue(true);
    isVsCodeHostMock.mockReturnValue(false);
    const app = mountIdeContext();
    await nextTick();
    expect(invokeMock).toHaveBeenCalledWith("ideContext.query", expect.anything());
    app.unmount();
  });
});
