import { describe, expect, it, vi } from "vitest";
import { createTransportThumbnailCache, type TransportThumbnailFetchParams } from "./transport-thumbnail-cache";

describe("transport-thumbnail-cache", () => {
  it("首次加载后同一消息重复渲染不再请求", async () => {
    const fetcher = vi.fn(async () => ({ dataUrl: "data:image/png;base64,AAA", modifiedMs: 1000 }));
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher });

    expect(await cache.resolve("/a.png", "msg-1")).toBe("data:image/png;base64,AAA");
    expect(await cache.resolve("/a.png", "msg-1")).toBe("data:image/png;base64,AAA");
    expect(fetcher).toHaveBeenCalledTimes(1);
    expect(fetcher).toHaveBeenCalledWith({ path: "/a.png" });
  });

  it("新消息首次带图时带 mtime 校验一次，unchanged 保留旧图", async () => {
    const fetcher = vi.fn(async (params: TransportThumbnailFetchParams) => {
      if (params.modifiedMs === undefined) {
        return { dataUrl: "旧图", modifiedMs: 1234 };
      }
      return { dataUrl: "", modifiedMs: 1234, unchanged: true };
    });
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher });

    expect(await cache.resolve("/a.png", "msg-1")).toBe("旧图");
    expect(await cache.resolve("/a.png", "msg-2")).toBe("旧图");
    expect(fetcher).toHaveBeenCalledTimes(2);
    expect(fetcher).toHaveBeenNthCalledWith(2, { path: "/a.png", modifiedMs: 1234 });
    expect(cache.peek("/a.png")).toBe("旧图");

    // msg-2 已记入集合：再次渲染不重复校验
    expect(await cache.resolve("/a.png", "msg-2")).toBe("旧图");
    expect(fetcher).toHaveBeenCalledTimes(2);
  });

  it("文件已修改时替换为新图并更新 mtime", async () => {
    const fetcher = vi.fn(async (params: TransportThumbnailFetchParams) => {
      if (params.modifiedMs === undefined) {
        return { dataUrl: "旧图", modifiedMs: 1111 };
      }
      if (params.modifiedMs === 1111) {
        return { dataUrl: "新图", modifiedMs: 2222 };
      }
      return { dataUrl: "", modifiedMs: 2222, unchanged: true };
    });
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher });

    await cache.resolve("/a.png", "msg-1");
    expect(await cache.resolve("/a.png", "msg-2")).toBe("新图");
    expect(cache.peek("/a.png")).toBe("新图");

    expect(await cache.resolve("/a.png", "msg-3")).toBe("新图");
    expect(fetcher).toHaveBeenNthCalledWith(2, { path: "/a.png", modifiedMs: 1111 });
    expect(fetcher).toHaveBeenNthCalledWith(3, { path: "/a.png", modifiedMs: 2222 });
  });

  it("同路径并发请求只发一次，等待方共享结果", async () => {
    let finish: (value: { dataUrl: string; modifiedMs: number }) => void = () => {};
    const fetcher = vi.fn(() => new Promise<{ dataUrl: string; modifiedMs: number }>((resolve) => {
      finish = resolve;
    }));
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher });

    const first = cache.resolve("/a.png", "msg-1");
    const second = cache.resolve("/a.png", "msg-1");
    expect(fetcher).toHaveBeenCalledTimes(1);
    finish({ dataUrl: "并发图", modifiedMs: 999 });
    expect(await Promise.all([first, second])).toEqual(["并发图", "并发图"]);
  });

  it("新消息并发触发校验时也只请求一次", async () => {
    const pendingResolvers: Array<(value: { dataUrl: string; modifiedMs: number; unchanged?: boolean }) => void> = [];
    const fetcher = vi.fn((params: TransportThumbnailFetchParams) => {
      if (params.modifiedMs === undefined) {
        return Promise.resolve({ dataUrl: "旧图", modifiedMs: 100 });
      }
      return new Promise<{ dataUrl: string; modifiedMs: number; unchanged?: boolean }>((resolve) => {
        pendingResolvers.push(resolve);
      });
    });
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher });
    await cache.resolve("/a.png", "msg-1");

    const first = cache.resolve("/a.png", "msg-2");
    const second = cache.resolve("/a.png", "msg-2");
    expect(fetcher).toHaveBeenCalledTimes(2);
    expect(pendingResolvers).toHaveLength(1);
    pendingResolvers[0]({ dataUrl: "刷新图", modifiedMs: 200 });
    expect(await Promise.all([first, second])).toEqual(["刷新图", "刷新图"]);
    expect(await cache.resolve("/a.png", "msg-2")).toBe("刷新图");
    expect(fetcher).toHaveBeenCalledTimes(2);
  });

  it("刷新请求失败时保留旧图", async () => {
    const onError = vi.fn();
    const fetcher = vi.fn(async (params: TransportThumbnailFetchParams) => {
      if (params.modifiedMs === undefined) {
        return { dataUrl: "旧图", modifiedMs: 500 };
      }
      throw new Error("读取失败");
    });
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher, onError });

    await cache.resolve("/a.png", "msg-1");
    expect(await cache.resolve("/a.png", "msg-2")).toBe("旧图");
    expect(cache.peek("/a.png")).toBe("旧图");
    expect(onError).toHaveBeenCalledTimes(1);
  });

  it("首次加载失败返回空串且不缓存", async () => {
    const onError = vi.fn();
    const fetcher = vi.fn(async () => {
      throw new Error("不存在");
    });
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher, onError });

    expect(await cache.resolve("/missing.png", "msg-1")).toBe("");
    expect(cache.peek("/missing.png")).toBe("");
    expect(onError).toHaveBeenCalledTimes(1);
  });

  it("新消息校验失败后撤销该消息，再次进入仍会重试", async () => {
    let failNext = true;
    const fetcher = vi.fn(async (params: TransportThumbnailFetchParams) => {
      if (params.modifiedMs === undefined) {
        return { dataUrl: "旧图", modifiedMs: 100 };
      }
      if (failNext) throw new Error("临时失败");
      return { dataUrl: "新图", modifiedMs: 200 };
    });
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher });

    await cache.resolve("/a.png", "msg-1");
    expect(await cache.resolve("/a.png", "msg-2")).toBe("旧图");
    expect(fetcher).toHaveBeenCalledTimes(2);

    failNext = false;
    expect(await cache.resolve("/a.png", "msg-2")).toBe("新图");
    expect(fetcher).toHaveBeenCalledTimes(3);
    expect(fetcher).toHaveBeenNthCalledWith(3, { path: "/a.png", modifiedMs: 100 });
    expect(await cache.resolve("/a.png", "msg-2")).toBe("新图");
    expect(fetcher).toHaveBeenCalledTimes(3);
  });

  it("新消息并发校验失败时等待方也不留下该消息，重试仍会重新校验", async () => {
    let rejectRefresh: (error: Error) => void = () => {};
    const fetcher = vi.fn((params: TransportThumbnailFetchParams) => {
      if (params.modifiedMs === undefined) {
        return Promise.resolve({ dataUrl: "旧图", modifiedMs: 100 });
      }
      return new Promise<{ dataUrl: string; modifiedMs: number }>((_, reject) => {
        rejectRefresh = reject;
      });
    });
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher });
    await cache.resolve("/a.png", "msg-1");

    const first = cache.resolve("/a.png", "msg-2");
    const second = cache.resolve("/a.png", "msg-2");
    rejectRefresh(new Error("临时失败"));
    expect(await Promise.all([first, second])).toEqual(["旧图", "旧图"]);
    expect(fetcher).toHaveBeenCalledTimes(2);

    const retry = cache.resolve("/a.png", "msg-2");
    expect(fetcher).toHaveBeenCalledTimes(3);
    expect(fetcher).toHaveBeenNthCalledWith(3, { path: "/a.png", modifiedMs: 100 });
    rejectRefresh(new Error("重试仍失败"));
    expect(await retry).toBe("旧图");
  });

  it("unchanged 返回时条目已被并发淘汰则回落旧图并重建条目", async () => {
    let finishRefresh: (value: { dataUrl: string; modifiedMs: number; unchanged: boolean }) => void = () => {};
    const fetcher = vi.fn((params: TransportThumbnailFetchParams) => {
      if (params.path === "/b.png") {
        return Promise.resolve({ dataUrl: "B图", modifiedMs: 1 });
      }
      if (params.modifiedMs === undefined) {
        return Promise.resolve({ dataUrl: "旧图", modifiedMs: 100 });
      }
      return new Promise<{ dataUrl: string; modifiedMs: number; unchanged: boolean }>((resolve) => {
        finishRefresh = resolve;
      });
    });
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher, limit: 1 });
    await cache.resolve("/a.png", "msg-1");

    const refresh = cache.resolve("/a.png", "msg-2");
    expect(cache.peek("/a.png")).toBe("旧图");
    await cache.resolve("/b.png", "msg-1");
    expect(cache.peek("/a.png")).toBe("");

    finishRefresh({ dataUrl: "", modifiedMs: 100, unchanged: true });
    expect(await refresh).toBe("旧图");
    expect(cache.peek("/a.png")).toBe("旧图");

    // 重建后的条目保留了 msg-2，同消息不再重复请求
    expect(await cache.resolve("/a.png", "msg-2")).toBe("旧图");
    const aCalls = fetcher.mock.calls.filter(([params]) => params.path === "/a.png");
    expect(aCalls).toHaveLength(2);
  });

  it("超出上限时淘汰最久未使用的路径", async () => {
    const fetcher = vi.fn(async (params: TransportThumbnailFetchParams) => ({
      dataUrl: `图:${params.path}`,
      modifiedMs: 1,
    }));
    const cache = createTransportThumbnailCache({ fetchThumbnail: fetcher, limit: 2 });

    await cache.resolve("/a.png", "msg-1");
    await cache.resolve("/b.png", "msg-1");
    await cache.resolve("/a.png", "msg-1");
    await cache.resolve("/c.png", "msg-1");
    expect(cache.peek("/a.png")).toBe("图:/a.png");
    expect(cache.peek("/b.png")).toBe("");
    expect(cache.peek("/c.png")).toBe("图:/c.png");
  });
});
