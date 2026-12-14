import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));

vi.mock("../../../services/tauri-api", () => ({
  invokeTauri: (...args: unknown[]) => invokeMock(...args),
  readTransportLocalBinaryFile: vi.fn(),
}));
vi.mock("../../../services/attachment-transfer", () => ({
  base64AttachmentFile: vi.fn(),
}));

import { useBrowserRecording } from "./use-browser-recording";

const START = "browser_recording_start";
const STOP = "browser_recording_stop";

function stopCalls() {
  return invokeMock.mock.calls.filter(([command]) => command === STOP);
}

function startCalls() {
  return invokeMock.mock.calls.filter(([command]) => command === START);
}

describe("use-browser-recording", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    invokeMock.mockReset();
  });

  afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
  });

  it("新结构回包读 id / maxDurationMs，起停都带会话 id", async () => {
    invokeMock.mockResolvedValueOnce({ id: "rec-1", maxDurationMs: 15000, fps: 10 });
    invokeMock.mockResolvedValueOnce({ path: "/tmp/a.gif", frames: 10, duration_ms: 900, bytes: 64 });
    const store = useBrowserRecording(() => "conv-a");

    await store.start();
    expect(store.recording.value).toBe(true);
    expect(store.maxDurationMs.value).toBe(15000);
    expect(startCalls()[0]?.[1]).toEqual({ conversationId: "conv-a" });

    await store.stop();
    expect(store.recording.value).toBe(false);
    expect(stopCalls()[0]?.[1]).toEqual({ conversationId: "conv-a" });
    // 手动停止不带「到点自动结束」标记
    expect(store.lastResultAutoStopped.value).toBe(false);
  });

  it("旧接口回字符串：当 id 用，上限未知（0）时不倒计时自动停", async () => {
    invokeMock.mockResolvedValueOnce("legacy-id");
    const store = useBrowserRecording(() => "conv-a");

    await store.start();
    expect(store.recording.value).toBe(true);
    expect(store.maxDurationMs.value).toBe(0);

    await vi.advanceTimersByTimeAsync(30000);
    expect(stopCalls()).toHaveLength(0);
    expect(store.recording.value).toBe(true);
  });

  it("到点自动结束：只发一次 stop，产物取走并带自动标记", async () => {
    invokeMock.mockResolvedValueOnce({ id: "rec-2", maxDurationMs: 1000, fps: 8 });
    invokeMock.mockResolvedValueOnce({ path: "/tmp/b.gif", frames: 8, duration_ms: 1000, bytes: 32 });
    const store = useBrowserRecording(() => "conv-a");

    await store.start();
    await vi.advanceTimersByTimeAsync(1200);

    expect(stopCalls()).toHaveLength(1);
    expect(store.recording.value).toBe(false);
    expect(store.elapsedMs.value).toBe(1000);
    expect(store.lastResultAutoStopped.value).toBe(true);
    expect(store.lastResult.value?.path).toBe("/tmp/b.gif");

    // 秒数停在限值上，且不会每 250ms 再停一次
    await vi.advanceTimersByTimeAsync(5000);
    expect(stopCalls()).toHaveLength(1);
    expect(store.elapsedMs.value).toBe(1000);
  });

  it("切会话后停止结果按迟到处理：不写产物", async () => {
    invokeMock.mockResolvedValueOnce({ id: "rec-3", maxDurationMs: 0, fps: 8 });
    invokeMock.mockResolvedValueOnce({ path: "/tmp/c.gif", frames: 8, duration_ms: 500, bytes: 8 });
    let conversationId = "conv-a";
    const store = useBrowserRecording(() => conversationId);

    await store.start();
    conversationId = "conv-b";
    const result = await store.stop();

    expect(result).toBeNull();
    expect(store.lastResult.value).toBeNull();
    // 仍然停在录制开始时的那个会话上
    expect(stopCalls()[0]?.[1]).toEqual({ conversationId: "conv-a" });
  });
});
