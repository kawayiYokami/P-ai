import { describe, expect, it } from "vitest";
import type { BrowserStateView } from "./browser-preview-state";
import {
  EMPTY_BROWSER_STATE,
  browserStreamKey,
  claimBrowserFrame,
  readBrowserStateSnapshot,
  reduceBrowserState,
  shouldResubscribeAfterHeartbeat,
  shouldSubscribeBrowserStream,
} from "./browser-preview-state";

/**
 * 生命周期快照的归并规则。这里锁的是「按版本号排序、乱序不采纳」——
 * 面板的所有分支都建在这上面，判错了就是空态和画面互相盖。
 */

function runningSnapshot(version: number, overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    status: "running",
    version,
    sessionId: "session-a",
    epoch: 1,
    url: "https://example.com/a",
    title: "示例",
    viewport: { width: 402, height: 874, device: "phone", colorScheme: "light" },
    dpr: 1,
    streamActive: false,
    ...overrides,
  };
}

describe("browser-preview-state", () => {
  it("版本更小的快照一律丢弃：乱序到达不会把状态盖回去", () => {
    const running = reduceBrowserState(EMPTY_BROWSER_STATE, runningSnapshot(7));
    expect(running.status).toBe("running");
    expect(running.version).toBe(7);

    // 一条更旧的 stopped 迟到，必须被丢掉，且返回同一个引用（调用方据此判断「没变」）
    const stale = reduceBrowserState(running, { status: "stopped", version: 3 });
    expect(stale).toBe(running);
    expect(stale.status).toBe("running");
  });

  it("版本相同也丢弃：查询回包与事件撞同一版时不重复采纳", () => {
    const running = reduceBrowserState(EMPTY_BROWSER_STATE, runningSnapshot(5));
    const same = reduceBrowserState(running, runningSnapshot(5, { streamActive: true }));
    expect(same).toBe(running);
    expect(same.streamActive).toBe(false);
  });

  it("更大的版本被采纳，字段跟着换：stopped → running → failed", () => {
    const running = reduceBrowserState(EMPTY_BROWSER_STATE, runningSnapshot(2));
    expect(running.viewport).toEqual({ width: 402, height: 874, device: "phone", colorScheme: "light" });
    expect(running.url).toBe("https://example.com/a");

    const stopped = reduceBrowserState(running, { status: "stopped", version: 3 });
    expect(stopped.status).toBe("stopped");
    expect(stopped.viewport).toBeNull();
    expect(stopped.sessionId).toBe("");

    const failed = reduceBrowserState(stopped, { status: "failed", version: 4, reason: "没有可用的 Chromium" });
    expect(failed.status).toBe("failed");
    expect(failed.reason).toBe("没有可用的 Chromium");
  });

  it("缩略图：data:image/ 才采纳进视图，null/空串/非图片地址一律当没有，停止时清空", () => {
    const withThumb = reduceBrowserState(
      EMPTY_BROWSER_STATE,
      runningSnapshot(2, { thumbnail: "data:image/jpeg;base64,QUJD" }),
    );
    expect(withThumb.thumbnail).toBe("data:image/jpeg;base64,QUJD");

    // 后端没抓到缩略图时字段是 null：视图里是空串，渲染方据此走纯文字形态、不显示破图
    const noThumb = reduceBrowserState(withThumb, runningSnapshot(3, { thumbnail: null }));
    expect(noThumb.thumbnail).toBe("");

    // 前缀不对的任意字符串不许当图片地址
    const bogus = reduceBrowserState(noThumb, runningSnapshot(4, { thumbnail: "https://example.com/x.jpg" }));
    expect(bogus.thumbnail).toBe("");

    // thumbnail 字段缺失（旧后端）同样按没有处理
    const missing = reduceBrowserState(bogus, runningSnapshot(5));
    expect(missing.thumbnail).toBe("");

    // 状态离开 running：缩略图清空，不留上一页面的图
    const stopped = reduceBrowserState(withThumb, { status: "stopped", version: 6 });
    expect(stopped.thumbnail).toBe("");
    const snapshot = readBrowserStateSnapshot(runningSnapshot(7, { thumbnail: null }));
    expect(snapshot?.status).toBe("running");
    if (snapshot?.status === "running") expect(snapshot.thumbnail).toBeNull();
  });

  it("全幅缩略图：只认 data:image/，null/缺失/非图片地址按没有处理，停止时清空", () => {
    const withFull = reduceBrowserState(
      EMPTY_BROWSER_STATE,
      runningSnapshot(2, {
        thumbnail: "data:image/jpeg;base64,QUJD",
        fullThumbnail: "data:image/jpeg;base64,RlVMTA==",
      }),
    );
    expect(withFull.thumbnail).toBe("data:image/jpeg;base64,QUJD");
    expect(withFull.fullThumbnail).toBe("data:image/jpeg;base64,RlVMTA==");

    const bogus = reduceBrowserState(withFull, runningSnapshot(3, { fullThumbnail: "javascript:alert(1)" }));
    expect(bogus.fullThumbnail).toBe("");

    const missing = reduceBrowserState(bogus, runningSnapshot(4));
    expect(missing.fullThumbnail).toBe("");

    const snapshot = readBrowserStateSnapshot(runningSnapshot(5, { fullThumbnail: null }));
    if (snapshot?.status === "running") expect(snapshot.fullThumbnail).toBeNull();

    const stopped = reduceBrowserState(withFull, { status: "stopped", version: 6 });
    expect(stopped.fullThumbnail).toBe("");
  });

  it("读不出来的输入不算数：缺版本号、状态不认识、running 缺 sessionId 都原样返回", () => {
    expect(readBrowserStateSnapshot(null)).toBeNull();
    expect(readBrowserStateSnapshot({ status: "running" })).toBeNull();
    expect(readBrowserStateSnapshot({ status: "exploded", version: 1 })).toBeNull();
    expect(readBrowserStateSnapshot({ status: "running", version: 1, sessionId: "" })).toBeNull();
    const local: BrowserStateView = { ...EMPTY_BROWSER_STATE, version: 9 };
    expect(reduceBrowserState(local, { status: "stopped" })).toBe(local);
  });

  it("订阅去重：换 sessionId 一定重订，同 session 流在推就不发，同世代只试一次", () => {
    const running = reduceBrowserState(EMPTY_BROWSER_STATE, runningSnapshot(1));
    // 从没订阅过：要订
    expect(shouldSubscribeBrowserStream(running, { sessionId: "", attemptedKey: "" })).toBe(true);
    expect(browserStreamKey(running)).toBe("session-a:1");

    // 已经订上这个 session，且后端说流在推：不再发
    const streaming = reduceBrowserState(running, runningSnapshot(2, { streamActive: true }));
    expect(shouldSubscribeBrowserStream(streaming, { sessionId: "session-a", attemptedKey: "" })).toBe(false);

    // 同 session 但后端说流没起：同一世代只试一次，换世代再给一次机会
    expect(shouldSubscribeBrowserStream(running, { sessionId: "session-a", attemptedKey: "session-a:1" })).toBe(false);
    const nextEpoch = reduceBrowserState(running, runningSnapshot(3, { epoch: 2 }));
    expect(shouldSubscribeBrowserStream(nextEpoch, { sessionId: "session-a", attemptedKey: "session-a:1" })).toBe(true);

    // 实例换了（sessionId 变）：必须重新登记，哪怕上一代已经订过
    const otherSession = reduceBrowserState(running, runningSnapshot(4, { sessionId: "session-b" }));
    expect(shouldSubscribeBrowserStream(otherSession, { sessionId: "session-a", attemptedKey: "session-a:1" })).toBe(true);

    // 非 running 一律不订
    expect(
      shouldSubscribeBrowserStream(reduceBrowserState(running, { status: "stopped", version: 9 }), {
        sessionId: "",
        attemptedKey: "",
      }),
    ).toBe(false);
  });

  it("认领旧 epoch 的帧：丢掉，世代不前进", () => {
    const running = reduceBrowserState(
      EMPTY_BROWSER_STATE,
      runningSnapshot(1, { epoch: 3, viewport: { width: 402, height: 874, device: "phone", colorScheme: "light" } }),
    );
    const claim = claimBrowserFrame({
      view: running,
      localEpoch: 3,
      lastSeq: 10,
      frame: { sessionId: "session-a", epoch: 2, seq: 11 },
    });
    expect(claim).toEqual({ accept: false, reason: "staleEpoch" });
  });

  it("认领新 epoch 的帧：接受并标记世代前进，画布尺寸按这一帧同步", () => {
    const running = reduceBrowserState(
      EMPTY_BROWSER_STATE,
      runningSnapshot(1, { epoch: 3, viewport: { width: 402, height: 874, device: "phone", colorScheme: "light" } }),
    );
    const claim = claimBrowserFrame({
      view: running,
      localEpoch: 3,
      lastSeq: 10,
      frame: { sessionId: "session-a", epoch: 4, seq: 11 },
    });
    expect(claim).toEqual({ accept: true, epoch: 4, epochAdvanced: true });

    // 换了实例的帧：会话标识不匹配，一律不认
    expect(
      claimBrowserFrame({
        view: running,
        localEpoch: 3,
        lastSeq: 0,
        frame: { sessionId: "session-b", epoch: 9, seq: 1 },
      }),
    ).toEqual({ accept: false, reason: "sessionMismatch" });

    // 同世代重复帧（seq 不前进）：丢掉，避免把旧帧盖回去
    expect(
      claimBrowserFrame({
        view: running,
        localEpoch: 4,
        lastSeq: 11,
        frame: { sessionId: "session-a", epoch: 4, seq: 11 },
      }),
    ).toEqual({ accept: false, reason: "staleSeq" });
  });

  it("心跳超时：回包 active=false 且实例还在才重订，实例不在就等状态事件", () => {
    const running = reduceBrowserState(EMPTY_BROWSER_STATE, runningSnapshot(1));
    expect(shouldResubscribeAfterHeartbeat(running, false)).toBe(true);
    // 仍然是订阅者：什么都不用做
    expect(shouldResubscribeAfterHeartbeat(running, true)).toBe(false);
    // 实例已经不在：订阅无从谈起，等 `running` 状态回来再订
    const stopped = reduceBrowserState(running, { status: "stopped", version: 9 });
    expect(shouldResubscribeAfterHeartbeat(stopped, false)).toBe(false);
  });
});
