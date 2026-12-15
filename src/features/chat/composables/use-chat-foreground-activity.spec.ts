import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { ref } from "vue";
import { useChatForegroundActivity } from "./use-chat-foreground-activity";

const restoreMock = vi.hoisted(() => vi.fn(async () => {}));
const setActiveMock = vi.hoisted(() => vi.fn(async () => {}));

vi.mock("../../../services/tauri-api", () => ({
  restoreTransportAfterForegroundWake: restoreMock,
  setTransportChatViewActive: setActiveMock,
}));

function stubDocument(visibilityState: string, hasFocus: boolean) {
  Object.defineProperty(globalThis, "document", {
    value: { visibilityState, hasFocus: () => hasFocus },
    writable: true,
    configurable: true,
  });
}

async function flush() {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
  await new Promise((resolve) => setTimeout(resolve, 10));
}

describe("useChatForegroundActivity", () => {
  beforeEach(() => {
    restoreMock.mockReset().mockImplementation(async () => {});
    setActiveMock.mockReset().mockImplementation(async () => {});
    vi.useRealTimers();
  });

  afterEach(() => {
    // @ts-expect-error 测试清理
    delete globalThis.document;
  });

  it("可见但无获焦仍唤醒：移动端第一次回来就能恢复", async () => {
    stubDocument("visible", false);
    const activeSynced = ref<boolean | null>(null);
    const onWake = vi.fn(async () => {});
    const activity = useChatForegroundActivity({ activeSynced, onWake });

    await activity.sync("visibilitychange");
    await flush();

    expect(onWake).toHaveBeenCalledTimes(1);
    expect(activeSynced.value).toBe(true);
    activity.cleanup();
  });

  it("可见内连击不重复唤醒：focus 到达时已同步则空转", async () => {
    stubDocument("visible", false);
    const activeSynced = ref<boolean | null>(null);
    const onWake = vi.fn(async () => {});
    const activity = useChatForegroundActivity({ activeSynced, onWake });

    await activity.sync("visibilitychange");
    await flush();
    expect(onWake).toHaveBeenCalledTimes(1);

    // focus 后到（移动端获焦晚于可见）：应直接返回，不清复核定时器、不重跑恢复
    activity.handleFocus();
    await flush();
    expect(onWake).toHaveBeenCalledTimes(1);
    activity.cleanup();
  });

  it("bfcache 恢复强制重跑：pageshow persisted 无视边沿", async () => {
    stubDocument("visible", true);
    const activeSynced = ref<boolean | null>(null);
    const onWake = vi.fn(async () => {});
    const activity = useChatForegroundActivity({ activeSynced, onWake });

    await activity.sync("visibilitychange");
    await flush();
    expect(onWake).toHaveBeenCalledTimes(1);

    activity.handlePageShow({ persisted: true });
    await flush();
    expect(onWake).toHaveBeenCalledTimes(2);
    activity.cleanup();
  });

  it("唤醒失败回到未同步：延迟复核或下一次事件可重试", async () => {
    stubDocument("visible", false);
    const activeSynced = ref<boolean | null>(null);
    const onWake = vi.fn(async () => {});
    const onWakeError = vi.fn();
    restoreMock.mockRejectedValueOnce(new Error("network down"));
    const activity = useChatForegroundActivity({ activeSynced, onWake, onWakeError });

    await activity.sync("visibilitychange");
    await flush();

    expect(onWake).not.toHaveBeenCalled();
    expect(onWakeError).toHaveBeenCalledTimes(1);
    expect(activeSynced.value).toBeNull();

    await activity.sync("visibilitychange_recheck");
    await flush();
    expect(onWake).toHaveBeenCalledTimes(1);
    expect(activeSynced.value).toBe(true);
    activity.cleanup();
  });

  it("无冻结的 resume 不误唤醒：freeze 后 resume 才重跑", async () => {
    stubDocument("visible", true);
    const activeSynced = ref<boolean | null>(null);
    const onWake = vi.fn(async () => {});
    const activity = useChatForegroundActivity({ activeSynced, onWake });

    await activity.sync("visibilitychange");
    await flush();
    expect(onWake).toHaveBeenCalledTimes(1);

    activity.handleResume();
    await flush();
    expect(onWake).toHaveBeenCalledTimes(1);

    activity.handleFreeze();
    expect(activeSynced.value).toBe(false);
    activity.handleResume();
    await flush();
    expect(onWake).toHaveBeenCalledTimes(2);
    activity.cleanup();
  });

  it("冷启动视图晚就绪：短复核补上唤醒，长重试不再重跑", async () => {
    vi.useFakeTimers();
    try {
      stubDocument("visible", false);
      let enabled = false;
      const activeSynced = ref<boolean | null>(null);
      const onWake = vi.fn(async () => {});
      const activity = useChatForegroundActivity({ activeSynced, onWake, isEnabled: () => enabled });

      activity.handleColdStart("cold_start");
      await vi.advanceTimersByTimeAsync(10);
      expect(onWake).not.toHaveBeenCalled();
      expect(activeSynced.value).toBe(false);

      enabled = true;
      await vi.advanceTimersByTimeAsync(400);
      expect(onWake).toHaveBeenCalledTimes(1);
      expect(activeSynced.value).toBe(true);

      await vi.advanceTimersByTimeAsync(3000);
      expect(onWake).toHaveBeenCalledTimes(1);
      activity.cleanup();
    } finally {
      vi.useRealTimers();
    }
  });

  it("冷启动传输两次失败：短复核与长重试逐次补，最终只唤醒一次", async () => {
    vi.useFakeTimers();
    try {
      stubDocument("visible", true);
      restoreMock.mockRejectedValueOnce(new Error("down1")).mockRejectedValueOnce(new Error("down2"));
      const activeSynced = ref<boolean | null>(null);
      const onWake = vi.fn(async () => {});
      const onWakeError = vi.fn();
      const activity = useChatForegroundActivity({ activeSynced, onWake, onWakeError });

      activity.handleColdStart("cold_start");
      await vi.advanceTimersByTimeAsync(10);
      expect(onWake).not.toHaveBeenCalled();
      expect(activeSynced.value).toBeNull();

      await vi.advanceTimersByTimeAsync(400);
      expect(onWake).not.toHaveBeenCalled();
      expect(onWakeError).toHaveBeenCalledTimes(2);

      await vi.advanceTimersByTimeAsync(2500);
      expect(onWake).toHaveBeenCalledTimes(1);
      expect(activeSynced.value).toBe(true);
      activity.cleanup();
    } finally {
      vi.useRealTimers();
    }
  });

  it("online 补一次：未同步时唤醒，已同步时空转", async () => {
    stubDocument("visible", true);
    const activeSynced = ref<boolean | null>(null);
    const onWake = vi.fn(async () => {});
    const activity = useChatForegroundActivity({ activeSynced, onWake });
    activity.handleOnline();
    await flush();
    expect(onWake).toHaveBeenCalledTimes(1);
    activity.handleOnline();
    await flush();
    expect(onWake).toHaveBeenCalledTimes(1);
    activity.cleanup();
  });

  it("失焦不应销毁前台同步状态：blur 立即降级观看判定，重新聚焦恢复上报", async () => {
    stubDocument("visible", true);
    const activeSynced = ref<boolean | null>(true);
    const onWake = vi.fn(async () => {});
    const onBackground = vi.fn();
    const activity = useChatForegroundActivity({ activeSynced, onWake, onBackground });

    activity.handleBlur();
    await flush();

    expect(onBackground).toHaveBeenCalledWith("blur");
    expect(activeSynced.value).toBe(true);
    expect(onWake).not.toHaveBeenCalled();
    expect(setActiveMock).toHaveBeenLastCalledWith(false);

    activity.handleFocus();
    await flush();
    expect(setActiveMock).toHaveBeenLastCalledWith(true);
    expect(onWake).not.toHaveBeenCalled();
    activity.cleanup();
  });
});
