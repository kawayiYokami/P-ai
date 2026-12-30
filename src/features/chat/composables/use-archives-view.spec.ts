import { beforeEach, describe, expect, it, vi } from "vitest";
import { invokeTauri } from "../../../services/tauri-api";
import { useArchivesView } from "./use-archives-view";

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: vi.fn(),
  onTransportNotification: vi.fn(() => () => {}),
  exportTransportArchive: vi.fn(),
}));

const invokeMock = vi.mocked(invokeTauri);

function createView() {
  return useArchivesView({
    t: (key) => key,
    setStatus: vi.fn(),
    setStatusError: vi.fn(),
  });
}

function flush() {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("use-archives-view 加载态", () => {
  it("四组列表各有自己的加载态：谁还没回来谁保持加载中，回来了的立刻归位", async () => {
    let resolveUnarchived: (() => void) | null = null;
    invokeMock.mockImplementation((command: string) => {
      if (command === "conversation.overview.list") {
        return new Promise((resolve) => {
          resolveUnarchived = () => resolve([] as never);
        }) as Promise<never>;
      }
      return Promise.resolve([]) as Promise<never>;
    });

    const view = createView();
    const pending = view.loadArchives();

    // 刚发起时四个都还没有结果
    expect(view.unarchivedLoading.value).toBe(true);
    expect(view.delegateLoading.value).toBe(true);
    expect(view.remoteImLoading.value).toBe(true);
    expect(view.archiveLoading.value).toBe(true);

    // 委托与远程联系人先回来，各自归位；未归档那组还在响，归档列表排在它后面也还没开始
    await flush();
    expect(view.delegateLoading.value).toBe(false);
    expect(view.remoteImLoading.value).toBe(false);
    expect(view.unarchivedLoading.value).toBe(true);
    expect(view.archiveLoading.value).toBe(true);

    resolveUnarchived!();
    await pending;
    expect(view.unarchivedLoading.value).toBe(false);
  });

  it("归档列表请求失败时也要收掉加载态", async () => {
    invokeMock.mockImplementation((command: string) => {
      if (command === "archives.list") return Promise.reject(new Error("boom"));
      return Promise.resolve([]) as Promise<never>;
    });

    const view = createView();
    await view.loadArchives();

    expect(view.archiveLoading.value).toBe(false);
    expect(view.unarchivedLoading.value).toBe(false);
    expect(view.delegateLoading.value).toBe(false);
    expect(view.remoteImLoading.value).toBe(false);
  });
});
