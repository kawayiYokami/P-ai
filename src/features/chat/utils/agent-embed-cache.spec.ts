import { describe, expect, it, vi } from "vitest";
import { createAgentEmbedCache } from "./agent-embed-cache";

function createFakes() {
  const file = { content: "<p>v1</p>", modifiedMs: 1000, len: 10 };
  const readFile = vi.fn(async () => ({ ...file }));
  const statFile = vi.fn(async () => ({ exists: true, modifiedMs: file.modifiedMs, len: file.len }));
  return { file, readFile, statFile };
}

describe("agent embed 缓存绑定消息", () => {
  it("同一条消息重复渲染直接用缓存，不读盘也不 stat", async () => {
    const { readFile, statFile } = createFakes();
    const cache = createAgentEmbedCache({ readFile, statFile });
    const first = await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-1");
    const second = await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-1");
    expect(first.code).toBe("<p>v1</p>");
    expect(second.code).toBe("<p>v1</p>");
    expect(readFile).toHaveBeenCalledTimes(1);
    expect(statFile).toHaveBeenCalledTimes(0);
    expect(cache.peek("E:/demo/page.html")).toBe("<p>v1</p>");
  });

  it("新消息首次引用同一路径：签名没变就只记下消息，不重读全文", async () => {
    const { readFile, statFile } = createFakes();
    const cache = createAgentEmbedCache({ readFile, statFile });
    await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-1");
    await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-2");
    expect(statFile).toHaveBeenCalledTimes(1);
    expect(readFile).toHaveBeenCalledTimes(1);
    // msg-2 已记名，再渲染不再校验
    await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-2");
    expect(statFile).toHaveBeenCalledTimes(1);
  });

  it("新消息遇到文件已变化：重读并换成新内容", async () => {
    const { file, readFile, statFile } = createFakes();
    const cache = createAgentEmbedCache({ readFile, statFile });
    await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-1");
    file.content = "<p>v2</p>";
    file.modifiedMs = 2000;
    file.len = 10;
    statFile.mockResolvedValue({ exists: true, modifiedMs: 2000, len: 10 });
    readFile.mockResolvedValueOnce({ ...file });
    const next = await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-2");
    expect(next.code).toBe("<p>v2</p>");
    expect(readFile).toHaveBeenCalledTimes(2);
  });

  it("读取失败保留旧内容，并撤销本次记上的消息，让它还能重试", async () => {
    const { readFile, statFile } = createFakes();
    const cache = createAgentEmbedCache({ readFile, statFile });
    await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-1");
    statFile.mockResolvedValue({ exists: true, modifiedMs: 2000, len: 10 });
    readFile.mockRejectedValueOnce(new Error("读不到"));
    const failed = await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-2");
    expect(failed.failed).toBe(true);
    expect(failed.code).toBe("<p>v1</p>");
    // 撤销 msg-2 后重试仍会走校验
    await cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-2");
    expect(readFile).toHaveBeenCalledTimes(3);
  });

  it("同一路径并发只读一次", async () => {
    const { readFile, statFile } = createFakes();
    const cache = createAgentEmbedCache({ readFile, statFile });
    const [a, b] = await Promise.all([
      cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-1"),
      cache.resolve("E:/demo/page.html", "E:/demo/page.html", "msg-2"),
    ]);
    expect(a.code).toBe("<p>v1</p>");
    expect(b.code).toBe("<p>v1</p>");
    expect(readFile).toHaveBeenCalledTimes(1);
  });
});
